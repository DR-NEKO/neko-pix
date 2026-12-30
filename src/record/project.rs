//! Each session is a locked directory. Its manifest contains capture geometry,
//! timestamps and track count, never device identifiers or command strings.
//! Closed parts remain recoverable until an export succeeds or the user
//! explicitly discards them. Private sessions live in a temporary directory.
use super::*;
use serde::{Deserialize, Serialize};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::sync::atomic::{AtomicBool, Ordering};

fn root() -> Result<PathBuf> {
    let dir = directories::BaseDirs::new()
        .context("没有用户数据目录")?
        .data_local_dir()
        .join("neko-pix/recordings");
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    check_dir(&dir)?;
    Ok(dir)
}
fn check_dir(dir: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(dir)?;
    // SAFETY: geteuid has no preconditions or failure case.
    ensure!(
        meta.is_dir() && meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0,
        "请为录屏目录设置当前用户独占的读写权限"
    );
    Ok(())
}
fn valid_part(name: &str) -> bool {
    name.len() == 21
        && name.starts_with("part")
        && name.ends_with(".mkv")
        && name.as_bytes()[10] == b'-'
        && name.as_bytes()[4..10]
            .iter()
            .chain(&name.as_bytes()[11..17])
            .all(u8::is_ascii_digit)
}
fn safe_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}
fn parts(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut list = vec![];
    for e in fs::read_dir(dir)? {
        let e = e?;
        if valid_part(&e.file_name().to_string_lossy()) && safe_file(&e.path()) {
            list.push(e.path());
        }
    }
    list.sort();
    Ok(list)
}
fn remove_project(dir: &Path) {
    // No recursive deletion, even for an interrupted project with foreign files.
    if check_dir(dir).is_err() {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if valid_part(&name)
                || matches!(
                    name.as_ref(),
                    "project.json"
                        | "lock"
                        | "playlist.txt"
                        | "source.mkv"
                        | "pending.mkv"
                        | "edits.json"
                )
            {
                let _ = fs::remove_file(e.path());
            }
        }
        let _ = fs::remove_dir(dir);
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meta {
    pub width: u32,
    pub height: u32,
    pub fps: u8,
    pub system: bool,
    pub mic: bool,
    pub camera: bool,
    pub hardware: bool,
    pub stamp: u64,
}
impl Meta {
    pub fn tracks(&self) -> usize {
        self.system as usize + self.mic as usize
    }
    pub fn dimensions(&self) -> (u32, u32) {
        (
            self.width.next_multiple_of(2),
            self.height.next_multiple_of(2),
        )
    }
}
#[derive(Clone)]
pub struct Draft {
    pub id: String,
    pub meta: Meta,
    pub bytes: u64,
}
impl Draft {
    pub fn list() -> Result<Vec<Self>> {
        let mut found = vec![];
        for e in fs::read_dir(root()?)?.flatten() {
            let id = e.file_name().to_string_lossy().to_string();
            if let Ok(project) = Project::load(&id) {
                let bytes = fs::read_dir(&project.dir)?
                    .flatten()
                    .filter_map(|f| {
                        fs::symlink_metadata(f.path())
                            .ok()
                            .filter(|m| m.is_file())
                            .map(|m| m.len())
                    })
                    .sum();
                found.push(Self {
                    id,
                    meta: project.meta.clone(),
                    bytes,
                });
            }
        }
        found.sort_by_key(|s| std::cmp::Reverse(s.meta.stamp));
        Ok(found)
    }
    pub fn remove(&self) -> Result<()> {
        let project = Project::load(&self.id)?;
        remove_project(&project.dir);
        ensure!(
            !project.dir.join("project.json").exists(),
            "删除失败，请检查目录权限"
        );
        Ok(())
    }
    pub fn recover(&self) -> Result<Movie> {
        Project::load(&self.id)?.prepare(true)
    }
}
struct Project {
    dir: PathBuf,
    meta: Meta,
    _lock: File,
    temporary: Option<tempfile::TempDir>,
    remove: AtomicBool,
}
impl Drop for Project {
    fn drop(&mut self) {
        if self.temporary.is_none() && self.remove.load(Ordering::Acquire) {
            remove_project(&self.dir)
        }
    }
}
impl Project {
    fn create(meta: Meta, private: bool) -> Result<Self> {
        let mut builder = tempfile::Builder::new();
        builder.prefix("take-").rand_bytes(12);
        let temp = if private {
            if let Some(base) = directories::BaseDirs::new()
                && let Some(runtime) = base.runtime_dir()
                && check_dir(runtime).is_ok()
            {
                builder.tempdir_in(runtime)?
            } else {
                builder.tempdir()?
            }
        } else {
            builder.tempdir_in(root()?)?
        };
        let dir = temp.path().to_path_buf();
        fs::set_permissions(&dir, Permissions::from_mode(0o700))?;
        runtime::check_space(&dir)?;
        let lock = File::create_new(dir.join("lock"))?;
        lock.try_lock()?;
        crate::prefs::atomic_write(&dir.join("project.json"), &serde_json::to_vec(&meta)?)?;
        let temporary = if private {
            Some(temp)
        } else {
            let _ = temp.keep();
            None
        };
        Ok(Self {
            dir,
            meta,
            _lock: lock,
            temporary,
            remove: AtomicBool::new(true),
        })
    }
    fn load(id: &str) -> Result<Self> {
        ensure!(
            id.starts_with("take-")
                && id.len() == 17
                && id[5..].bytes().all(|b| b.is_ascii_alphanumeric()),
            "录屏编号无效"
        );
        let dir = root()?.join(id);
        check_dir(&dir)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(dir.join("lock"))?;
        ensure!(lock.metadata()?.is_file(), "录屏锁文件无效");
        lock.try_lock().context("这段录屏正在使用")?;
        let p = dir.join("project.json");
        ensure!(
            safe_file(&p) && fs::metadata(&p)?.len() < 4096,
            "录屏清单错误"
        );
        let meta: Meta = serde_json::from_slice(&fs::read(p)?)?;
        ensure!(
            (16..=65536).contains(&meta.width)
                && (16..=65536).contains(&meta.height)
                && (1..=60).contains(&meta.fps),
            "录屏清单尺寸或帧率异常"
        );
        Ok(Self {
            dir,
            meta,
            _lock: lock,
            temporary: None,
            remove: AtomicBool::new(false),
        })
    }
    fn assemble(&self, recovery: bool) -> Result<usize> {
        let target = self.dir.join("source.mkv");
        if safe_file(&target) {
            return Ok(0);
        }
        let mut valid = parts(&self.dir)?;
        let before = valid.len();
        if recovery {
            // A crash can leave an empty or unfinished last file. Never discard
            // completed preceding parts because the final header is unreadable.
            valid.retain(|p| inspect(p, &self.meta).is_ok());
        }
        ensure!(!valid.is_empty(), "还没有可用的录屏片段");
        if valid.len() == 1 {
            inspect(&valid[0], &self.meta)?;
            fs::hard_link(&valid[0], &target)?;
        } else {
            runtime::check_space(&self.dir)?;
            let playlist = valid
                .iter()
                .map(|p| format!("file {}\n", p.file_name().unwrap().to_string_lossy()))
                .collect::<String>();
            crate::prefs::atomic_write(&self.dir.join("playlist.txt"), playlist.as_bytes())?;
            let pending = self.dir.join("pending.mkv");
            if pending.exists() {
                fs::remove_file(&pending)?;
            }
            let mut cmd = ffmpeg();
            cmd.current_dir(&self.dir).args([
                "-nostdin",
                "-f",
                "concat",
                "-safe",
                "1",
                "-i",
                "playlist.txt",
                "-map",
                "0:v:0",
                "-map",
                "0:a?",
                "-c",
                "copy",
                "-map_metadata",
                "-1",
                "pending.mkv",
            ]);
            let mut enc = Encoder::spawn(cmd)?;
            // FFmpeg 6 may omit frame= entirely when stream-copying. The
            // following probe validates the muxed tracks and duration.
            enc.finish(Duration::from_secs(1800), 0)?;
            inspect(&pending, &self.meta)?;
            fs::rename(&pending, &target)?;
        }
        File::open(&target)?.sync_all()?;
        File::open(&self.dir)?.sync_all()?;
        // A complete, independently readable lossless remux is now present.
        for path in &valid {
            let _ = fs::remove_file(path);
        }
        Ok(before - valid.len())
    }
    fn prepare(self, recovery: bool) -> Result<Movie> {
        let skipped = self.assemble(recovery)?;
        let duration = inspect(&self.dir.join("source.mkv"), &self.meta)?;
        Ok(Movie {
            project: self,
            duration,
            skipped,
        })
    }
}
fn inspect(path: &Path, meta: &Meta) -> Result<u32> {
    let mut cmd = runtime::tool("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-f",
        "matroska",
        "-show_entries",
        "stream=codec_type,width,height:format=duration",
        "-of",
        "json",
        "-i",
    ])
    .arg(path);
    let status: serde_json::Value = serde_json::from_slice(
        &devices::probe(cmd, Duration::from_secs(10))
            .context("无法检查录屏片段，请确认 ffprobe 已安装")?,
    )?;
    let streams = status["streams"].as_array().context("无有效音视频流")?;
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .context("未找到画面")?;
    let audio = streams
        .iter()
        .filter(|s| s["codec_type"] == "audio")
        .count();
    let (w, h) = meta.dimensions();
    ensure!(
        video["width"] == w && video["height"] == h,
        "录制范围与输出尺寸不一致"
    );
    ensure!(
        audio == meta.tracks(),
        "录音轨道不完整，预期 {} 轨，实际 {audio} 轨",
        meta.tracks()
    );
    let seconds = status["format"]["duration"]
        .as_str()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or_default();
    ensure!(seconds > 0. && seconds <= 4_000_000., "缺少有效的录制时长");
    Ok((seconds * 1000.).round().max(1.) as u32)
}
pub struct Movie {
    project: Project,
    pub duration: u32,
    pub skipped: usize,
}
impl Movie {
    pub fn path(&self) -> PathBuf {
        self.project.dir.join("source.mkv")
    }
    pub fn meta(&self) -> &Meta {
        &self.project.meta
    }
    pub fn private(&self) -> bool {
        self.project.temporary.is_some()
    }
    pub fn discard(&self) {
        self.project.remove.store(true, Ordering::Release)
    }
    pub fn edit_path(&self) -> PathBuf {
        self.project.dir.join("edits.json")
    }
}

pub struct Session {
    active: Option<capture::Active>,
    project: Project,
    pub plan: Plan,
    area: Rect,
    index: u32,
    elapsed: Duration,
    started: Instant,
    last_check: Instant,
}
impl Session {
    pub fn start(area: Rect, plan: Plan, private: bool) -> Result<Self> {
        let hardware = plan.use_hardware(area);
        ensure!(
            hardware || plan.engine != Engine::Jetson,
            "此范围暂不支持板载编码，请选择自动或软件编码"
        );
        let meta = Meta {
            width: area.w as u32,
            height: area.h as u32,
            fps: plan.fps,
            system: plan.system.is_some(),
            mic: plan.mic.is_some(),
            camera: plan.camera.is_some(),
            hardware,
            stamp: SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64,
        };
        let project = Project::create(meta, private)?;
        let mut session = Self {
            active: None,
            project,
            plan,
            area,
            index: 0,
            elapsed: Duration::ZERO,
            started: Instant::now(),
            last_check: Instant::now(),
        };
        session.resume()?;
        session.project.remove.store(false, Ordering::Release);
        Ok(session)
    }
    pub fn resume(&mut self) -> Result<()> {
        ensure!(self.active.is_none(), "录屏已在进行");
        self.index += 1;
        ensure!(self.index < 1_000_000, "次数超过上限");
        self.active = Some(capture::Active::start(
            &self.plan,
            self.area,
            &self.project.dir,
            self.index,
            self.hardware(),
        )?);
        self.started = Instant::now();
        Ok(())
    }
    pub fn pause(&mut self) -> Result<()> {
        if let Some(active) = self.active.take() {
            self.elapsed += self.started.elapsed();
            active.close()?;
        }
        Ok(())
    }
    pub fn hardware(&self) -> bool {
        self.project.meta.hardware
    }
    pub fn elapsed(&self) -> Duration {
        self.elapsed
            + if self.active.is_some() {
                self.started.elapsed()
            } else {
                Duration::ZERO
            }
    }
    pub fn running(&mut self) -> Result<()> {
        if let Some(active) = self.active.as_mut() {
            active.running()?;
            if self.last_check.elapsed() >= Duration::from_secs(3) {
                self.last_check = Instant::now();
                runtime::check_space(&self.project.dir)?;
                check_area(self.area, Desktop::open()?.size())?;
            }
        }
        Ok(())
    }
    pub fn has_data(&self) -> bool {
        parts(&self.project.dir).is_ok_and(|v| !v.is_empty())
    }
    pub fn discard(mut self) {
        self.project.remove.store(true, Ordering::Release);
        self.active.take();
    }
    pub fn finish(mut self) -> Result<Movie> {
        self.pause()?;
        self.project.prepare(false)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_generated_numbers_can_enter_the_playlist() {
        assert!(valid_part("part000001-000000.mkv"));
        for bad in [
            "part1-000000.mkv",
            "part../000-000000.mkv",
            "part000001-00%20a.mkv",
            "part000001-00000\n.mkv",
            "part000001-000000.mkv.1",
            "source.mkv",
        ] {
            assert!(!valid_part(bad));
        }
    }
    #[test]
    fn discarding_does_not_follow_links_or_remove_unrelated_files() {
        let outer = tempfile::tempdir().unwrap();
        let dir = outer.path().join("take-A");
        DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let path = outer.path().join("recording.mp4");
        fs::write(&path, "hello").unwrap();
        std::os::unix::fs::symlink(&path, dir.join("source.mkv")).unwrap();
        fs::write(dir.join("unrelated"), b"keep").unwrap();
        remove_project(&dir);
        assert!(dir.join("unrelated").exists());
        assert!(path.exists());
        assert!(!dir.join("source.mkv").exists());
    }
}
