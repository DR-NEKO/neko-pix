//! Control window. Closing it leaves the X11 hotkeys and clipboard owner alive.
use crate::{
    Command as Request, Core, DEFAULT_KEYS, PIX_KEYS, Settings, config_dir, find_window,
    input::TextInput, pictures_dir, ui,
};
use anyhow::{Context as _, Result, ensure};
use gpui::{prelude::*, *};
use std::{fs, io::Write, os::unix::fs::OpenOptionsExt, path::Path, sync::Arc};
use ui::{GREEN, HAIR, INK, MUTED, TEAL, WHITE, action, icon, row};

const PAPER: u32 = 0xf4f7f9;
const LABELS: [&str; 3] = ["区域截图", "贴出剪贴板内容", "恢复上张贴图"];
const GLYPHS: [&str; 3] = ["capture", "pin", "restore"];

pub struct Home {
    logo: Arc<RenderImage>,
    shot: crate::Capture,
    focus: FocusHandle,
    draft: Option<[Entity<TextInput>; 3]>,
    hint: Option<&'static str>,
    note: Option<&'static str>,
}

// open_window schedules creation. Multiple IPC messages can arrive in the
// interval before the new handle becomes visible in App::windows().
struct Opening;
impl Global for Opening {}

pub fn open(cx: &mut App) {
    if let Some(handle) = find_window::<Home>(cx) {
        let _ = handle.update(cx, |_, win, cx| {
            win.activate_window();
            cx.notify();
        });
        return;
    }
    if cx.has_global::<Opening>() {
        return;
    }
    cx.set_global(Opening);
    let display = cx.active_display().map(|d| d.id());
    let bounds = Bounds::centered(display, size(px(458.), px(526.)), cx);
    let mut options = ui::options(bounds, false);
    options.display_id = display;
    options.is_resizable = false;
    let opening = cx.open_window(options, |win, cx| {
        win.set_window_title("NekoPix");
        ui::place(win, cx, 458., 526.);
        let focus = cx.focus_handle();
        win.focus(&focus, cx);
        cx.new(|cx: &mut Context<Home>| {
            ui::float_while_active(win, cx);
            cx.on_release(|view, cx| {
                cx.global_mut::<Core>().panel_closed_at = Some(std::time::Instant::now());
                cx.drop_image(view.logo.clone(), None);
            })
            .detach();
            Home {
                logo: ui::texture(ui::logo()),
                shot: Default::default(),
                focus,
                draft: None,
                hint: None,
                note: None,
            }
        })
    });
    cx.spawn(async move |cx| {
        let result = opening.await;
        cx.update(|cx| {
            cx.remove_global::<Opening>();
            if let Err(error) = result {
                let message = format!("无法打开 NekoPix 控制面板，{error:#}");
                eprintln!("{message}");
                cx.global_mut::<Core>().info = message;
            }
        });
    })
    .detach();
}

fn persist(directory: &Path, keys: [String; 3]) -> Result<()> {
    let data = serde_json::to_vec_pretty(&Settings { keys })?;
    fs::create_dir_all(directory)?;
    let tmp = directory.join(format!(".keys-{}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let written = file
        .write_all(&data)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&tmp, directory.join("settings.json")));
    if written.is_err() {
        let _ = fs::remove_file(tmp);
    }
    Ok(written?)
}

pub fn apply_keys(keys: [String; 3], core: &mut Core) -> Result<()> {
    rebind(keys, core.flow_keys.clone(), core)
}
pub fn rebind(
    keys: [String; 3],
    flows: [String; crate::workflow::COUNT],
    core: &mut Core,
) -> Result<()> {
    let saved = keys.clone();
    core.bind(keys, flows, false, || {
        persist(&config_dir(), saved).context("无法保存快捷键配置")
    })
}

pub fn restore_keys(
    keys: [String; 3],
    flows: [String; crate::workflow::COUNT],
    core: &mut Core,
) -> Result<()> {
    let saved = keys.clone();
    core.bind(keys, flows, true, || {
        persist(&config_dir(), saved).context("无法恢复快捷键配置")
    })
}

pub fn readable(key: &str) -> String {
    key.split(['+', '-'])
        .map(|part| match part.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl".into(),
            "shift" => "Shift".into(),
            "enter" => "Enter".into(),
            "alt" => "Alt".into(),
            "super" | "meta" | "win" => "Super".into(),
            key => key.to_ascii_uppercase(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

// The global grab always requests a fresh default capture. Only the panel
// click and Enter carry its temporary privacy, timer and pointer overrides.
fn panel_options(shot: &crate::Capture, pointer: bool) -> bool {
    shot.private || shot.delay > 0 || shot.pointer.is_some_and(|v| v != pointer)
}

fn capture_tip(map: &crate::shortcuts::Map) -> String {
    let binding = |id, key| crate::shortcuts::Scope::Editor.binding(id, key, map);
    let pin = binding("pin", "2");
    let copy = binding("copy", "ctrl-c");
    match (pin.is_empty(), copy.is_empty()) {
        (false, false) => format!(
            "框选后 {} 贴图  ·  {} 复制",
            readable(&pin),
            readable(&copy)
        ),
        (false, true) => format!("框选后 {} 贴图", readable(&pin)),
        (true, false) => format!("框选后 {} 复制", readable(&copy)),
        (true, true) => "框选、标注、长截图或录屏".into(),
    }
}

fn keycaps(key: &str, primary: bool) -> Div {
    let mut group = row()
        .gap(px(4.))
        .max_w(px(217.))
        .overflow_hidden()
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM);
    if key.is_empty() {
        return group
            .text_color(if primary { rgb(GREEN) } else { ui::tone(MUTED) })
            .child("未绑定");
    }
    for part in readable(key).split('+') {
        group = group.child(
            row()
                .justify_center()
                .min_w(px(24.))
                .h(px(24.))
                .px(px(6.))
                .rounded(px(5.))
                .border_1()
                .whitespace_nowrap()
                .border_color(crate::ui::tone(if primary { 0x5eb2a5 } else { HAIR }))
                .bg(crate::ui::tone(if primary { 0x218b7f } else { PAPER }))
                .text_color(if primary { rgb(WHITE) } else { ui::tone(MUTED) })
                .child(part.to_owned()),
        );
    }
    group
}

impl Home {
    // Reuse the existing status row so the help never covers another button.
    fn hint(
        text: &'static str,
        cx: &Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        cx.listener(move |s, over: &bool, _, cx| {
            if *over || s.hint == Some(text) {
                s.hint = over.then_some(text);
                cx.notify();
            }
        })
    }

    fn message(&mut self, note: Option<&'static str>, error: String, cx: &mut Context<Self>) {
        self.hint = None;
        self.note = note;
        cx.global_mut::<Core>().info = error;
        cx.notify();
    }

    fn send(&mut self, request: Request, cx: &mut Context<Self>) {
        let released = matches!(request, Request::Release);
        if cx.global::<Core>().commands.try_send(request).is_err() {
            self.message(None, "后台暂时无法接受操作，请重试".into(), cx);
        } else {
            self.message(released.then_some("已发送解除穿透请求"), String::new(), cx);
        }
    }

    fn folder(&mut self, cx: &mut Context<Self>) {
        let path = cx
            .global::<crate::prefs::Prefs>()
            .output
            .target((0, 0), crate::export::Stamp::now())
            .map(|v| v.0)
            .unwrap_or_else(|_| pictures_dir());
        let task = cx.background_executor().spawn(async move {
            fs::create_dir_all(&path)?;
            let status = std::process::Command::new("xdg-open")
                .arg(path)
                .status()
                .context("无法运行 xdg-open")?;
            ensure!(status.success(), "文件管理器未能打开截图目录");
            Ok::<(), anyhow::Error>(())
        });
        cx.spawn(async move |this, cx| {
            if let Err(err) = task.await {
                let _ = this.update(cx, |this, cx| {
                    this.message(None, format!("打开截图文件夹失败，{err:#}"), cx)
                });
            }
        })
        .detach();
    }

    fn edit(&mut self, keys: [String; 3], win: &mut Window, cx: &mut Context<Self>) {
        let fields = keys.map(|key| cx.new(|cx| TextInput::new(readable(&key), cx)));
        fields[0].update(cx, |input, cx| input.focus(win, cx));
        self.draft = Some(fields);
        self.message(None, String::new(), cx);
    }

    fn finish(&mut self, save: bool, win: &mut Window, cx: &mut Context<Self>) {
        if save && let Some(fields) = &self.draft {
            let keys = fields.each_ref().map(|field| {
                field
                    .read(cx)
                    .text()
                    .trim()
                    .to_ascii_lowercase()
                    .replace('+', "-")
            });
            let old = &cx.global::<Core>().keys;
            let changed = keys.iter().filter(|key| !old.contains(key));
            let result = crate::shortcuts::check_global(
                changed,
                &cx.global::<crate::prefs::Prefs>().shortcuts,
            )
            .and_then(|()| apply_keys(keys, cx.global_mut::<Core>()));
            if let Err(error) = result {
                self.message(None, error.to_string(), cx);
                return;
            }
        }
        self.draft = None;
        win.focus(&self.focus, cx);
        self.message(save.then_some("已保存快捷键"), String::new(), cx);
    }

    fn key(&mut self, event: &KeyDownEvent, win: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if let Some(fields) = &self.draft {
            if fields.iter().any(|f| f.read(cx).is_composing()) {
                return;
            }
            match key {
                "tab" => {
                    let index = fields
                        .iter()
                        .position(|f| f.read(cx).focus_handle(cx).is_focused(win))
                        .unwrap_or(0);
                    let step = if event.keystroke.modifiers.shift {
                        2
                    } else {
                        1
                    };
                    fields[(index + step) % 3].update(cx, |f, cx| f.focus(win, cx));
                }
                "enter" | "escape" => self.finish(key == "enter", win, cx),
                _ => return,
            }
        } else {
            match key {
                "escape" => win.remove_window(),
                "enter" => self.send(Request::Custom(self.shot), cx),
                "f2" if event.keystroke.modifiers == Modifiers::default() => {
                    self.send(Request::Custom(crate::Capture::color_picker()), cx)
                }
                "b" if event.keystroke.modifiers.control => {
                    self.send(Request::Launcher(crate::launcher::Action::Toggle), cx)
                }
                "j" if event.keystroke.modifiers.control => self.send(Request::Collage(vec![]), cx),
                "f" if event.keystroke.modifiers.control => self.send(Request::Formula(None), cx),
                "w" if event.keystroke.modifiers.control => self.send(Request::Actions, cx),
                "," if event.keystroke.modifiers.control => self.send(Request::Settings, cx),
                "v" if event.keystroke.modifiers.control => self.send(Request::Pin(None), cx),
                "h" if event.keystroke.modifiers.control => self.send(Request::Library(false), cx),
                "p" if event.keystroke.modifiers.control => self.send(Request::Library(true), cx),
                _ => return,
            }
        }
        cx.stop_propagation();
    }

    fn header(&self, cx: &Context<Self>) -> Div {
        let editing = self.draft.is_some();
        let brand = row()
            .flex_1()
            .h_full()
            .gap(px(9.))
            .on_mouse_down(MouseButton::Left, |_, win, _| win.start_window_move())
            .child(img(self.logo.clone()).size(px(33.)))
            .child(
                div()
                    .text_size(px(19.))
                    .font_weight(FontWeight::BOLD)
                    .child("NekoPix"),
            )
            .child(
                row()
                    .gap(px(5.))
                    .bg(crate::ui::tone(GREEN))
                    .px(px(8.))
                    .h(px(21.))
                    .rounded(px(12.))
                    .text_color(crate::ui::tone(TEAL))
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(div().size(px(6.)).rounded_full().bg(rgb(TEAL)))
                    .child("X11"),
            );
        row()
            .h(px(65.))
            .flex_none()
            .px(px(18.))
            .gap(px(6.))
            .child(brand)
            .when(!editing, |d| {
                d.child(
                    action("pick-color", "eyedropper", "取色", false)
                        .on_hover(Self::hint(
                            "屏幕取色  ·  F2  ·  滚轮或 Tab 切换格式，单击复制",
                            cx,
                        ))
                        .bg(ui::tone(PAPER))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.send(Request::Custom(crate::Capture::color_picker()), cx)
                        })),
                )
                .child(
                    action("settings", "settings", "", false)
                        .on_hover(Self::hint("偏好设置  ·  Ctrl+,", cx))
                        .bg(ui::tone(PAPER))
                        .on_click(cx.listener(|s, _, _, cx| s.send(Request::Settings, cx))),
                )
            })
            .child(
                action(
                    "keys",
                    if editing { "back" } else { "keyboard" },
                    if editing { "返回" } else { "快捷键" },
                    false,
                )
                .bg(crate::ui::tone(PAPER))
                .on_click(cx.listener(move |this, _, win, cx| {
                    if editing {
                        this.finish(false, win, cx)
                    } else {
                        this.edit(cx.global::<Core>().keys.clone(), win, cx)
                    }
                })),
            )
            .child(
                action("hide", "close", "", false)
                    .on_hover(Self::hint("关闭面板，保留后台运行", cx))
                    .bg(crate::ui::tone(PAPER))
                    .on_click(|_, win, _| win.remove_window()),
            )
    }

    fn quick(&self, cx: &Context<Self>) -> Div {
        let pointer = self
            .shot
            .pointer
            .unwrap_or(cx.global::<crate::prefs::Prefs>().pointer);
        let delay = self.shot.delay;
        let label = if delay == 0 {
            "延时".to_owned()
        } else {
            format!("{delay} 秒")
        };
        let mut bar = row()
            .justify_between()
            .gap(px(3.))
            .w_full()
            .child(
                ui::dynamic("delay", "timer", label, delay > 0)
                    .on_hover(Self::hint("单击切换 3、5、10 秒延时，右键取消延时", cx))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|s, _, _, cx| {
                            s.shot.delay = 0;
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.shot.delay = match s.shot.delay {
                            0 => 3,
                            3 => 5,
                            5 => 10,
                            _ => 0,
                        };
                        cx.notify()
                    })),
            )
            .child(
                ui::chip("cursor", "cursor", "光标", pointer)
                    .on_hover(Self::hint("切换本次截图是否包含鼠标指针", cx))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.shot.pointer = Some(!pointer);
                        cx.notify()
                    })),
            )
            .child(
                ui::chip("private", "privacy", "私密", self.shot.private)
                    .on_hover(Self::hint("私密截图不保留历史，不自动保存或提字", cx))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.shot.private = !s.shot.private;
                        cx.notify()
                    })),
            );
        for (id, glyph, title, hint) in [
            ("screen", "desktop", "当前屏", "截取鼠标所在的显示器"),
            ("recent", "restore", "上次", "重新截取上一次选中的区域"),
            ("preset", "size", "预设", "按偏好设置中保存的范围截图"),
        ] {
            bar = bar.child(
                ui::chip(id, glyph, title, false)
                    .on_hover(Self::hint(hint, cx))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.send(
                            Request::Custom(crate::Capture {
                                repeat: id == "recent",
                                preset: id == "preset",
                                screen: id == "screen",
                                ..s.shot
                            }),
                            cx,
                        );
                    })),
            )
        }
        bar
    }

    fn actions(&self, cx: &Context<Self>) -> Div {
        let core = cx.global::<Core>();
        let keys = &core.keys;
        let linked = |i: usize| core.bindings.is_some() && core.key_errors[i].is_none();
        let prefs = cx.global::<crate::prefs::Prefs>();
        let temporary = panel_options(&self.shot, prefs.pointer);
        let capture_key = if linked(0) && !keys[0].is_empty() && !temporary {
            keys[0].as_str()
        } else {
            "Enter"
        };
        let start = row()
            .id("capture")
            .w_full()
            .h(px(82.))
            .flex_none()
            .px(px(18.))
            .gap(px(14.))
            .rounded(px(13.))
            .bg(linear_gradient(
                108.,
                linear_color_stop(rgb(0x075c62), 0.),
                linear_color_stop(rgb(0x06947e), 1.),
            ))
            .shadow_sm()
            .cursor_pointer()
            .hover(|s| s.bg(crate::ui::tone(0x006b60)))
            .child(
                row()
                    .size(px(43.))
                    .justify_center()
                    .rounded(px(11.))
                    .bg(rgba(0xffffff24))
                    .border_1()
                    .border_color(rgba(0xffffff32))
                    .child(icon("capture", WHITE, 27.)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(px(17.))
                            .text_color(rgb(WHITE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(LABELS[0]),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(crate::ui::tone(0xd8f6f0))
                            .truncate()
                            .child(if self.shot.private {
                                "私密截图  ·  跳过历史和自动保存".to_owned()
                            } else {
                                capture_tip(&prefs.shortcuts)
                            }),
                    ),
            )
            .child(keycaps(capture_key, true))
            .on_hover(Self::hint(
                if temporary {
                    "点击或按 Enter 应用临时选项，全局快捷键仍用默认设置。"
                } else {
                    "点击或按 Enter 截图，框选后还可标注、长截图或录屏"
                },
                cx,
            ))
            .on_click(cx.listener(|this, _, _, cx| this.send(Request::Custom(this.shot), cx)));
        let mut list = div()
            .flex()
            .flex_col()
            .bg(crate::ui::tone(WHITE))
            .rounded(px(12.))
            .border_1()
            .border_color(crate::ui::tone(HAIR))
            .p(px(4.))
            .shadow_sm();
        for (i, glyph, label, request) in [
            (1, GLYPHS[1], LABELS[1], Request::Pin(None)),
            (2, GLYPHS[2], LABELS[2], Request::Restore),
            (3, "through", "解除全部穿透", Request::Release),
        ] {
            if i > 1 {
                list = list.child(div().h(px(1.)).mx(px(12.)).bg(crate::ui::tone(0xebf0f2)));
            }
            list = list.child(
                row()
                    .id(glyph)
                    .on_hover(Self::hint(
                        match i {
                            1 => "把剪贴板里的图片或文字贴到桌面  ·  Ctrl+V",
                            2 => "重新打开最后关闭的贴图",
                            _ => "恢复所有穿透贴图的鼠标操作",
                        },
                        cx,
                    ))
                    .h(px(49.))
                    .px(px(13.))
                    .gap(px(12.))
                    .cursor_pointer()
                    .rounded(px(8.))
                    .hover(|s| s.bg(crate::ui::tone(0xeef8f6)))
                    .child(
                        row()
                            .justify_center()
                            .size(px(32.))
                            .rounded(px(9.))
                            .bg(ui::tone(if i == 1 { GREEN } else { PAPER }))
                            .child(icon(glyph, if i == 1 { TEAL } else { MUTED }, 18.)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(label),
                    )
                    .when(i < 3 && linked(i), |d| d.child(keycaps(&keys[i], false)))
                    .when(i == 3, |d| {
                        d.child(
                            div()
                                .text_color(crate::ui::tone(MUTED))
                                .text_size(px(12.))
                                .child("恢复鼠标操作"),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.send(request.clone(), cx))),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .px(px(18.))
            .child(start)
            .child(self.quick(cx))
            .child(list)
            .child({
                let mut tray = row().gap(px(7.));
                for (key, glyph, label, hint, request) in [
                    (
                        "record",
                        "video",
                        "录屏",
                        "打开录屏设置，选择范围、帧率与声音",
                        Request::Record(crate::media::Request::studio()),
                    ),
                    (
                        "collage",
                        "combine",
                        "拼图",
                        "拼接图片  ·  Ctrl+J",
                        Request::Collage(vec![]),
                    ),
                    (
                        "formula",
                        "formula",
                        "公式",
                        "制作公式贴图  ·  Ctrl+F",
                        Request::Formula(None),
                    ),
                    (
                        "pins",
                        "layers",
                        "贴图",
                        "管理桌面贴图  ·  Ctrl+P",
                        Request::Library(true),
                    ),
                    (
                        "history",
                        "history",
                        "历史",
                        "浏览截图与选区历史  ·  Ctrl+H",
                        Request::Library(false),
                    ),
                ] {
                    tray = tray.child(
                        action(key, glyph, label, false)
                            .on_hover(Self::hint(hint, cx))
                            .flex_1()
                            .min_w_0()
                            .px(px(5.))
                            .h(px(42.))
                            .border_1()
                            .border_color(ui::tone(HAIR))
                            .on_click(cx.listener(move |s, _, _, cx| s.send(request.clone(), cx))),
                    )
                }
                tray
            })
    }

    fn settings(&self, fields: &[Entity<TextInput>; 3], cx: &Context<Self>) -> Div {
        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(11.))
            .mx(px(18.))
            .p(px(16.))
            .rounded(px(12.))
            .bg(crate::ui::tone(WHITE))
            .border_1()
            .border_color(crate::ui::tone(HAIR))
            .shadow_sm()
            .child(
                row()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("全局快捷键"),
                    )
                    .child(
                        action("default", "", "默认预设", false)
                            .bg(crate::ui::tone(PAPER))
                            .on_click(cx.listener(|this, _, win, cx| {
                                this.edit(DEFAULT_KEYS.map(String::from), win, cx)
                            })),
                    )
                    .child(
                        action("pixpin", "", "PixPin 预设", false)
                            .bg(crate::ui::tone(PAPER))
                            .on_click(cx.listener(|this, _, win, cx| {
                                this.edit(PIX_KEYS.map(String::from), win, cx)
                            })),
                    ),
            );
        for (i, input) in fields.iter().enumerate() {
            card = card.child(
                row()
                    .gap(px(10.))
                    .child(icon(GLYPHS[i], TEAL, 18.))
                    .child(div().w(px(104.)).child(LABELS[i]))
                    .child(div().flex_1().min_w_0().child(input.clone())),
            );
        }
        card.child(
            div()
                .text_color(crate::ui::tone(MUTED))
                .text_size(px(12.))
                .child("输入组合键名称，如 Ctrl+1。留空可取消该项绑定。"),
        )
    }

    fn footer(&self, cx: &Context<Self>) -> Div {
        let bar = row()
            .flex_none()
            .bg(crate::ui::tone(WHITE))
            .border_t_1()
            .border_color(crate::ui::tone(HAIR))
            .h(px(56.))
            .px(px(14.))
            .gap(px(6.));
        if self.draft.is_some() {
            bar.justify_end()
                .child(
                    action("cancel", "", "取消", false)
                        .on_click(cx.listener(|this, _, win, cx| this.finish(false, win, cx))),
                )
                .child(
                    action("ok", "check", "保存并应用", false)
                        .px(px(16.))
                        .on_click(cx.listener(|this, _, win, cx| this.finish(true, win, cx))),
                )
        } else {
            bar.child(
                action("folder", "folder", "截图文件夹", false)
                    .on_click(cx.listener(|this, _, _, cx| this.folder(cx))),
            )
            .child(
                action(
                    "palette",
                    "grip",
                    "悬浮条",
                    cx.global::<crate::prefs::Prefs>().launcher.enabled,
                )
                .on_hover(Self::hint("显示或隐藏悬浮条  ·  Ctrl+B", cx))
                .on_click(cx.listener(|s, _, _, cx| {
                    s.send(Request::Launcher(crate::launcher::Action::Toggle), cx)
                })),
            )
            .child(div().flex_1())
            .child(
                action("background", "minimize", "隐藏到后台", false)
                    .on_hover(Self::hint("关闭面板，保留后台运行  ·  Esc", cx))
                    .on_click(|_, win, _| win.remove_window()),
            )
            .child(ui::sep())
            .child(
                action("quit", "quit", "退出", false)
                    .text_color(crate::ui::tone(MUTED))
                    .on_click(cx.listener(|this, _, _, cx| this.send(Request::Quit, cx))),
            )
        }
    }
}

impl Render for Home {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let core = cx.global::<Core>();
        let (message, color) = if !core.info.is_empty() {
            (core.info.as_str(), 0xb54129)
        } else if let Some(error) = core.key_errors.iter().flatten().next() {
            (error.as_str(), 0xb54129)
        } else if self.draft.is_some() {
            ("Tab 切换输入框，Enter 保存，Esc 取消。", MUTED)
        } else if let Some(hint) = self.hint {
            (hint, TEAL)
        } else if let Some(note) = self.note {
            (note, TEAL)
        } else if panel_options(&self.shot, cx.global::<crate::prefs::Prefs>().pointer) {
            (
                "点击区域截图或按 Enter 应用临时选项，全局快捷键仍用默认设置。",
                TEAL,
            )
        } else if core.bindings.is_none() || core.keys[0].is_empty() {
            ("未绑定全局截图键，可点击区域截图或按 Enter。", MUTED)
        } else {
            ("快捷键已就绪，关闭面板后仍可截图。", MUTED)
        };
        let content = match &self.draft {
            Some(fields) => self.settings(fields, cx),
            None => self.actions(cx),
        };
        div()
            .on_drop(crate::cards::files::dropped)
            .on_mouse_exit(cx.listener(|s, _: &MouseExitEvent, _, cx| {
                if s.hint.take().is_some() {
                    cx.notify();
                }
            }))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .flex_col()
            .bg(crate::ui::tone(PAPER))
            .border_1()
            .border_color(crate::ui::tone(HAIR))
            .font_family(ui::font(cx))
            .text_size(px(13.))
            .text_color(crate::ui::tone(INK))
            .child(self.header(cx))
            .child(content)
            .child(
                row()
                    .flex_1()
                    .px(px(22.))
                    .text_size(px(12.))
                    .text_color(crate::ui::tone(color))
                    .child(
                        div()
                            .line_height(px(18.))
                            .line_clamp(2)
                            .child(message.to_owned()),
                    ),
            )
            .child(self.footer(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{capture_tip, panel_options};
    #[test]
    fn temporary_capture_options_require_the_panel() {
        let mut shot = crate::Capture::default();
        assert!(!panel_options(&shot, true));
        shot.pointer = Some(false);
        assert!(panel_options(&shot, true));
        assert!(!panel_options(&shot, false));
        shot.delay = 3;
        assert!(panel_options(&shot, false));
        shot.delay = 0;
        shot.private = true;
        assert!(panel_options(&shot, false));
    }

    #[test]
    fn capture_tip_respects_editor_keys() {
        let mut map = crate::shortcuts::Map::new();
        assert_eq!(capture_tip(&map), "框选后 2 贴图  ·  Ctrl+C 复制");
        map.insert("editor.pin".into(), "ctrl-t".into());
        map.insert("editor.copy".into(), String::new());
        assert_eq!(capture_tip(&map), "框选后 Ctrl+T 贴图");
        map.insert("editor.pin".into(), String::new());
        assert!(!capture_tip(&map).contains("贴图"));
    }
}
