//! Per-action output paths. Retention is opt-in and can only move unmodified
//! automatic copies made under this policy to the current user's Trash.
use crate::{export::Options, prefs::Prefs};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(Debug, Copy, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Route {
    #[default]
    Shot,
    Pin,
    Text,
    Movie,
    Scroll,
    Copy,
    Stick,
    Read,
}
impl Route {
    pub const ALL: [Route; 8] = [
        Self::Shot,
        Self::Pin,
        Self::Text,
        Self::Movie,
        Self::Scroll,
        Self::Copy,
        Self::Stick,
        Self::Read,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Shot => "保存截图",
            Self::Pin => "保存贴图",
            Self::Movie => "录屏导出",
            Self::Scroll => "长图分段",
            Self::Text => "识别文本",
            Self::Copy => "复制时存图",
            Self::Stick => "贴图时存图",
            Self::Read => "提字时存图",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Shot => "shot",
            Self::Pin => "pin",
            Self::Movie => "movie",
            Self::Scroll => "scroll",
            Self::Text => "text",
            Self::Copy => "copy",
            Self::Stick => "stick",
            Self::Read => "read",
        }
    }
    pub fn automatic(self) -> bool {
        matches!(self, Self::Copy | Self::Stick | Self::Read)
    }
    pub fn image_action(name: &str, pin: bool) -> Self {
        match name {
            "copy" => Self::Copy,
            "pin" | "pin-copy" => Self::Stick,
            "ocr" => Self::Read,
            _ if pin => Self::Pin,
            _ => Self::Shot,
        }
    }
}
#[derive(Debug, Copy, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Folder {
    #[default]
    Flat,
    Day,
    Month,
    Type,
    Orientation,
    Size,
}
impl Folder {
    pub const ALL: [Self; 6] = [
        Self::Flat,
        Self::Day,
        Self::Month,
        Self::Type,
        Self::Orientation,
        Self::Size,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "不分",
            Self::Day => "按日",
            Self::Month => "按月",
            Self::Type => "格式",
            Self::Orientation => "横竖",
            Self::Size => "尺寸",
        }
    }
    fn suffix(self) -> &'static str {
        match self {
            Self::Flat => "",
            Self::Day => "{date}",
            Self::Month => "{month}",
            Self::Type => "{ext}",
            Self::Orientation => "{orientation}",
            Self::Size => "{w}x{h}",
        }
    }
}
#[derive(Debug, Copy, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Keep {
    #[default]
    All,
    Latest20,
    Latest100,
    Week,
    Month,
}
impl Keep {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Latest20,
        Self::Latest100,
        Self::Week,
        Self::Month,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部保留",
            Self::Latest20 => "20 张",
            Self::Latest100 => "100 张",
            Self::Week => "7 天",
            Self::Month => "30 天",
        }
    }
    fn expired(self, index: usize, age: u64) -> bool {
        match self {
            Self::All => false,
            Self::Latest20 => index >= 20,
            Self::Latest100 => index >= 100,
            Self::Week => age >= 7 * 86400,
            Self::Month => age >= 30 * 86400,
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Rule {
    pub dir: String,
    pub template: String,
    pub folder: Folder,
    pub keep: Keep,
}
pub type Rules = BTreeMap<Route, Rule>;
impl Prefs {
    pub fn for_action(&self, route: Route) -> Options {
        let mut options = self.output.clone();
        if let Some(rule) = self.routes.get(&route) {
            if !rule.dir.is_empty() {
                options.dir = rule.dir.clone()
            }
            if !rule.template.is_empty() {
                options.template = rule.template.clone()
            }
            if rule.folder != Folder::Flat {
                if options.dir.is_empty() {
                    options.dir = crate::pictures_dir().to_string_lossy().into_owned();
                }
                options.dir = format!(
                    "{}/{}",
                    options.dir.trim_end_matches('/'),
                    rule.folder.suffix()
                );
            }
        }
        options
    }
    pub fn check_rules(&self) -> Result<()> {
        let mut len = 0;
        for (&action, rule) in &self.routes {
            ensure!(
                action.automatic() || rule.keep == Keep::All,
                "仅自动存图支持清理"
            );
            len += rule.template.len() + rule.dir.len();
            ensure!(len <= 24000, "分动作保存规则过长");
            self.for_action(action)
                .validate()
                .with_context(|| format!("{}规则无效", action.title()))?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
struct Identity {
    dev: u64,
    ino: u64,
    len: u64,
    change: i64,
    nanos: i64,
}
impl Identity {
    fn read(file: &Path) -> Option<Self> {
        let meta = fs::symlink_metadata(file).ok()?;
        if !meta.is_file() || meta.nlink() != 1 || meta.mode() & 0o077 != 0 {
            return None;
        }
        Some(Self {
            dev: meta.dev(),
            ino: meta.ino(),
            len: meta.len(),
            change: meta.ctime(),
            nanos: meta.ctime_nsec(),
        })
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Written {
    file: PathBuf,
    when: u64,
    stamp: Identity,
}
impl Written {
    fn new(file: &Path, when: u64) -> Option<Self> {
        let stamp = Identity::read(file)?;
        let file = file.canonicalize().ok()?;
        (Identity::read(&file).as_ref() == Some(&stamp)).then_some(Self { file, when, stamp })
    }
    fn same(&self) -> bool {
        self.file.is_absolute()
            && self.file.canonicalize().ok().as_ref() == Some(&self.file)
            && Identity::read(&self.file).as_ref() == Some(&self.stamp)
    }
}
fn maintain(
    entries: &mut Vec<Written>,
    new: Written,
    policy: Keep,
    mut trash: impl FnMut(&Path) -> bool,
) {
    let now = new.when;
    entries.retain(|entry| entry.file != new.file && entry.same());
    entries.insert(0, new);
    let mut rank = 0;
    entries.retain(|entry| {
        let expired = policy.expired(rank, now.saturating_sub(entry.when));
        rank += 1;
        // Keep the entry if Trash is unavailable. There is no unlink fallback.
        !(expired && entry.same() && trash(&entry.file))
    });
    entries.truncate(2048);
}
fn directory() -> Result<PathBuf> {
    let dir = directories::BaseDirs::new()
        .context("缺少用户目录")?
        .data_local_dir()
        .join("neko-pix/outputs");
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&dir)?;
    let meta = fs::symlink_metadata(&dir)?;
    // SAFETY: geteuid takes no pointers or arguments.
    ensure!(
        meta.is_dir() && meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0,
        "自动存图索引目录权限过宽"
    );
    Ok(dir)
}
fn write_ledger(route: Route, policy: Keep, path: Option<&Path>) -> Result<()> {
    ensure!(route.automatic(), "需要自动存图动作");
    let dir = directory()?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .mode(0o600)
        .create(true)
        .truncate(false)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dir.join("lock"))?;
    lock.lock()?;
    let file = dir.join(format!("{}.json", route.id()));
    if policy == Keep::All {
        if fs::symlink_metadata(&file).is_ok_and(|m| m.is_file()) {
            crate::prefs::atomic_write(&file, b"[]")?;
        }
        return Ok(());
    }
    let Some(path) = path else { return Ok(()) };
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let Some(new) = Written::new(path, now) else {
        return Ok(());
    };
    let mut entries: Vec<Written> = if file.try_exists()? {
        let m = fs::symlink_metadata(&file)?;
        ensure!(
            m.is_file() && m.len() <= 12 * 1024 * 1024,
            "自动存图索引无效"
        );
        serde_json::from_slice(&fs::read(&file)?)?
    } else {
        vec![]
    };
    maintain(&mut entries, new, policy, |p| {
        std::process::Command::new("gio")
            .env("GIO_USE_VFS", "local")
            .args(["trash", "--"])
            .arg(p)
            .stdin(std::process::Stdio::null())
            .status()
            .is_ok_and(|r| r.success())
    });
    crate::prefs::atomic_write(&file, &serde_json::to_vec(&entries)?)
}
pub fn record(route: Route, policy: Keep, path: &Path) {
    if policy != Keep::All
        && route.automatic()
        && let Err(e) = write_ledger(route, policy, Some(path))
    {
        log::warn!("已保存图片，自动整理未完成  {e}");
    }
}
pub fn reset_changed(old: &Prefs, next: &Prefs) {
    for kind in Route::ALL {
        if !kind.automatic() {
            continue;
        }
        if old.routes.get(&kind).is_some_and(|r| r.keep != Keep::All)
            && (old.routes.get(&kind) != next.routes.get(&kind)
                || old.output != next.output
                || !next.autosave)
        {
            // An old folder must never be pruned due to a new rule.
            if let Err(e) = write_ledger(kind, Keep::All, None) {
                log::warn!("无法清空自动整理索引  {e}")
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::Stamp;
    fn make(dir: &Path, index: u64) -> Written {
        let path = dir.join(format!("image {index}.png"));
        crate::prefs::atomic_write(&path, b"example").unwrap();
        Written::new(&path, index).unwrap()
    }
    #[test]
    fn default_and_overrides_are_separate() {
        let mut prefs = Prefs::default();
        prefs.output.dir = "/tmp/out".into();
        prefs.routes.insert(
            Route::Movie,
            Rule {
                dir: "/tmp/movies".into(),
                template: "test-{month}-{w}".into(),
                folder: Folder::Type,
                ..Default::default()
            },
        );
        let now = Stamp {
            date: 20261229,
            time: 110001,
            millis: 500,
        };
        let (path, name) = prefs
            .for_action(Route::Movie)
            .target_ext((1024, 768), now, "mp4")
            .unwrap();
        assert_eq!(path, PathBuf::from("/tmp/movies/mp4"));
        assert_eq!(name, "test-202612-1024");
        assert_eq!(prefs.for_action(Route::Shot), prefs.output);
        prefs.routes.get_mut(&Route::Movie).unwrap().keep = Keep::Week;
        assert!(prefs.checked().is_err());
    }
    #[test]
    fn modified_replaced_symlinked_and_linked_files_are_never_pruned() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path();
        let mut entries: Vec<_> = (1..=6).map(|i| make(base, i)).collect();
        fs::write(&entries[0].file, b"user change").unwrap();
        crate::prefs::atomic_write(&entries[1].file, b"replaced").unwrap();
        let backup = base.join("keep");
        fs::rename(&entries[2].file, &backup).unwrap();
        std::os::unix::fs::symlink(&backup, &entries[2].file).unwrap();
        fs::hard_link(&entries[3].file, base.join("manual")).unwrap();
        let last = entries[5].file.clone();
        let mut touched = vec![];
        maintain(&mut entries, make(base, 8 * 86400), Keep::Week, |p| {
            touched.push(p.to_owned());
            p != last
        });
        assert_eq!(touched, [base.join("image 5.png"), last.clone()]);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].file, last);
    }
    #[test]
    fn count_cleanup_only_selects_registered_excess() {
        let root = tempfile::tempdir().unwrap();
        let mut entries = Vec::new();
        let mut moved = Vec::new();
        for i in 0..23 {
            maintain(&mut entries, make(root.path(), i), Keep::Latest20, |p| {
                moved.push(p.to_owned());
                true
            })
        }
        assert_eq!(moved.len(), 3);
        assert_eq!(entries.len(), 20);
        assert_eq!(entries[0].when, 22);
        assert_eq!(entries[19].when, 3);
    }
}
