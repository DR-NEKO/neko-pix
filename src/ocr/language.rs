//! System packages remain read-only. Separately imported traineddata lives
//! inside the user's data directory and is loaded only for that language.
use super::*;
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Language {
    #[default]
    Mixed,
    Chinese,
    English,
    Traditional,
    Japanese,
    Korean,
    French,
    German,
    Spanish,
    Russian,
}
impl Language {
    pub const ALL: [Language; 10] = [
        Self::Mixed,
        Self::Chinese,
        Self::English,
        Self::Traditional,
        Self::Japanese,
        Self::Korean,
        Self::French,
        Self::German,
        Self::Spanish,
        Self::Russian,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::Mixed => "auto",
            Self::Chinese => "chi_sim",
            Self::English => "eng",
            Self::Traditional => "chi_tra",
            Self::Japanese => "jpn",
            Self::Korean => "kor",
            Self::French => "fra",
            Self::German => "deu",
            Self::Spanish => "spa",
            Self::Russian => "rus",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Mixed => "中英混排",
            Self::Chinese => "简体中文",
            Self::English => "英语",
            Self::Traditional => "繁体中文",
            Self::Japanese => "日语",
            Self::Korean => "韩语",
            Self::French => "法语",
            Self::German => "德语",
            Self::Spanish => "西班牙语",
            Self::Russian => "俄语",
        }
    }
    pub fn single(id: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|l| l.id() == id && *l != Self::Mixed)
            .context("只接受带有正确语言代号的离线包，例如 jpn.traineddata")
    }
    fn file(self) -> PathBuf {
        directory().join(format!("{}.traineddata", self.id()))
    }
    pub fn imported(self) -> bool {
        self.file().symlink_metadata().is_ok_and(|m| m.is_file())
    }
    pub(super) fn resolve(self, cancel: &AtomicBool) -> Result<Spec> {
        if self != Self::Mixed && self.imported() {
            return Ok(Spec {
                code: self.id(),
                dir: Some(directory()),
            });
        }
        let system = list(cancel)?;
        let code = if self == Self::Mixed {
            select_languages(&system)?
        } else {
            ensure!(
                system.lines().any(|s| s.trim() == self.id()),
                "缺少{}语言包，请导入 {}.traineddata，或通过 APT 安装 tesseract-ocr-{}",
                self.name(),
                self.id(),
                self.id().replace('_', "-")
            );
            self.id()
        };
        Ok(Spec { code, dir: None })
    }
}
fn directory() -> PathBuf {
    crate::history::storage().join("tessdata")
}
pub(super) struct Spec {
    pub code: &'static str,
    pub dir: Option<PathBuf>,
}
pub fn list(cancel: &AtomicBool) -> Result<String> {
    let (mut out, extras) = exchange_controlled(
        Command::new("tesseract").arg("--list-langs"),
        vec![],
        Instant::now() + Duration::from_secs(6),
        cancel,
    )?;
    out.push(b'\n');
    out.extend(extras);
    Ok(String::from_utf8_lossy(&out).into_owned())
}
pub fn install(source: &Path) -> Result<Language> {
    ensure!(
        source.extension() == Some("traineddata".as_ref()),
        "请选择单个 .traineddata 文件"
    );
    let language = Language::single(
        source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default(),
    )?;
    const LIMIT: u64 = 128 * 1024 * 1024;
    let meta = source.metadata().context("无法找到语言包文件")?;
    ensure!(
        meta.is_file() && (4096..=LIMIT).contains(&meta.len()),
        "语言包需为 4 KiB 至 128 MiB 的常规文件"
    );
    let dir = directory();
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    ensure!(dir.symlink_metadata()?.is_dir(), "语言目录无效");
    ensure!(
        !language.file().try_exists()?,
        "本机已经导入了此语言，需先移除旧包"
    );
    let staging = tempfile::tempdir_in(&dir)?;
    let file = staging
        .path()
        .join(format!("{}.traineddata", language.id()));
    let mut writer = fs::File::create_new(&file)?;
    let bytes = io::copy(&mut fs::File::open(source)?.take(LIMIT + 1), &mut writer)?;
    ensure!(bytes == meta.len(), "语言包在导入期间发生变化");
    writer.sync_all()?;
    drop(writer);
    // Validate through the same native engine before committing. Use a
    // generated blank image, never pixels from an open selection.
    let mut blank = b"P5\n96 48\n255\n".to_vec();
    blank.resize(blank.len() + 96 * 48, 255);
    let (_, err) = exchange_controlled(
        Command::new("tesseract")
            .args(["stdin", "stdout", "-l", language.id(), "--tessdata-dir"])
            .arg(staging.path())
            .args(["--psm", "6", "--dpi", "300"])
            .env("OMP_THREAD_LIMIT", "1"),
        blank,
        Instant::now() + Duration::from_secs(15),
        &AtomicBool::new(false),
    )
    .context("本地 Tesseract 无法读取这个语言包")?;
    ensure!(
        !String::from_utf8_lossy(&err).contains("Failed loading language"),
        "语言包校验失败"
    );
    fs::hard_link(&file, language.file()).context("无法保存语言包，已有文件不会被覆盖")?;
    Ok(language)
}
pub fn remove(language: Language) -> Result<()> {
    ensure!(
        language != Language::Mixed && language.imported(),
        "只能移除 NekoPix 自行导入的语言包"
    );
    fs::remove_file(language.file()).context("语言包移除失败")
}
pub fn cli(args: &[String]) -> Result<()> {
    match args {
        [] => {
            let system = list(&AtomicBool::new(false))?;
            for l in Language::ALL.into_iter().skip(1) {
                let state = if l.imported() {
                    "应用内已导入"
                } else if system.lines().any(|s| s.trim() == l.id()) {
                    "系统可用"
                } else {
                    "未安装"
                };
                println!("{}\t{}\t{state}", l.id(), l.name())
            }
        }
        [cmd, arg] if cmd == "install" => {
            let lang = install(Path::new(arg))?;
            println!("已导入 {} ({})", lang.name(), lang.id())
        }
        [cmd, arg] if cmd == "remove" => {
            let lang = Language::single(arg)?;
            let mut prefs = crate::prefs::Prefs::load()?;
            remove(lang)?;
            if prefs.ocr_lang == lang {
                prefs.ocr_lang = Language::Mixed;
                prefs.store()?;
            }
            if std::env::var_os("DISPLAY").is_some() {
                let _ = crate::primary(&crate::Command::RemovedModel(lang));
            }
            println!("已移除应用语言包 {arg}")
        }
        _ => bail!("用法  neko-pix models [install FILE.traineddata | remove LANG]"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Language;
    #[test]
    fn file_names_are_a_closed_list() {
        for id in ["../eng", "auto", "--psm", "jpn/kor", "eng+chi_sim", "osd"] {
            assert!(Language::single(id).is_err())
        }
        assert_eq!(Language::single("kor").unwrap().name(), "韩语")
    }
}
