//! Nautilus scripts are opt-in. The packaged Open With handler works
//! independently and never makes changes to a user's MIME defaults.
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
};

fn path() -> Result<PathBuf> {
    let dirs = directories::BaseDirs::new().context("找不到用户目录")?;
    Ok(dirs.data_dir().join("nautilus/scripts/NekoPix 贴图"))
}
fn program() -> Result<String> {
    let exe = std::env::current_exe()?;
    let path = exe.to_str().context("程序路径不是有效的 UTF-8")?;
    ensure!(
        exe.is_absolute() && !path.chars().any(char::is_control),
        "程序路径含有控制字符"
    );
    Ok(format!(
        "#!/bin/sh\n# NekoPix Nautilus action v1\n[ \"$#\" -gt 0 ] || exit 0\nexec '{}' open \"$@\"\n",
        path.replace('\'', "'\\''")
    ))
}

fn present(target: &Path) -> Result<bool> {
    let info = match fs::symlink_metadata(target) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        info.is_file() && info.len() <= 16384 && fs::read(target)? == program()?.as_bytes(),
        "已有其他同名脚本，已保留原文件"
    );
    Ok(true)
}

fn change(target: &Path, on: bool) -> Result<()> {
    if on == present(target)? {
        return Ok(());
    }
    if on {
        let dir = target.parent().context("脚本目录无效")?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(program()?.as_bytes())?;
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o700))?;
        tmp.persist_noclobber(target)?;
    } else {
        fs::remove_file(target)?;
    }
    Ok(())
}
pub fn enabled() -> bool {
    path().and_then(|p| present(&p)).unwrap_or(false)
}
pub fn set(on: bool) -> Result<()> {
    change(&path()?, on)
}
pub fn cli(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str).unwrap_or("status") {
        "enable" if args.len() == 1 => set(true)?,
        "disable" if args.len() == 1 => set(false)?,
        "status" if args.len() <= 1 => {}
        _ => anyhow::bail!("用法  neko-pix desktop [status | enable | disable]"),
    }
    let target = path()?;
    println!(
        "Nautilus  {}  {}",
        if present(&target)? {
            "已启用"
        } else {
            "未启用"
        },
        target.display()
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scripts_are_optional_private_and_non_destructive() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nautilus/scripts/NekoPix 贴图");
        assert!(!present(&path).unwrap());
        change(&path, true).unwrap();
        change(&path, true).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .ends_with(" open \"$@\"\n")
        );
        change(&path, false).unwrap();
        change(&path, false).unwrap();
        fs::write(&path, b"existing").unwrap();
        for enabled in [false, true] {
            assert!(change(&path, enabled).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"existing");
        }
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(change(&link, true).is_err());
        assert!(change(&link, false).is_err());
        assert!(link.is_symlink());
    }
}
