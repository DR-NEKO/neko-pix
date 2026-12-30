//! Serialized preferences contain no captured pixels, recognized text or paths
//! of previously opened files. Session-only state is kept separate.
pub mod anchors;
use crate::{color, config_dir, document::Rect};
use anyhow::{Context, Result, ensure};
use gpui::{App, Global};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gesture {
    #[default]
    Copy,
    Pin,
    Save,
    Ocr,
    None,
}
impl Gesture {
    pub fn command(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Pin => "pin",
            Self::Save => "save",
            Self::Ocr => "ocr",
            Self::None => "",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Copy => "复制",
            Self::Pin => "贴图",
            Self::Save => "保存",
            Self::Ocr => "提字",
            Self::None => "无",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Copy => Self::Pin,
            Self::Pin => Self::Save,
            Self::Save => Self::Ocr,
            Self::Ocr => Self::None,
            Self::None => Self::Copy,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub theme: Theme,
    pub accent: u32,
    pub handles: u8,
    pub anchors: anchors::AnchorStyle,
    // Old versions serialized their defaults alongside user choices.
    #[serde(default)]
    pub pin_defaults_version: u8,
    pub pin_menu_compact: bool,
    pub pin_menu_items: Vec<String>,
    pub pin_shadow: bool,
    pub pin_shadow_color: u32,
    pub pin_shadow_size: u32,
    pub pin_shadow_opacity: u32,
    pub dim: u8,
    pub pointer: bool,
    pub auto_qr: bool,
    pub auto_pin_ocr: bool,
    pub ocr_lang: crate::ocr::Language,
    pub quick_format: crate::ocr::format::Format,
    pub auto_lens: bool,
    #[serde(flatten)]
    pub colors: color::Groups,
    pub color_template: String,
    pub double_click: Gesture,
    pub middle: Gesture,
    pub preset: Option<Rect>,
    pub remember: bool,
    pub history_limit: usize,
    pub retention_days: u32,
    pub persist_history: bool,
    pub restore_pins: bool,
    pub minimal: bool,
    pub launcher: crate::launcher::Config,
    pub profiles: crate::workflow::Profiles,
    pub shortcuts: crate::shortcuts::Map,
    pub labels: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub toolbar_defaults_version: u8,
    pub output_tools: Vec<String>,
    pub tool_order: Vec<String>,
    pub visible_tools: usize,
    pub copy_pin: bool,
    pub drag_to_capture: bool,
    pub autosave: bool,
    pub output: crate::export::Options,
    pub routes: crate::routes::Rules,
    pub favorite_frame: Option<crate::frame::Style>,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            accent: 0x2ed6b9,
            handles: 10,
            anchors: Default::default(),
            pin_defaults_version: 1,
            pin_menu_compact: true,
            pin_menu_items: crate::pin::menu::default_items(),
            pin_shadow: true,
            pin_shadow_color: 0x2f99ff,
            pin_shadow_size: 16,
            pin_shadow_opacity: 60,
            dim: 51,
            pointer: false,
            auto_qr: true,
            auto_pin_ocr: true,
            ocr_lang: Default::default(),
            quick_format: Default::default(),
            auto_lens: true,
            colors: Default::default(),
            color_template: "0x{hex}".into(),
            double_click: Gesture::Copy,
            middle: Gesture::Pin,
            preset: None,
            remember: true,
            history_limit: 24,
            retention_days: 7,
            persist_history: false,
            restore_pins: false,
            minimal: false,
            launcher: Default::default(),
            profiles: crate::workflow::defaults(),
            shortcuts: Default::default(),
            labels: Default::default(),
            toolbar_defaults_version: 1,
            output_tools: crate::shortcuts::default_outputs(),
            tool_order: crate::shortcuts::default_order(),
            visible_tools: 10,
            copy_pin: false,
            drag_to_capture: false,
            autosave: false,
            output: Default::default(),
            routes: Default::default(),
            favorite_frame: None,
        }
    }
}
impl Global for Prefs {}
impl Prefs {
    pub fn color_pair(&self) -> [color::Format; 2] {
        self.colors.pairs[self.colors.active]
    }
    pub fn label<'a>(&'a self, scope: &str, id: &str, fallback: &'a str) -> &'a str {
        if self.labels.is_empty() {
            return fallback;
        }
        self.labels
            .get(&format!("{scope}.{id}"))
            .map_or(fallback, String::as_str)
    }
    pub fn checked(mut self) -> Result<Self> {
        use unicode_segmentation::UnicodeSegmentation;
        if self.toolbar_defaults_version == 0 {
            crate::shortcuts::migrate_outputs(&mut self.output_tools);
            self.toolbar_defaults_version = 1;
        }
        if self.pin_defaults_version == 0 {
            self.pin_defaults_version = 1;
            self.pin_menu_compact = true;
            self.pin_shadow = true;
            if self.pin_shadow_size == 12 {
                self.pin_shadow_size = 16;
            }
            if self.pin_shadow_opacity == 45 {
                self.pin_shadow_opacity = 60;
            }
        }
        let output_id = |id: &str| crate::shortcuts::OUTPUTS.iter().any(|v| v.0 == id);
        ensure!(
            (1..=10).contains(&self.output_tools.len())
                && self
                    .output_tools
                    .iter()
                    .enumerate()
                    .all(|(i, id)| output_id(id) && !self.output_tools[..i].contains(id)),
            "截图操作栏需包含 1–10 个不同的操作"
        );
        for (key, name) in &self.labels {
            let known = match key.split_once('.') {
                Some(("pin", id)) => {
                    id != "destroy" && crate::pin::menu::LIST.iter().any(|v| v.0 == id)
                }
                Some(("editor", id)) => {
                    output_id(id) || crate::editor::TOOLS.iter().any(|v| v.1 == id)
                }
                _ => false,
            };
            ensure!(
                known
                    && !name.trim().is_empty()
                    && !name.chars().any(char::is_control)
                    && name.len() <= 128
                    && name.graphemes(true).count() <= 8,
                "菜单或工具名称无效"
            );
        }
        ensure!(
            (1..=200).contains(&self.history_limit) && self.retention_days <= 365,
            "历史保留数量或时间无效"
        );
        ensure!(
            self.accent <= 0xffffff
                && (5..=16).contains(&self.handles)
                && self.dim <= 90
                && self.anchors.valid(self.handles),
            "选区外观配置无效"
        );
        ensure!(
            self.pin_shadow_color <= 0xffffff
                && (4..=32).contains(&self.pin_shadow_size)
                && (10..=100).contains(&self.pin_shadow_opacity),
            "贴图外阴影颜色、大小或不透明度无效"
        );
        ensure!(
            self.colors.active < self.colors.pairs.len()
                && self.colors.pairs.iter().all(|[a, b]| a != b),
            "请选择有效的取色切换组，每组须包含两种不同格式"
        );
        ensure!(
            self.color_template.len() <= 180 && !self.color_template.trim().is_empty(),
            "取色模板为空或过长"
        );
        if let Some(r) = self.preset {
            ensure!(r.valid(), "预设选区无效")
        }
        for (i, entry) in self.launcher.entries.iter().enumerate() {
            ensure!(
                !self.launcher.entries[..i].contains(entry),
                "请为悬浮条设置不同的动作"
            );
        }
        ensure!(
            crate::pin::menu::valid_items(&self.pin_menu_items),
            "简略菜单需要至少一项，且不能包含重复或未知操作"
        );
        crate::workflow::validate(&self.profiles)?;
        crate::shortcuts::check(&self.shortcuts)?;
        let mut tools = self.tool_order.clone();
        tools.sort();
        let mut defaults = crate::shortcuts::default_order();
        defaults.sort();
        ensure!(
            tools == defaults && (1..=10).contains(&self.visible_tools),
            "工具栏顺序或数量无效"
        );
        if let Some(style) = self.favorite_frame {
            style.validate()?
        }
        self.output.validate()?;
        self.check_rules()?;
        Ok(self)
    }
    pub fn load() -> Result<Self> {
        let file = config_dir().join("options.json");
        if !file.try_exists()? {
            return Ok(Self::default());
        }
        Self::read(&file)
    }
    pub fn read(file: &Path) -> Result<Self> {
        ensure!(fs::metadata(file)?.len() <= 65536, "配置文件过大");
        let mut settings: Self =
            serde_json::from_slice(&fs::read(file)?).context("无法读取设置")?;
        crate::shortcuts::migrate(&mut settings.shortcuts);
        settings.checked()
    }
    pub fn store(&self) -> Result<()> {
        atomic_write(
            &config_dir().join("options.json"),
            &serde_json::to_vec_pretty(self)?,
        )
    }
}
pub fn update(cx: &mut App, apply: impl FnOnce(&mut Prefs)) -> Result<()> {
    let mut prefs = cx.global::<Prefs>().clone();
    apply(&mut prefs);
    let prefs = prefs.checked()?;
    let new_drag = if prefs.drag_to_capture && cx.global::<crate::Core>().drag.is_none() {
        Some(crate::xdesktop::drag::bind(
            cx.global::<crate::Core>().commands.clone(),
        )?)
    } else {
        None
    };
    prefs.store()?;
    if !prefs.drag_to_capture || new_drag.is_some() {
        cx.global_mut::<crate::Core>().drag = new_drag;
    }
    crate::routes::reset_changed(cx.global::<Prefs>(), &prefs);
    crate::history::configure(&prefs, cx);
    crate::ui::set_theme(prefs.theme, cx);
    let changed = cx.global::<Prefs>().launcher != prefs.launcher
        || cx.global::<Prefs>().profiles != prefs.profiles;
    cx.set_global(prefs);
    if changed {
        crate::launcher::sync(cx);
    }
    cx.refresh_windows();
    Ok(())
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("找不到目录")?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(parent)?;
    let seq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let tmp = parent.join(format!(".neko-{}-{seq}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .mode(0o600)
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let result = file
        .write_all(bytes)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    Ok(result?)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_outputs_and_labels_are_checked() {
        let mut p = Prefs {
            visible_tools: 1,
            output_tools: vec!["horizontal".into()],
            ..Default::default()
        };
        p.labels.insert("editor.move".into(), "移动".into());
        p.labels.insert("pin.copy".into(), "拷贝图片".into());
        assert_eq!(p.label("editor", "move", "V"), "移动");
        assert_eq!(crate::shortcuts::outputs(&p, true)[0].0, "pin");
        assert!(p.clone().checked().is_ok());
        for key in ["pin.destroy", "other.copy", "editor.unknown"] {
            let mut bad = p.clone();
            bad.labels.insert(key.into(), "测试".into());
            assert!(bad.checked().is_err());
        }
        for list in [vec![], vec!["copy", "copy"], vec!["fake"]] {
            p.output_tools = list.into_iter().map(String::from).collect();
            assert!(p.clone().checked().is_err());
        }
    }
    #[test]
    fn removing_the_picker_survives_a_restart() {
        let old = r#"{"output_tools":["undo","redo","scroll","video","ocr","pin","save-as","close","copy"]}"#;
        let mut prefs = serde_json::from_str::<Prefs>(old)
            .unwrap()
            .checked()
            .unwrap();
        assert_eq!(prefs.output_tools, crate::shortcuts::default_outputs());
        prefs.output_tools.retain(|s| s != "pick-color");
        let loaded = serde_json::from_slice::<Prefs>(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert_eq!(loaded.checked().unwrap(), prefs);
    }
    #[test]
    fn color_group_order_overrides_the_legacy_default() {
        use crate::color::Format::*;
        for (json, pair) in [
            (
                r#"{"color_format":"Hex","color_pairs":[["Hex","Rgb"],["Hsl","Hsv"]],"active_color_pair":1}"#,
                [Hsl, Hsv],
            ),
            (
                r#"{"color_format":"Custom","color_pairs":[["Hex","Rgb"]]}"#,
                [Hex, Rgb],
            ),
            (r#"{"color_format":"Custom"}"#, [Custom, Hex]),
            (r#"{"color_format":"Rgb"}"#, [Rgb, Hex]),
            (r#"{"color_format":"Hex"}"#, [Hex, Rgb]),
        ] {
            let prefs = serde_json::from_str::<Prefs>(json)
                .unwrap()
                .checked()
                .unwrap();
            assert_eq!(prefs.color_pair(), pair);
            let saved = serde_json::to_string(&prefs).unwrap();
            assert!(!saved.contains("color_format"));
            assert_eq!(
                serde_json::from_str::<Prefs>(&saved)
                    .unwrap()
                    .checked()
                    .unwrap(),
                prefs
            );
        }
    }
    #[test]
    fn color_pairs_require_two_distinct_formats_and_an_active_group() {
        use crate::color::Format::*;
        let mut p = serde_json::from_str::<Prefs>("{}")
            .unwrap()
            .checked()
            .unwrap();
        assert_eq!(p.color_pair(), [Hex, Rgb]);
        p.colors.pairs.push([Hsl, Custom]);
        p.colors.active = 1;
        let saved = serde_json::to_string(&p).unwrap();
        let loaded = serde_json::from_str::<Prefs>(&saved)
            .unwrap()
            .checked()
            .unwrap();
        assert_eq!(loaded.color_pair(), [Hsl, Custom]);
        assert!(!saved.contains("color_format"));
        for groups in [r#"[["Hex"]]"#, r#"[["Hex","Rgb","Hsl"]]"#] {
            assert!(
                serde_json::from_str::<Prefs>(&format!(r#"{{"color_pairs":{groups}}}"#)).is_err()
            );
        }
        p.colors.pairs.pop();
        assert!(p.clone().checked().is_err());
        p.colors.active = 0;
        p.colors.pairs[0] = [Hex, Hex];
        assert!(p.clone().checked().is_err());
        p.colors.pairs.clear();
        assert!(p.checked().is_err());
    }
    #[test]
    fn auto_lens_defaults_on_and_can_be_disabled() {
        let mut p = serde_json::from_str::<Prefs>("{}")
            .unwrap()
            .checked()
            .unwrap();
        assert!(p.auto_lens);
        p.auto_lens = false;
        let loaded = serde_json::from_slice::<Prefs>(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert!(!loaded.checked().unwrap().auto_lens);
    }
    #[test]
    fn compact_pin_menu_settings_roundtrip_and_validate() {
        let mut p = serde_json::from_str::<Prefs>("{}")
            .unwrap()
            .checked()
            .unwrap();
        assert!(p.pin_menu_compact);
        let full: Prefs = serde_json::from_str(r#"{"pin_menu_compact":false}"#).unwrap();
        assert!(!full.pin_menu_compact);
        assert_eq!(p.pin_menu_items, crate::pin::menu::default_items());
        p.pin_menu_compact = true;
        p.pin_menu_items = vec!["save".into(), "copy".into()];
        let loaded: Prefs = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(loaded.checked().unwrap(), p);
        for invalid in [
            vec![],
            vec!["copy", "copy"],
            vec!["expand"],
            vec!["unknown"],
        ] {
            p.pin_menu_items = invalid.into_iter().map(String::from).collect();
            assert!(p.clone().checked().is_err());
        }
    }
    #[test]
    fn upgrade_pin_defaults_once_without_losing_customizations() {
        let legacy = r#"{"pin_menu_compact":false,"pin_menu_items":["save","copy"],
            "pin_shadow":false,"pin_shadow_size":12,"pin_shadow_opacity":45,"pin_shadow_color":1234}"#;
        let mut p = serde_json::from_str::<Prefs>(legacy)
            .unwrap()
            .checked()
            .unwrap();
        assert!(p.pin_menu_compact && p.pin_shadow);
        assert_eq!(p.pin_menu_items, ["save", "copy"]);
        assert_eq!(
            (p.pin_shadow_size, p.pin_shadow_opacity, p.pin_shadow_color),
            (16, 60, 1234)
        );
        let custom = legacy.replace(":12,", ":22,").replace(":45,", ":75,");
        let custom = serde_json::from_str::<Prefs>(&custom)
            .unwrap()
            .checked()
            .unwrap();
        assert_eq!(
            (custom.pin_shadow_size, custom.pin_shadow_opacity),
            (22, 75)
        );
        p.pin_menu_compact = false;
        p.pin_shadow = false;
        p.pin_shadow_size = 12;
        p.pin_shadow_opacity = 45;
        let saved = serde_json::to_vec(&p).unwrap();
        assert_eq!(
            serde_json::from_slice::<Prefs>(&saved)
                .unwrap()
                .checked()
                .unwrap(),
            p
        );
    }

    #[test]
    fn pin_shadow_preserves_legacy_settings_and_checks_bounds() {
        let mut p = serde_json::from_str::<Prefs>(r#"{"handles":8,"copy_pin":true}"#)
            .unwrap()
            .checked()
            .unwrap();
        assert!(p.copy_pin && p.pin_shadow);
        assert_eq!(p.handles, 8);
        assert_eq!(
            (p.pin_shadow_color, p.pin_shadow_size, p.pin_shadow_opacity),
            (0x2f99ff, 16, 60)
        );
        p.pin_shadow = true;
        p.pin_shadow_color = 0x4500c0;
        for (size, opacity) in [(4, 10), (32, 100)] {
            p.pin_shadow_size = size;
            p.pin_shadow_opacity = opacity;
            let saved = serde_json::to_vec(&p).unwrap();
            assert_eq!(
                serde_json::from_slice::<Prefs>(&saved)
                    .unwrap()
                    .checked()
                    .unwrap(),
                p
            );
        }
        for (size, opacity) in [(3, 45), (33, 45), (12, 9), (12, 101)] {
            assert!(
                Prefs {
                    pin_shadow_size: size,
                    pin_shadow_opacity: opacity,
                    ..p.clone()
                }
                .checked()
                .is_err()
            );
        }
        p.pin_shadow_color = 0x1000000;
        assert!(p.checked().is_err());
    }

    #[test]
    fn preferences_handle_upgrades_and_corrupt_values() {
        let p: Prefs = serde_json::from_str(r#"{"pointer":true}"#).unwrap();
        assert_eq!(p.middle, Gesture::Pin);
        assert!(p.pointer && !p.persist_history);
        assert!(
            Prefs {
                dim: 100,
                ..p.clone()
            }
            .checked()
            .is_err()
        );
        assert!(
            Prefs {
                preset: Some(Rect::new(i32::MAX, 1, 1, 1)),
                ..p
            }
            .checked()
            .is_err()
        );
    }
}
