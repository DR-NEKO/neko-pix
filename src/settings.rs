//! Staged preferences. The global hotkeys, autostart entry and the user's
//! saved settings are changed only by an explicit Apply.
mod anchors;
mod pin_menu;
mod rename;
mod shadow;
mod view;
use crate::{
    Core, DEFAULT_KEYS, PIX_KEYS,
    history::History,
    home,
    prefs::{self, Prefs, Theme},
    shortcuts::{self, Scope},
    ui::*,
};
use anchors::{FILL, OUTLINE, SHADOW};
use anyhow::{Context as _, Result, ensure};
use gpui::{prelude::*, *};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    Keys,
    Tools,
    Output,
    Privacy,
    Look,
    Backup,
    Routes,
    Quick,
    Actions,
    PinMenu,
}
#[derive(Clone, Copy)]
enum Prompt {
    Reset,
    Discard,
    Clear,
    Cleanup(bool),
}
#[derive(Serialize, Deserialize)]
struct File {
    version: u8,
    keys: [String; 3],
    options: Prefs,
}
impl File {
    fn read(path: &Path) -> Result<Self> {
        let meta = fs::metadata(path)?;
        ensure!(
            meta.is_file() && meta.len() <= 65536,
            "请选择不超过 64 KB 的设置文件"
        );
        let mut file: Self =
            serde_json::from_slice(&fs::read(path)?).context("设置文件格式不正确")?;
        shortcuts::migrate(&mut file.options.shortcuts);
        ensure!(file.version == 1, "不支持的配置版本");
        file.options = file.options.checked()?;
        Ok(file)
    }
    fn write(&self, path: &Path) -> Result<PathBuf> {
        let dir = path.parent().context("缺少目录")?;
        ensure!(
            path.extension().is_some_and(|s| s == "json"),
            "请指定 .json 文件"
        );
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .context("缺少文件名")?;
        crate::export::commit(dir, name, "json", &serde_json::to_vec_pretty(self)?)
    }
}
const STAMP: &str = "X-NekoPix-Autostart=true";
fn startup_file() -> PathBuf {
    directories::BaseDirs::new()
        .expect("用户目录")
        .config_dir()
        .join("autostart/neko-pix.desktop")
}
fn enabled() -> bool {
    fs::read_to_string(startup_file()).is_ok_and(|s| s.lines().any(|line| line == STAMP))
}
fn desktop_entry(path: &Path) -> Result<String> {
    let path = path.to_str().context("无法识别程序路径")?;
    ensure!(
        !path.chars().any(char::is_control),
        "程序路径不能有控制字符"
    );
    let executable = path
        .replace('%', "%%")
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\x60', "\\\x60")
        .replace('$', "\\$")
        .replace('\\', "\\\\");
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=NekoPix\nIcon=neko-pix\nExec=\"{executable}\" background\nTerminal=false\nX-GNOME-Autostart-enabled=true\n{STAMP}\n"
    ))
}
fn autostart(new: bool) -> Result<()> {
    let path = startup_file();
    let old = enabled();
    if new == old {
        return Ok(());
    }
    if new {
        ensure!(!path.try_exists()?, "已存在手工建立的自启动项，未覆盖");
        let bytes = desktop_entry(&std::env::current_exe()?)?;
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        fs::create_dir_all(path.parent().unwrap())?;
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(bytes.as_bytes())?;
        file.sync_all()?;
    } else if old {
        fs::remove_file(path)?
    }
    Ok(())
}
pub struct Preferences {
    focus: FocusHandle,
    page: Page,
    order: pin_menu::Order,
    rename: Option<rename::Rename>,
    draft: Prefs,
    slot: usize,
    color_slot: usize,
    profile: usize,
    route: crate::routes::Route,
    fields: Fields,
    scope: Scope,
    recording: Option<&'static str>,
    startup: bool,
    nautilus: bool,
    prompt: Option<Prompt>,
    message: String,
    error: bool,
}
fn entries(p: &Prefs, keys: &[String; 3], cx: &mut App) -> Fields {
    Fields::new(
        [
            home::readable(&keys[0]),
            home::readable(&keys[1]),
            home::readable(&keys[2]),
            p.output.dir.clone(),
            p.output.template.clone(),
            p.output.quality.to_string(),
            p.history_limit.to_string(),
            p.retention_days.to_string(),
            p.color_template.clone(),
            crate::pictures_dir()
                .join("NekoPix-设置.json")
                .display()
                .to_string(),
        ]
        .into_iter()
        .chain(crate::routes::Route::ALL.into_iter().flat_map(|route| {
            let rule = p.routes.get(&route).cloned().unwrap_or_default();
            [rule.dir, rule.template]
        }))
        .chain(
            p.profiles
                .iter()
                .flat_map(|profile| [profile.name.clone(), home::readable(&profile.key)]),
        )
        .chain([
            anchors::hex(p.anchors.fill),
            anchors::hex(p.anchors.outline_color),
            anchors::hex(p.pin_shadow_color),
        ]),
        cx,
    )
}
pub fn open(cx: &mut App) {
    open_to(None, cx)
}
pub fn actions(cx: &mut App) {
    open_to(Some(Page::Actions), cx)
}
pub fn quick(cx: &mut App) {
    open_to(Some(Page::Quick), cx)
}
pub(crate) fn sync_order(cx: &mut App) {
    if let Some(handle) = crate::find_window::<Preferences>(cx) {
        let _ = handle.update(cx, |s, _, cx| {
            s.order.sync(&mut s.draft, cx.global::<Prefs>());
            cx.notify();
        });
    }
}
pub(crate) fn open_pin_menu(cx: &mut App) {
    open_to(Some(Page::PinMenu), cx)
}
fn open_to(page: Option<Page>, cx: &mut App) {
    if let Some(handle) = crate::find_window::<Preferences>(cx) {
        let _ = handle.update(cx, |s, w, cx| {
            if let Some(page) = page {
                s.switch(page, w, cx);
            }
            w.activate_window()
        });
        return;
    }
    let display = cx.active_display().map(|d| d.id());
    let mut opts = options(
        Bounds::centered(display, size(px(736.), px(558.)), cx),
        false,
    );
    opts.window_min_size = Some(size(px(640.), px(425.)));
    opts.display_id = display;
    let opening = cx.open_window(opts, move |win, cx| {
        win.set_window_title("偏好设置 · NekoPix");
        place(win, cx, 736., 558.);
        let focus = cx.focus_handle();
        focus.focus(win, cx);
        let draft = cx.global::<Prefs>().clone();
        let keys = cx.global::<Core>().keys.clone();
        let fields = entries(&draft, &keys, cx);
        cx.new(|cx: &mut Context<Preferences>| {
            float_while_active(win, cx);
            cx.observe_window_activation(win, |s, w, cx| {
                if !w.is_window_active() && s.order.dragging() {
                    s.order.cancel();
                    cx.notify();
                }
            })
            .detach();
            anchors::observe(&fields, cx);
            Preferences {
                focus,
                page: page.unwrap_or(Page::General),
                order: Default::default(),
                rename: None,
                slot: 0,
                color_slot: 0,
                profile: 0,
                draft,
                route: Default::default(),
                fields,
                scope: Scope::Editor,
                recording: None,
                startup: enabled(),
                nautilus: crate::desktop::enabled(),
                prompt: None,
                message: String::new(),
                error: false,
            }
        })
    });
    cx.spawn(async move |cx| {
        if let Err(e) = opening.await {
            cx.update(|cx| crate::report(format!("偏好设置打开失败  {e}"), cx))
        }
    })
    .detach()
}

impl Preferences {
    fn reset_inputs(&mut self, cx: &mut Context<Self>) {
        self.rename = None;
        self.order.cancel();
        self.recording = None;
        self.prompt = None;
        self.message.clear();
        self.error = false;
        cx.notify()
    }
    fn switch(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        self.reset_inputs(cx);
        self.focus.focus(w, cx);
        self.page = page;
        self.order.reset_scroll();
    }
    fn notify(&mut self, result: Result<String>, cx: &mut Context<Self>) {
        self.error = result.is_err();
        self.message = result.unwrap_or_else(|e| format!("{e:#}"));
        cx.notify();
    }
    fn global_keys(&self, cx: &App) -> [String; 3] {
        [0, 1, 2].map(|i| {
            self.fields
                .text(i, cx)
                .to_ascii_lowercase()
                .replace('+', "-")
        })
    }
    fn pack(&self, cx: &App) -> Result<File> {
        let mut p = self.draft.clone();
        for (i, route) in crate::routes::Route::ALL.into_iter().enumerate() {
            let mut rule = p.routes.remove(&route).unwrap_or_default();
            rule.dir = self.fields.text(10 + i * 2, cx);
            rule.template = self.fields.text(11 + i * 2, cx);
            if rule != Default::default() {
                p.routes.insert(route, rule);
            }
        }
        p.output.dir = self.fields.text(3, cx);
        p.output.template = self.fields.text(4, cx);
        p.output.quality = self
            .fields
            .text(5, cx)
            .parse()
            .context("保存质量应为 1 至 100")?;
        p.history_limit = self
            .fields
            .text(6, cx)
            .parse()
            .context("历史数量应为 1 至 200")?;
        p.retention_days = self
            .fields
            .text(7, cx)
            .parse()
            .context("保留天数应为 0 至 365")?;
        p.color_template = self.fields.text(8, cx);
        p.anchors.fill = anchors::parse(&self.fields.text(FILL, cx))
            .context("锚点填色需要六位十六进制颜色，如 #FFFFFF")?;
        p.anchors.outline_color = anchors::parse(&self.fields.text(OUTLINE, cx))
            .context("锚点描边需要六位十六进制颜色，如 #008F7B")?;
        p.pin_shadow_color = anchors::parse(&self.fields.text(SHADOW, cx))
            .context("贴图阴影需要六位十六进制颜色，如 #2F99FF")?;
        let keys = self.global_keys(cx);
        for (i, entry) in p.profiles.iter_mut().enumerate() {
            let slot = crate::workflow::FIELD + i * 2;
            entry.name = self.fields.text(slot, cx).trim().to_owned();
            entry.key = self
                .fields
                .text(slot + 1, cx)
                .trim()
                .replace(' ', "")
                .replace('+', "-")
                .to_ascii_lowercase();
            ensure!(
                entry.key.is_empty() || !keys.contains(&entry.key),
                "「{}」与全局快捷键冲突",
                entry.name
            );
        }
        let more = crate::workflow::keys(&p.profiles);
        let current = cx.global::<Core>();
        if keys != current.keys
            || more != current.flow_keys
            || p.shortcuts != cx.global::<Prefs>().shortcuts
        {
            shortcuts::check_global(keys.iter().chain(&more), &p.shortcuts)?;
        }
        Ok(File {
            keys,
            options: p.checked()?,
            version: 1,
        })
    }
    fn replace(&mut self, file: File, cx: &mut Context<Self>) {
        let path = self.fields.text(9, cx);
        self.draft = file.options;
        self.order.replaced();
        self.fields = entries(&self.draft, &file.keys, cx);
        anchors::observe(&self.fields, cx);
        self.fields.set(9, path, cx);
        self.reset_inputs(cx);
    }
    fn transfer(&mut self, import: bool, cx: &mut Context<Self>) -> Result<String> {
        let path = crate::export::directory(&self.fields.text(9, cx))?;
        if import {
            let file = File::read(&path)?;
            self.replace(file, cx);
            Ok("设置已载入，请检查快捷键、保存位置和历史选项后应用。".into())
        } else {
            let out = self.pack(cx)?.write(&path)?;
            self.fields.set(9, out.display().to_string(), cx);
            Ok(format!("已导出  {}", out.display()))
        }
    }
    fn apply(&mut self, confirmed: bool, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let file = self.pack(cx)?;
        let old = cx.global::<Prefs>();
        let clear = !cx.global::<History>().entries.is_empty()
            && ((old.remember && !file.options.remember)
                || (old.persist_history && !file.options.persist_history)
                || old.history_limit > file.options.history_limit
                || (file.options.retention_days > 0
                    && (old.retention_days == 0
                        || old.retention_days > file.options.retention_days)));
        let cleanup = file.options.routes.iter().any(|(kind, rule)| {
            rule.keep != crate::routes::Keep::All
                && old.routes.get(kind).map(|r| r.keep) != Some(rule.keep)
        });
        if !confirmed && (clear || cleanup) {
            self.prompt = Some(if cleanup {
                Prompt::Cleanup(clear)
            } else {
                Prompt::Clear
            });
            self.focus.focus(w, cx);
            cx.notify();
            return Ok(());
        }
        let old_keys = cx.global::<Core>().keys.clone();
        let old_flows = cx.global::<Core>().flow_keys.clone();
        let flows = crate::workflow::keys(&file.options.profiles);
        let update_keys = old_keys != file.keys || old_flows != flows;
        if update_keys {
            home::rebind(file.keys, flows, cx.global_mut::<Core>())?
        }
        let auto = enabled();
        let before = crate::desktop::enabled();
        let result = autostart(self.startup).and_then(|_| {
            if before != self.nautilus {
                crate::desktop::set(self.nautilus)?;
            }
            prefs::update(cx, |p| *p = file.options)
        });
        if let Err(e) = result {
            if update_keys {
                home::restore_keys(old_keys, old_flows, cx.global_mut::<Core>())?
            }
            autostart(auto)?;
            if crate::desktop::enabled() != before {
                crate::desktop::set(before)?;
            }
            return Err(e);
        }
        cx.global_mut::<Core>().info.clear();
        w.remove_window();
        Ok(())
    }
    fn commit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            return;
        }
        let confirmed = matches!(self.prompt, Some(Prompt::Clear | Prompt::Cleanup(_)));
        match self.prompt.take() {
            Some(Prompt::Reset) => {
                self.replace(
                    File {
                        version: 1,
                        keys: DEFAULT_KEYS.map(String::from),
                        options: Prefs::default(),
                    },
                    cx,
                );
                self.startup = false;
                self.nautilus = false;
                self.notify(Ok("默认值已载入，应用后生效".into()), cx)
            }
            Some(Prompt::Discard) => w.remove_window(),
            _ => {
                if let Err(e) = self.apply(confirmed, w, cx) {
                    self.notify(Err(e), cx)
                }
            }
        }
    }
    fn dismiss(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.prompt.is_some() || self.recording.is_some() {
            self.reset_inputs(cx);
            return;
        }
        if self
            .pack(cx)
            .is_ok_and(|f| f.options == *cx.global::<Prefs>() && f.keys == cx.global::<Core>().keys)
            && self.startup == enabled()
            && self.nautilus == crate::desktop::enabled()
        {
            w.remove_window()
        } else {
            self.prompt = Some(Prompt::Discard);
            self.focus.focus(w, cx);
            cx.notify()
        }
    }
    fn record(&mut self, id: &str, code: String, cx: &mut Context<Self>) {
        let keys = self.global_keys(cx);
        if id == "workflow" {
            self.fields.set(
                crate::workflow::FIELD + self.profile * 2 + 1,
                home::readable(&code),
                cx,
            );
            self.recording = None;
            self.notify(Ok("快捷键已录入，应用后生效".to_owned()), cx);
            return;
        }
        let result = self.scope.assign(id, code, &mut self.draft, &keys);
        self.recording = None;
        self.notify(
            result.map(|_| "快捷键已修改，点击应用后生效".to_owned()),
            cx,
        );
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.rename.is_some() {
            self.rename_key(e, w, cx);
            return;
        }
        if self.order.dragging() {
            if e.keystroke.key == "escape" {
                self.order.cancel();
                cx.notify();
            }
            return;
        }
        if e.is_held && matches!(e.keystroke.key.as_str(), "escape" | "enter") {
            return;
        }
        if self.fields.composing(cx) {
            return;
        }
        let k = &e.keystroke;
        if let Some(id) = self.recording {
            match k.key.as_str() {
                "escape" => self.reset_inputs(cx),
                "delete" | "backspace" => self.record(id, "".into(), cx),
                _ => {
                    if let Some(code) = shortcuts::code(k) {
                        self.record(id, code, cx)
                    } else {
                        self.notify(
                            Err(anyhow::anyhow!(
                                "请用字母、数字或 F1–F24，可以加 Ctrl、Alt 或 Shift"
                            )),
                            cx,
                        )
                    }
                }
            }
            cx.stop_propagation();
            return;
        }
        match k.key.as_str() {
            "escape" => self.dismiss(w, cx),
            "enter" => self.commit(w, cx),
            "s" if k.modifiers.control => self.commit(w, cx),
            "tab" if self.prompt.is_none() => {
                let visible = match self.page {
                    Page::Keys => 0..3,
                    Page::Actions => {
                        let start = crate::workflow::FIELD + self.profile * 2;
                        start..start + 2
                    }
                    Page::Output => 3..6,
                    Page::Routes => {
                        let i = 10 + 2 * self.route as usize;
                        i..i + 2
                    }
                    Page::Privacy => 6..8,
                    Page::Look => {
                        let slots = [FILL, OUTLINE, 8, SHADOW];
                        let n = slots.len();
                        let next = slots
                            .iter()
                            .position(|&i| self.fields.0[i].read(cx).focus_handle(cx).is_focused(w))
                            .map(|i| (i + if k.modifiers.shift { n - 1 } else { 1 }) % n)
                            .unwrap_or(0);
                        self.fields.focus(slots[next], w, cx);
                        cx.stop_propagation();
                        return;
                    }
                    Page::Backup => 9..10,
                    _ => 0..0,
                };
                if !visible.is_empty() {
                    let n = visible.len();
                    let next = visible
                        .clone()
                        .position(|i| self.fields.0[i].read(cx).focus_handle(cx).is_focused(w))
                        .map(|i| (i + if k.modifiers.shift { n - 1 } else { 1 }) % n)
                        .unwrap_or(0);
                    self.fields.focus(visible.start + next, w, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation()
    }
}
#[cfg(test)]
mod tests {
    use super::{DEFAULT_KEYS, File, Path, Prefs, desktop_entry};
    #[test]
    fn startup_quotes_and_config_export_preserves_existing_files() {
        let entry = desktop_entry(Path::new("/tmp/some path/100%/tool")).unwrap();
        assert!(entry.contains("Exec=\"/tmp/some path/100%%/tool\" background"));
        assert!(desktop_entry(Path::new("/tmp/a\nb")).is_err());
        let dir = tempfile::tempdir().unwrap();
        let config = File {
            version: 1,
            keys: DEFAULT_KEYS.map(String::from),
            options: Prefs::default(),
        };
        let path = dir.path().join("backup.json");
        std::fs::write(&path, b"before").unwrap();
        let actual = config.write(&path).unwrap();
        assert_ne!(path, actual);
        assert_eq!(File::read(&actual).unwrap().options, config.options);
        assert_eq!(std::fs::read(&path).unwrap(), b"before");
    }
}
