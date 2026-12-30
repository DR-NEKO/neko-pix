//! Offline X11 recording, private recording projects and atomic exports.
mod capture;
mod devices;
mod edit;
mod preview;
mod project;
pub mod runtime;
use crate::document::Rect;
use crate::xdesktop::Desktop;
use anyhow::{Context, Result, bail, ensure};
pub use capture::{Corner, Engine, Plan, jetson};
pub use devices::{Devices, Source};
pub use edit::{Edit, Format};
pub use preview::Player;
pub use project::{Draft, Movie, Session};
use std::fs::{self, DirBuilder, File, Permissions};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub fn check_area(area: Rect, (width, height): (i32, i32)) -> Result<()> {
    ensure!(area.w > 0 && area.h > 0, "录屏选区为空");
    ensure!(
        area.x >= 0
            && area.y >= 0
            && area.x.checked_add(area.w).is_some_and(|x| x <= width)
            && area.y.checked_add(area.h).is_some_and(|y| y <= height),
        "录屏选区超出 X11 桌面，请重新框选"
    );
    Ok(())
}

pub fn convert(
    path: &Path,
    extension: &str,
    options: &crate::export::Options,
    dimensions: (u32, u32),
) -> Result<PathBuf> {
    let ext = extension.trim_start_matches('.').to_ascii_lowercase();
    ensure!(
        matches!(ext.as_str(), "gif" | "webp"),
        "仅支持 GIF 和动态 WebP"
    );
    let source = path.canonicalize().context("找不到录屏原文件")?;
    ensure!(source.is_file(), "录屏原文件无效");
    let (dir, name) = options.target_ext(dimensions, crate::export::Stamp::now(), &ext)?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .context("无法创建动图目录")?;
    runtime::check_space(&dir)?;
    let output = Output::new(&dir.join(format!("{name}.{ext}")))?;
    let mut cmd = ffmpeg();
    cmd.args(["-nostdin", "-threads", "2", "-f", "mov", "-i"])
        .arg(&source)
        .args(["-map", "0:v:0", "-an", "-map_metadata", "-1"]);
    let format = if ext == "gif" {
        Format::Gif
    } else {
        Format::Webp
    };
    edit::animation(&mut cmd, format, "fps=12");
    cmd.arg(&output.temporary).stdin(Stdio::null());
    let mut encoder = Encoder::spawn(cmd)?;
    encoder.finish(Duration::from_secs(1800), 2)?;
    edit::check_animation(&output.temporary, format)?;
    output.publish()
}

fn ffmpeg() -> Command {
    let mut cmd = runtime::tool("ffmpeg");
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostats",
        "-n",
        "-filter_threads",
        "2",
        "-progress",
        "pipe:2",
    ])
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    cmd
}

#[derive(Default)]
struct Report {
    frames: u64,
    detail: String,
}

#[derive(Default)]
pub struct Progress {
    stop: std::sync::atomic::AtomicBool,
    encoded_us: std::sync::atomic::AtomicU64,
}
impl Progress {
    pub fn cancel(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release)
    }
    pub fn cancelled(&self) -> bool {
        self.stop.load(std::sync::atomic::Ordering::Acquire)
    }
    pub fn percent(&self, ms: u32) -> u32 {
        (self.encoded_us.load(std::sync::atomic::Ordering::Relaxed) / 10 / u64::from(ms.max(1)))
            .min(99) as u32
    }
}
struct Encoder {
    progress: std::sync::Arc<Progress>,
    child: Child,
    report: Option<JoinHandle<Report>>,
}

impl Encoder {
    fn spawn(command: Command) -> Result<Self> {
        Self::track(command, Default::default())
    }
    fn track(mut command: Command, progress: std::sync::Arc<Progress>) -> Result<Self> {
        runtime::on_parent_exit(&mut command, libc::SIGINT);
        let child = command
            .spawn()
            .context("无法启动媒体工具，请检查 FFmpeg 与 GStreamer")?;
        let mut encoder = Self {
            child,
            progress: progress.clone(),
            report: None,
        };
        let errors = encoder
            .child
            .stderr
            .take()
            .context("无法读取 FFmpeg 输出")?;
        // Drain continuously to avoid blocking the encoder on a full pipe.
        encoder.report = Some(
            thread::Builder::new()
                .name("neko-pix-ffmpeg".into())
                .spawn(move || {
                    let mut result = Report::default();
                    for line in BufReader::new(errors)
                        .lines()
                        .map_while(std::io::Result::ok)
                    {
                        if let Some(value) = line.strip_prefix("out_time_us=") {
                            if let Ok(us) = value.trim().parse::<u64>() {
                                progress
                                    .encoded_us
                                    .fetch_max(us, std::sync::atomic::Ordering::Relaxed);
                            }
                        } else if let Some(value) = line.strip_prefix("frame=") {
                            if let Ok(count) = value.trim().parse::<u64>() {
                                result.frames = result.frames.max(count);
                            }
                        } else if !line.trim().is_empty()
                            && (!line.contains('=') || line.contains("Error"))
                        {
                            result.detail = line.chars().take(240).collect();
                        }
                    }
                    result
                })
                .context("无法启动录屏监控线程")?,
        );
        Ok(encoder)
    }

    fn status(&mut self) -> Result<Option<ExitStatus>> {
        self.child.try_wait().context("无法检查 FFmpeg 进程")
    }

    fn check(&mut self, status: ExitStatus, min_frames: u64) -> Result<()> {
        let report = self
            .report
            .take()
            .and_then(|task| task.join().ok())
            .unwrap_or_default();
        if !status.success() {
            if report.detail.contains("Unknown encoder") {
                bail!("FFmpeg 缺少所需编码器（{}）", report.detail);
            }
            if report.detail.contains("No space left") {
                bail!("磁盘空间不足，无法保存视频");
            }
            bail!(
                "FFmpeg 处理失败，请检查录制区域、编码器或存储空间（{status}）{}",
                report.detail
            );
        }
        ensure!(
            report.frames >= min_frames,
            "有效帧不足，请录制更长的内容后再试"
        );
        Ok(())
    }

    fn finish(&mut self, limit: Duration, min_frames: u64) -> Result<()> {
        let deadline = Instant::now() + limit;
        loop {
            ensure!(!self.progress.cancelled(), "已取消导出");
            if let Some(status) = self.status()? {
                return self.check(status, min_frames);
            }
            ensure!(Instant::now() < deadline, "FFmpeg 处理超时，已中止");
            thread::sleep(Duration::from_millis(25));
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // Covers cancellation, shutdown, timeouts, and errors after spawn.
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

// Encode in a private sibling directory. Publish a complete file atomically
// with link(2), which unlike rename never replaces an existing destination.
struct Output {
    destination: PathBuf,
    temporary: PathBuf,
    retain: bool,
}

impl Output {
    fn new(destination: &Path) -> Result<Self> {
        let directory = destination
            .parent()
            .context("无效的保存目录")?
            .canonicalize()
            .context("无法打开保存目录")?;
        let name = destination.file_name().context("无效的输出文件名")?;
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let private = directory.join(format!(".neko-pix-{}-{stamp}", std::process::id()));
        DirBuilder::new()
            .mode(0o700)
            .create(&private)
            .context("无法创建录制临时目录")?;
        Ok(Self {
            destination: directory.join(name),
            temporary: private.join(name),
            retain: false,
        })
    }

    fn publish(mut self) -> Result<PathBuf> {
        let meta = fs::metadata(&self.temporary).context("FFmpeg 未生成文件")?;
        ensure!(meta.len() > 0, "FFmpeg 输出文件为空");
        // Retain a completed recording if the destination does not support
        // hard links or the user loses write access before finalization.
        self.retain = true;
        fs::set_permissions(&self.temporary, Permissions::from_mode(0o600))
            .with_context(|| format!("无法设置权限，文件保留在 {}", self.temporary.display()))?;
        for index in 0..10000 {
            let mut path = self.destination.clone();
            if index != 0 {
                let mut name = path.file_stem().context("无效的文件名")?.to_owned();
                name.push(format!("-{index}."));
                name.push(path.extension().context("缺少文件扩展名")?);
                path.set_file_name(name);
            }
            match fs::hard_link(&self.temporary, &path) {
                Ok(()) => {
                    self.retain = false;
                    return Ok(path);
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    return Err(e).with_context(|| {
                        format!("无法写入目标目录，文件保留在 {}", self.temporary.display())
                    });
                }
            }
        }
        bail!("同名文件过多，文件保留在 {}", self.temporary.display())
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if self.retain {
            return;
        }
        let _ = fs::remove_file(&self.temporary);
        if let Some(dir) = self.temporary.parent() {
            let _ = fs::remove_dir(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_root_bounds_without_extending_odd_edges() {
        let size = (640, 480);
        assert!(check_area(Rect::new(1, 1, 639, 479), size).is_ok());
        assert!(check_area(Rect::new(-1, 1, 12, 12), size).is_err());
        assert!(check_area(Rect::new(1, 1, i32::MAX, 1), size).is_err());
        assert!(check_area(Rect::new(1, 1, 0, 1), size).is_err());
    }
}
