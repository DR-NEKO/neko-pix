use super::*;

fn local_tree() -> Option<PathBuf> {
    let path = directories::BaseDirs::new()?
        .data_local_dir()
        .join("neko-pix/media/current/usr")
        .canonicalize()
        .ok()?;
    (path.join("bin/ffmpeg").is_file() && path.join("bin/ffprobe").is_file()).then_some(path)
}
// A desktop login may predate the creation of ~/.local/bin. Recognize
// only the co-installed pair from the verified user package tree. Other
// custom commands keep the regular PATH search order.
fn user_bin(home: &Path) -> Option<PathBuf> {
    let base = home.join(".local");
    let bin = base.join("bin");
    let opt = base.join("opt").canonicalize().ok()?;
    let mut parent = None;
    for name in ["ffmpeg", "ffprobe"] {
        let path = bin.join(name).canonicalize().ok()?;
        let folder = path
            .strip_prefix(&opt)
            .ok()?
            .components()
            .next()?
            .as_os_str()
            .to_str()?;
        if !folder.starts_with("ffmpeg-")
            || !path.is_file()
            || path.metadata().ok()?.permissions().mode() & 0o111 == 0
            || parent.is_some_and(|p: PathBuf| Some(p.as_path()) != path.parent())
        {
            return None;
        }
        parent = Some(path.parent()?.to_owned());
    }
    Some(bin)
}
fn installed_user_bin() -> Option<PathBuf> {
    user_bin(directories::BaseDirs::new()?.home_dir())
}
pub(super) fn tool(name: &str) -> Command {
    if let Some(tree) = local_tree() {
        let mut cmd = Command::new(tree.join("bin").join(name));
        let path = tree.join(format!("lib/{}-linux-gnu", std::env::consts::ARCH));
        let original = std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default();
        let paths = std::iter::once(path)
            .chain(std::env::split_paths(&original).filter(|p| !p.as_os_str().is_empty()));
        if let Ok(value) = std::env::join_paths(paths) {
            cmd.env("LD_LIBRARY_PATH", value);
        }
        cmd
    } else if let Some(dir) = installed_user_bin() {
        Command::new(dir.join(name))
    } else {
        Command::new(name)
    }
}
fn available(list: &str, flag: &str, name: &str) -> bool {
    list.lines().any(|line| {
        let mut fields = line.split_whitespace();
        let Some(mode) = fields.next() else {
            return false;
        };
        let enabled = if flag == "-devices" {
            mode.starts_with('D')
        } else {
            mode.starts_with(['V', 'A'])
        };
        enabled
            && fields
                .next()
                .is_some_and(|names| names.split(',').any(|n| n == name))
    })
}
fn supports(flag: &str, features: &[&str]) -> Result<()> {
    let mut cmd = tool("ffmpeg");
    cmd.args(["-hide_banner", flag]);
    let bytes = devices::probe(cmd, Duration::from_secs(8)).context("找不到可用的 FFmpeg")?;
    let text = String::from_utf8_lossy(&bytes);
    for f in features {
        ensure!(available(&text, flag, f), "当前 FFmpeg 缺少 {f}");
    }
    Ok(())
}
pub fn check() -> Result<String> {
    supports("-devices", &["x11grab"])?;
    supports("-encoders", &["libx264", "gif", "libwebp", "aac"])?;
    let mut cmd = tool("ffprobe");
    cmd.args(["-version"]);
    devices::probe(cmd, Duration::from_secs(8)).context("找不到配套的 ffprobe")?;
    Ok(if local_tree().is_some() {
        "已使用 NekoPix 独立媒体工具"
    } else if installed_user_bin().is_some() {
        "已使用用户目录 FFmpeg"
    } else {
        "已使用 PATH 中的 FFmpeg"
    }
    .into())
}
pub fn check_inputs(plan: &Plan) -> Result<()> {
    if plan.system.is_some() || plan.mic.is_some() {
        supports("-devices", &["pulse"])
            .context("FFmpeg 未提供声音输入，可在录屏选项中关闭声音")?;
    }
    if plan.camera.is_some() {
        supports("-devices", &["v4l2"]).context("FFmpeg 未提供 V4L2，可在录屏选项中关闭摄像头")?;
    }
    Ok(())
}
pub fn install() -> Result<String> {
    let out = Command::new("bash")
        .args(["-c", include_str!("../../scripts/ubuntu-ffmpeg.sh")])
        .stdin(Stdio::null())
        .output()?;
    if !out.status.success() {
        let tail = String::from_utf8_lossy(&out.stderr);
        bail!(
            "准备媒体工具失败  {}",
            tail.lines()
                .next_back()
                .unwrap_or("请检查 Ubuntu 软件索引和网络")
                .chars()
                .take(240)
                .collect::<String>()
        );
    }
    check()
}
pub fn cli(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        None | Some("check") => {
            println!("{}", check()?);
            for name in ["ffmpeg", "ffprobe"] {
                let mut cmd = tool(name);
                let program = cmd.get_program().to_string_lossy().into_owned();
                cmd.args(["-version"]);
                let out = devices::probe(cmd, Duration::from_secs(8))?;
                let version = String::from_utf8_lossy(&out)
                    .split_whitespace()
                    .nth(2)
                    .unwrap_or("未知版本")
                    .to_owned();
                println!("{program}  {version}");
            }
            for (name, label) in [("pulse", "声音"), ("v4l2", "摄像头")] {
                println!(
                    "{label}输入  {name}  {}",
                    if supports("-devices", &[name]).is_ok() {
                        "支持"
                    } else {
                        "未提供"
                    }
                );
            }
            let d = Devices::list();
            for (name, group) in [
                ("系统", &d.system),
                ("麦克风", &d.mic),
                ("摄像头", &d.cameras),
            ] {
                for source in group {
                    println!("{}  {}  {}", name, source.id, source.label)
                }
            }
            if let Some(w) = d.warning {
                println!("{w}")
            }
        }
        Some("install") if args.len() == 1 => println!("{}", install()?),
        _ => bail!("用法  neko-pix media [check | install]"),
    }
    Ok(())
}
/// Minimum reserve for closing the current part and writing its header.
pub(super) fn check_space(path: &Path) -> Result<()> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};
    let path = CString::new(path.as_os_str().as_bytes())?;
    let mut stat = MaybeUninit::uninit();
    // SAFETY: path is a NUL-terminated string. statvfs initializes the whole
    // structure only on success. Use space available to an unprivileged user.
    if unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error()).context("无法检查录屏磁盘");
    }
    let stat = unsafe { stat.assume_init() };
    ensure!(
        stat.f_bavail.saturating_mul(stat.f_frsize) > 64 * 1024 * 1024,
        "录屏可用空间不足 64 MiB，请释放空间后重试"
    );
    Ok(())
}

pub(super) fn on_parent_exit(cmd: &mut Command, signal: i32) {
    use std::os::unix::process::CommandExt;
    let parent = std::process::id();
    // SAFETY: only async-signal-safe syscalls are made between fork and exec.
    // Recheck the parent to close the race where it died before prctl.
    unsafe {
        cmd.pre_exec(move || {
            libc::umask(0o077);
            if libc::prctl(libc::PR_SET_PDEATHSIG, signal, 0, 0, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::getppid() as u32 != parent {
                return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn device_aliases_and_direction_are_respected() {
        let list = " D  x11grab  X11\n DE video4linux2,v4l2 Video4Linux2\n  E pulse  Pulse\n";
        assert!(available(list, "-devices", "v4l2"));
        assert!(available(list, "-devices", "x11grab"));
        assert!(!available(list, "-devices", "pulse"));
        assert!(!available(list, "-devices", "Video4Linux2"));
        assert!(!available(
            " V....D libx264rgb  libx264 RGB",
            "-encoders",
            "libx264"
        ));
        assert!(available(" A..... aac  AAC", "-encoders", "aac"));
    }
    #[test]
    fn only_recognizes_paired_local_tools_with_execute_permissions() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let bin = path.join(".local/bin");
        let installed = path.join(".local/opt/ffmpeg-6.1.1/bin");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&installed).unwrap();
        for name in ["ffmpeg", "ffprobe"] {
            let file = installed.join(name);
            fs::write(&file, "sample").unwrap();
            symlink(&file, bin.join(name)).unwrap();
            assert!(user_bin(path).is_none());
            fs::set_permissions(file, Permissions::from_mode(0o700)).unwrap();
        }
        assert_eq!(user_bin(path).as_ref(), Some(&bin));
        fs::rename(installed, path.join(".local/opt/moved")).unwrap();
        assert!(user_bin(path).is_none());
    }
}
