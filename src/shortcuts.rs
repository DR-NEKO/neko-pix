//! Window-local bindings are resolved only after text edit and dialog
//! handlers. They never install passive grabs on the desktop.
use crate::{editor::TOOLS, prefs::Prefs};
use anyhow::{Result, ensure};
use gpui::Keystroke;
use std::collections::{BTreeMap, HashSet};
pub type Map = BTreeMap<String, String>;
pub type Action = (&'static str, &'static str, &'static str);
const EDITOR: &[Action] = &[
    ("copy", "复制图片", "ctrl-c"),
    ("collage", "加入拼图", "ctrl-j"),
    ("save-as", "另存为", "ctrl-s"),
    ("save", "快速保存", "ctrl-shift-s"),
    ("print", "打印预览", "ctrl-p"),
    ("pin", "贴图", "2"),
    ("pin-copy", "贴图并复制", "ctrl-shift-t"),
    ("live", "窗口贴图", "alt-w"),
    ("return-paste", "本次复制后粘回", "ctrl-shift-v"),
    ("ocr", "识别文字", "shift-c"),
    ("scan", "二维码与条码", "ctrl-k"),
    ("redact", "自动脱敏", "ctrl-shift-m"),
    ("quick-text", "提字并复制", "ctrl-shift-x"),
    ("scroll", "竖向长截图", "l"),
    ("horizontal", "横向长截图", "shift-l"),
    ("video", "静音快录", "g"),
    ("video-options", "录屏选项", "shift-g"),
    ("size", "精确选区", "d"),
    ("crop", "裁剪贴图", "k"),
    ("private", "私密模式", "q"),
    ("color", "复制色值", "c"),
    ("position", "复制坐标", "shift-i"),
    ("cutout", "自由选区", "s"),
    ("beauty", "画布美化", "shift-b"),
    ("undo", "撤销", "ctrl-z"),
    ("redo", "重做", "ctrl-y"),
    ("duplicate", "复制标注", "ctrl-d"),
    ("refresh", "刷新底图", "f5"),
    ("watermark", "添加水印", "shift-w"),
    ("swatch", "生成色卡", "alt-space"),
    ("pick-color", "取色器", "f2"),
];
const PIN: &[Action] = &[
    ("pen", "编辑贴图", "space"),
    ("select-text", "图上选字", "y"),
    ("ocr", "识别文字", "shift-c"),
    ("scan", "二维码与条码", "ctrl-k"),
    ("quick-text", "提字并复制", "ctrl-shift-x"),
    ("copy", "复制图片", "ctrl-c"),
    ("collage", "加入拼图", "ctrl-j"),
    ("original", "复制原文", "ctrl-shift-c"),
    ("save-as", "另存为", "ctrl-s"),
    ("save", "快速保存", "ctrl-shift-s"),
    ("print", "打印预览", "ctrl-p"),
    ("pin", "切换置顶", "t"),
    ("lock", "锁定", "l"),
    ("through", "穿透", "alt-p"),
    ("duplicate", "复制贴图", "ctrl-d"),
    ("rotate-right", "右转", "r"),
    ("rotate", "左转", "shift-r"),
    ("flip", "左右翻转", "f"),
    ("flip-v", "上下翻转", "shift-f"),
    ("contrast", "灰度", "b"),
    ("negative", "反色", "i"),
    ("reset", "复位效果", "0"),
    ("normal", "原始大小", "1"),
    ("minimize", "缩略模式", "m"),
    ("hide", "隐藏", "h"),
    ("private", "私密模式", "q"),
    ("more", "更多操作", "f10"),
];
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Editor,
    Pin,
}
impl Scope {
    pub fn actions(self) -> Vec<Action> {
        if self == Self::Pin {
            PIN.to_vec()
        } else {
            TOOLS
                .iter()
                .map(|&(_, id, label, key)| (id, label, key))
                .chain(EDITOR.iter().copied())
                .collect()
        }
    }
    pub fn name(self, id: &str) -> String {
        format!("{}.{id}", if self == Self::Pin { "pin" } else { "editor" })
    }
    pub fn binding(self, id: &str, default: &str, map: &Map) -> String {
        map.get(&self.name(id))
            .cloned()
            .unwrap_or_else(|| default.to_ascii_lowercase())
    }
    pub fn title(self, id: &str, default: &str, map: &Map) -> String {
        if let Some(key) = map.get(&self.name(id)) {
            display(key)
        } else {
            default.to_owned()
        }
    }
    pub fn dispatch(self, k: &Keystroke, prefs: &Prefs) -> Option<&'static str> {
        let typed = code(k)?;
        self.actions()
            .into_iter()
            .find(|&(id, _, default)| self.binding(id, default, &prefs.shortcuts) == typed)
            .map(|(id, _, _)| id)
    }
    pub fn assign(self, id: &str, key: String, prefs: &mut Prefs, global: &[String]) -> Result<()> {
        let field = self.name(id);
        let mut map = prefs.shortcuts.clone();
        let default = self
            .actions()
            .iter()
            .find(|&&(n, _, _)| n == id)
            .unwrap()
            .2
            .to_ascii_lowercase();
        ensure!(
            key.is_empty()
                || !global
                    .iter()
                    .any(|s| local_binding(s).as_ref() == Some(&key)),
            "与全局快捷键冲突，请换一个组合"
        );
        if key == default {
            map.remove(&field);
        } else {
            map.insert(field, key);
        }
        check(&map)?;
        prefs.shortcuts = map;
        Ok(())
    }
}
// The global X11 parser accepts aliases, whitespace and arbitrary modifier
// order. Compare the same combinations that the editor and pins will see.
fn local_binding(input: &str) -> Option<String> {
    let text = input.trim().to_ascii_lowercase();
    let mut parts = text.split(['+', '-']).map(str::trim);
    let mut stroke = Keystroke {
        key: parts.next_back()?.to_owned(),
        ..Default::default()
    };
    for part in parts {
        match part {
            "control" | "ctrl" => stroke.modifiers.control = true,
            "alt" => stroke.modifiers.alt = true,
            "shift" => stroke.modifiers.shift = true,
            // Super combinations have no equivalent local shortcut.
            _ => return None,
        }
    }
    code(&stroke)
}

/// Called on edits only. Loading an older configuration should never reset
/// preferences or remove an existing global shortcut.
pub fn check_global<'a>(globals: impl Iterator<Item = &'a String>, map: &Map) -> Result<()> {
    let keys: HashSet<_> = globals.filter_map(|key| local_binding(key)).collect();
    for scope in [Scope::Pin, Scope::Editor] {
        for (id, label, default) in scope.actions() {
            let key = scope.binding(id, default, map);
            ensure!(
                !keys.contains(&key),
                "全局键 {} 与「{}」冲突",
                display(&key),
                label
            );
        }
    }
    Ok(())
}

fn valid(key: &str) -> bool {
    let final_key = key.split('-').next_back().unwrap_or("");
    let modifier = key.strip_suffix(final_key).unwrap_or_default();
    let allowed = (final_key.len() == 1
        && final_key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
        || final_key == "space"
        || final_key
            .strip_prefix('f')
            .is_some_and(|s| s.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)));
    allowed
        && matches!(
            modifier,
            "" | "ctrl-"
                | "alt-"
                | "shift-"
                | "ctrl-alt-"
                | "ctrl-shift-"
                | "alt-shift-"
                | "ctrl-alt-shift-"
        )
}
pub fn code(k: &Keystroke) -> Option<String> {
    if k.modifiers.platform {
        return None;
    }
    let mut s = String::new();
    if k.modifiers.control {
        s.push_str("ctrl-")
    }
    if k.modifiers.alt {
        s.push_str("alt-")
    }
    // On a US/Chinese XKB layout GPUI emits Shift+2 as "@" and
    // consumes Shift. Both recording and dispatch use the same mapping.
    let digit = match k.key.as_bytes() {
        [symbol] => b")!@#$%^&*(".iter().position(|c| c == symbol),
        _ => None,
    };
    if k.modifiers.shift || digit.is_some() {
        s.push_str("shift-")
    }
    if let Some(n) = digit {
        s.push((b'0' + n as u8) as char);
    } else {
        s.push_str(&k.key.to_ascii_lowercase());
    }
    valid(&s).then_some(s)
}
pub fn display(input: &str) -> String {
    if input.is_empty() {
        return "未绑定".into();
    }
    input
        .split('-')
        .map(|s| match s {
            "ctrl" => "Ctrl".to_owned(),
            "alt" => "Alt".into(),
            "shift" => "Shift".into(),
            "space" => "Space".into(),
            _ => s.to_ascii_uppercase(),
        })
        .collect::<Vec<_>>()
        .join("+")
}
/// New defaults must not reset a user's previously valid configuration.
/// Unbind only a newly introduced default that an older action already owns.
pub fn migrate(map: &mut Map) {
    // Preserve the old pin shortcut for users who assigned 2 to another
    // editor action. A saved custom pin binding (including disabled) wins.
    if !map.contains_key("editor.pin")
        && map
            .iter()
            .any(|(id, key)| id.starts_with("editor.") && key == "2")
    {
        map.insert("editor.pin".into(), "ctrl-t".into());
    }
    for (scope, added) in [
        (
            Scope::Editor,
            &[
                "pick-color",
                "cutout",
                "beauty",
                "position",
                "collage",
                "live",
                "return-paste",
                "print",
            ][..],
        ),
        (Scope::Pin, &["collage", "print"][..]),
    ] {
        for &(id, _, key) in &scope.actions() {
            if added.contains(&id)
                && !map.contains_key(&scope.name(id))
                && scope.actions().iter().any(|&(old, _, _)| {
                    old != id && map.get(&scope.name(old)).is_some_and(|v| v == key)
                })
            {
                map.insert(scope.name(id), String::new());
            }
        }
    }
}
pub fn check(map: &Map) -> Result<()> {
    let mut all = HashSet::new();
    for scope in [Scope::Editor, Scope::Pin] {
        let mut used = std::collections::HashMap::new();
        for (id, label, default) in scope.actions() {
            all.insert(scope.name(id));
            let key = scope.binding(id, default, map);
            if key.is_empty() {
                continue;
            }
            ensure!(valid(&key), "不支持 {} 的按键", label);
            if scope == Scope::Editor {
                ensure!(
                    !matches!(
                        key.as_str(),
                        "space" | "alt-i" | "ctrl-a" | "ctrl-shift-z" | "r"
                    ),
                    "{} 是选区或取色保留键",
                    display(&key)
                );
            }
            if let Some(other) = used.insert(key.clone(), label) {
                anyhow::bail!("{} 同时用于「{}」和「{}」", display(&key), other, label)
            }
        }
    }
    ensure!(map.keys().all(|id| all.contains(id)), "存在不认识的操作");
    Ok(())
}
pub type OutputSpec = (&'static str, &'static str, &'static str, &'static str);
pub const OUTPUTS: &[OutputSpec] = &[
    ("undo", "undo", "撤销", "Ctrl+Z"),
    ("redo", "redo", "重做", "Ctrl+Y"),
    ("scroll", "scroll", "长截图 · 右键横向", "L"),
    ("video", "video", "录屏选项 · 右键快录", "Shift+G"),
    ("pick-color", "eyedropper", "取色器", "F2"),
    ("ocr", "ocr", "文字识别", "Shift+C"),
    ("pin", "pin", "贴到屏幕", "2"),
    ("save-as", "save-as", "另存为 · 右键快存", "Ctrl+S"),
    ("close", "close", "取消", "Esc"),
    ("copy", "copy", "复制图片", "Ctrl+C"),
    ("save", "save", "快速保存", "Ctrl+Shift+S"),
    ("scan", "scan", "二维码与条码", "Ctrl+K"),
    ("quick-text", "text", "提字并复制", "Ctrl+Shift+X"),
    ("collage", "combine", "加入拼图", "Ctrl+J"),
    ("print", "print", "打印预览", "Ctrl+P"),
    ("beauty", "sparkle", "美化", "Shift+B"),
    ("redact", "privacy", "自动脱敏", "Shift+R"),
    ("size", "size", "尺寸", "D"),
    ("horizontal", "horizontal-scroll", "横向长截图", "Shift+L"),
    ("private", "privacy", "私密模式", "Q"),
    ("watermark", "droplet", "水印", "Shift+W"),
    ("cutout", "lasso", "自由选区", "Shift+X"),
    ("live", "live", "窗口贴图", "Alt+W"),
];
pub fn default_outputs() -> Vec<String> {
    OUTPUTS[..10].iter().map(|item| item.0.to_owned()).collect()
}

/// Only upgrade the exact layout written by 0.9.9 and 0.9.10.
pub fn migrate_outputs(items: &mut Vec<String>) {
    if items.iter().map(String::as_str).eq([
        "undo", "redo", "scroll", "video", "ocr", "pin", "save-as", "close", "copy",
    ]) {
        items.insert(4, "pick-color".into());
    }
}
pub fn outputs(prefs: &Prefs, editing: bool) -> Vec<OutputSpec> {
    let mut entries: Vec<_> = prefs
        .output_tools
        .iter()
        .filter(|id| !editing || !matches!(id.as_str(), "scroll" | "horizontal" | "video" | "live"))
        .filter_map(|id| OUTPUTS.iter().find(|item| item.0 == id).copied())
        .collect();
    if editing && entries.is_empty() {
        entries.push(("pin", "pin", "应用到贴图", "Enter"));
    }
    entries
}

pub fn default_order() -> Vec<String> {
    TOOLS.iter().map(|t| t.1.to_owned()).collect()
}
pub fn ordered(prefs: &Prefs) -> Vec<crate::editor::ToolSpec> {
    prefs
        .tool_order
        .iter()
        .filter_map(|id| TOOLS.iter().find(|t| t.1 == id).copied())
        .collect()
}
#[cfg(test)]
mod tests {
    use super::{Prefs, Scope, display};
    #[test]
    fn picker_upgrades_only_the_old_default_and_is_available_when_editing() {
        let mut items = super::default_outputs();
        assert_eq!(items.remove(4), "pick-color");
        let mut reordered = items.clone();
        reordered.swap(0, 1);
        let original = reordered.clone();
        super::migrate_outputs(&mut reordered);
        assert_eq!(reordered, original);
        super::migrate_outputs(&mut items);
        super::migrate_outputs(&mut items);
        assert_eq!(items, super::default_outputs());
        for editing in [false, true] {
            assert!(
                super::outputs(&Prefs::default(), editing)
                    .iter()
                    .any(|item| item.0 == "pick-color" && item.1 == "eyedropper")
            );
        }
    }
    #[test]
    fn two_pins_only_in_the_capture_editor_and_preserves_old_bindings() {
        let mut p = Prefs::default();
        let k = gpui::Keystroke::parse("2").unwrap();
        assert_eq!(Scope::Editor.dispatch(&k, &p), Some("pin"));
        assert_ne!(Scope::Pin.dispatch(&k, &p), Some("pin"));
        assert_eq!(
            Scope::Editor.dispatch(&gpui::Keystroke::parse("ctrl-t").unwrap(), &p),
            None
        );
        p.shortcuts.insert("editor.rect".into(), "2".into());
        super::migrate(&mut p.shortcuts);
        super::check(&p.shortcuts).unwrap();
        assert_eq!(Scope::Editor.dispatch(&k, &p), Some("rect"));
        assert_eq!(p.shortcuts["editor.pin"], "ctrl-t");
        for binding in ["", "ctrl-7"] {
            p.shortcuts.insert("editor.pin".into(), binding.into());
            super::migrate(&mut p.shortcuts);
            assert_eq!(p.shortcuts["editor.pin"], binding);
        }
    }
    #[test]
    fn local_and_global_combinations_share_a_conflict_check() {
        let mut p = Prefs::default();
        for key in ["Control + c", "Shift+Ctrl+S", "Ctrl-K", "F10"] {
            assert!(super::check_global([key.to_string()].iter(), &p.shortcuts).is_err());
        }
        assert!(super::check_global(["Super+C".to_string()].iter(), &p.shortcuts).is_ok());
        assert!(
            Scope::Pin
                .assign(
                    "lock",
                    "ctrl-alt-8".into(),
                    &mut p,
                    &["Alt + Control + 8".into()]
                )
                .is_err()
        );
        Scope::Editor
            .assign("pin", "shift-2".into(), &mut p, &[])
            .unwrap();
        let shifted = gpui::Keystroke {
            key: "@".into(),
            ..Default::default()
        };
        assert_eq!(Scope::Editor.dispatch(&shifted, &p), Some("pin"));
        assert_eq!(
            Scope::Editor.dispatch(&gpui::Keystroke::parse("2").unwrap(), &p),
            None
        );
        assert_eq!(
            super::code(&gpui::Keystroke::parse("ctrl-)").unwrap()).as_deref(),
            Some("ctrl-shift-0")
        );
    }

    #[test]
    fn context_bindings_handle_conflicts_reset_and_disable() {
        let mut p = Prefs::default();
        let editor = Scope::Editor;
        assert!(editor.assign("rect", "a".into(), &mut p, &[]).is_err());
        assert!(editor.assign("rect", "ctrl-a".into(), &mut p, &[]).is_err());
        assert!(
            editor
                .assign("rect", "ctrl-1".into(), &mut p, &["ctrl-1".into()])
                .is_err()
        );
        assert!(
            editor
                .assign("rect", "shift-b".into(), &mut p, &[])
                .is_err()
        );
        p.shortcuts.insert("editor.rect".into(), "shift-b".into());
        super::migrate(&mut p.shortcuts);
        assert_eq!(p.shortcuts["editor.beauty"], "");
        super::check(&p.shortcuts).unwrap();
        p.shortcuts.clear();
        p.shortcuts.insert("editor.rect".into(), "f2".into());
        super::migrate(&mut p.shortcuts);
        assert_eq!(p.shortcuts["editor.pick-color"], "");
        super::check(&p.shortcuts).unwrap();
        p.shortcuts.clear();
        p.shortcuts.insert("editor.beauty".into(), "ctrl-p".into());
        p.shortcuts.insert("pin.collage".into(), "ctrl-p".into());
        super::migrate(&mut p.shortcuts);
        assert_eq!(p.shortcuts["editor.print"], "");
        assert_eq!(p.shortcuts["pin.print"], "");
        super::check(&p.shortcuts).unwrap();
        p.shortcuts.clear();
        editor
            .assign("rect", "shift-v".into(), &mut p, &[])
            .unwrap();
        assert_eq!(display(&p.shortcuts["editor.rect"]), "Shift+V");
        Scope::Pin
            .assign("pin", "shift-v".into(), &mut p, &[])
            .unwrap();
        editor.assign("rect", "b".into(), &mut p, &[]).unwrap();
        assert!(!p.shortcuts.contains_key("editor.rect"));
        editor
            .assign("ellipse", String::new(), &mut p, &[])
            .unwrap();
        assert_eq!(p.shortcuts["editor.ellipse"], "");
    }
}
