use super::*;
type Item = (&'static str, &'static str, &'static str, &'static str);
const LIST: &[Item] = &[
    ("pen", "pen", "标注与裁剪", "Space"),
    ("ocr", "ocr", "识别文字", "Shift C"),
    ("select-text", "text", "图上选字", "Y"),
    ("quick-text", "copy", "提字并复制", "Ctrl ⇧ X"),
    ("scan", "scan", "二维码与条码", "Ctrl K"),
    ("copy", "copy", "复制图片", "Ctrl C"),
    ("original", "text", "复制原文", "Ctrl ⇧ C"),
    ("save-as", "save-as", "另存为", "Ctrl S"),
    ("save", "save", "快速保存", "Ctrl ⇧ S"),
    ("collage", "combine", "加入拼图", "Ctrl J"),
    ("print", "print", "打印预览", "Ctrl P"),
    ("rotate", "rotate", "左转 90°", "Shift R"),
    ("rotate-right", "rotate-right", "右转 90°", "R"),
    ("flip", "flip", "左右翻转", "F"),
    ("flip-v", "flip-v", "上下翻转", "Shift F"),
    ("contrast", "contrast", "灰度", "B"),
    ("negative", "droplet", "反色", "I"),
    ("minus", "minus", "降低亮度", "["),
    ("plus", "plus", "提高亮度", "]"),
    ("reset", "reset", "复位效果", "0"),
    ("normal", "size", "原始大小", "1"),
    ("pin", "pin", "置顶", "T"),
    ("lock", "lock", "锁定位置", "L"),
    ("through", "through", "点击穿透", "Alt P"),
    ("minimize", "minimize", "缩略模式", "M"),
    ("hide", "hide", "隐藏", "H"),
    ("duplicate", "duplicate", "复制贴图", "Ctrl D"),
    ("private", "privacy", "私密贴图", "Q"),
    ("persist", "restore", "允许重启恢复", ""),
    ("destroy", "trash", "彻底销毁", ""),
    ("close", "close", "关闭贴图", "Esc"),
];
pub fn hint(key: &str, cx: &App) -> String {
    match key {
        "still" => return "固定为图片贴图  P".into(),
        "save-frame" => return "保存当前帧".into(),
        "previous" => return "上一帧  ←".into(),
        "next" => return "下一帧  →".into(),
        "playback" => return "播放 / 暂停  K".into(),
        "rate" => return "切换播放速度".into(),
        _ => {}
    }
    let (label, default) = LIST
        .iter()
        .find(|item| item.0 == key)
        .map(|item| (item.2, item.3))
        .unwrap_or(("更多操作", "右键"));
    let hint = crate::shortcuts::Scope::Pin.title(key, default, &cx.global::<Prefs>().shortcuts);
    if hint.is_empty() {
        label.to_string()
    } else {
        format!("{label}  {hint}")
    }
}
struct Menu {
    owner: WindowHandle<Pin>,
    focus: FocusHandle,
    selected: Vec<&'static str>,
    original: bool,
    live: bool,
    confirm: bool,
    cursor: Option<usize>,
    scroll: ScrollHandle,
}
pub(super) fn close(cx: &mut App) -> bool {
    if let Some(old) = crate::find_window::<Menu>(cx) {
        return old.update(cx, |_, w, _| w.remove_window()).is_ok();
    }
    false
}
pub(super) fn open(s: &Pin, win: &Window, cx: &mut App) {
    let Some(owner) = win.window_handle().downcast::<Pin>() else {
        return;
    };
    close(cx);
    let desk = &cx.global::<Core>().desktop;
    let mut pointer = desk.pointer();
    // With F10 the pointer can be on a different monitor.
    if let Some(bounds) = s.content_bounds(desk)
        && !bounds.contains(pointer)
    {
        pointer = (bounds.x + bounds.w / 2, bounds.y + bounds.h / 2);
    }
    let area = desk.work_area_at(pointer);
    let (sw, sh) = (area.w, area.h);
    let sf = win.scale_factor();
    let (width, height) = (414f32.min(sw as f32 / sf), 594f32.min(sh as f32 / sf - 4.));
    let x = (pointer.0 + 8)
        .min(area.x + sw - (width * sf).ceil() as i32 - 6)
        .max(area.x);
    let y = (pointer.1 + 6)
        .min(area.y + sh - (height * sf).ceil() as i32 - 6)
        .max(area.y);
    let mut selected = vec![];
    for (id, on) in [
        ("pin", s.above),
        ("lock", s.locked),
        ("minimize", s.thumbnail.is_some()),
        ("persist", s.persist),
        ("private", s.doc.meta.private),
        ("contrast", s.effects.is_gray()),
        ("negative", s.effects.is_inverted()),
    ] {
        if on {
            selected.push(id)
        }
    }
    let original = s.doc.meta.original.is_some();
    let live = s.live.is_some();
    let opened = cx.open_window(
        options(at(x as f32 / sf, y as f32 / sf, width, height), true),
        move |win, cx| {
            win.set_window_title("贴图操作 · NekoPix");
            let id = native_id(win);
            win.on_next_frame(move |_, cx| {
                let d = &cx.global::<Core>().desktop;
                d.position(id, x, y, (width * sf) as u32, (height * sf) as u32);
                d.focus(id)
            });
            cx.new(|cx: &mut Context<Menu>| {
                cx.observe_window_activation(win, move |_, w, cx| {
                    if w.is_window_active() {
                        return;
                    }
                    // X11 also reports FocusOut during temporary grabs and
                    // WM activation. Only dismiss if focus actually left the
                    // popup after the focus events have settled. Never refocus
                    // on blur: a real outside click must keep its new target.
                    cx.spawn_in(w, async move |weak, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(75))
                            .await;
                        let _ = weak.update_in(cx, |_, w, cx| {
                            if !w.is_window_active()
                                && cx.global::<Core>().desktop.focused() != Some(id)
                            {
                                w.remove_window();
                            }
                        });
                    })
                    .detach();
                })
                .detach();
                let focus = cx.focus_handle();
                focus.focus(win, cx);
                Menu {
                    owner,
                    focus,
                    selected,
                    original,
                    live,
                    confirm: false,
                    cursor: None,
                    scroll: ScrollHandle::new(),
                }
            })
        },
    );
    cx.spawn(async move |cx| {
        if let Err(e) = opened.await {
            cx.update(|cx| crate::report(format!("贴图菜单打开失败  {e}"), cx))
        }
    })
    .detach()
}
impl Menu {
    fn item(&self, (id, glyph, label, hint): Item) -> Item {
        if self.live {
            match id {
                "original" => ("still", "image", "固定为图片", "P"),
                "pen" => ("pen", "pen", "固定并编辑", "Space"),
                "select-text" => ("select-text", "text", "固定后选字", "Y"),
                "quick-text" => ("quick-text", "copy", "固定后提字", "Ctrl ⇧ X"),
                _ => (id, glyph, label, hint),
            }
        } else {
            (id, glyph, label, hint)
        }
    }
    fn enabled(&self, id: &str, prefs: &Prefs) -> bool {
        (!self.live || !matches!(id, "private" | "persist" | "original"))
            && (id != "original" || self.original)
            && (id != "persist" || (!self.selected.contains(&"private") && prefs.restore_pins))
            && (!matches!(id, "minimize" | "normal") || !self.selected.contains(&"lock"))
    }

    fn key(&mut self, e: &KeyDownEvent, win: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.key == "escape" {
            if self.confirm {
                self.confirm = false;
                cx.notify();
            } else if !e.is_held {
                self.dismiss(win, cx);
            }
            return;
        }
        if self.confirm {
            return;
        }
        let prefs = cx.global::<Prefs>();
        let step: isize = match k.key.as_str() {
            "up" => -2,
            "down" => 2,
            "left" => -1,
            "right" => 1,
            "tab" if k.modifiers.shift => -1,
            "tab" => 1,
            _ => 0,
        };
        if step != 0 && !k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform {
            let mut index = self
                .cursor
                .map_or(if step < 0 { LIST.len() - 1 } else { 0 }, |n| {
                    n.wrapping_add_signed(step)
                });
            // Preserve the column vertically. Skip actions disabled for this pin.
            while index < LIST.len() {
                if self.enabled(self.item(LIST[index]).0, prefs) {
                    self.cursor = Some(index);
                    let row = index / 2;
                    let separators = [3, 8, 12].into_iter().filter(|i| *i <= row).count();
                    self.scroll.scroll_to_item(row + separators);
                    cx.notify();
                    break;
                }
                index = index.wrapping_add_signed(step);
            }
            return;
        }
        if e.is_held {
            return;
        }
        let op = match k.key.as_str() {
            "enter" => self.cursor.map(|n| self.item(LIST[n]).0),
            "menu" => Some("more"),
            "[" => Some("minus"),
            "]" => Some("plus"),
            "p" if self.live
                && k.modifiers == Modifiers::default()
                && !prefs
                    .shortcuts
                    .iter()
                    .any(|(id, key)| id.starts_with("pin.") && key == "p") =>
            {
                Some("still")
            }
            _ => crate::shortcuts::Scope::Pin.dispatch(k, prefs),
        };
        if let Some(id) = op {
            if id == "more" {
                self.dismiss(win, cx);
            } else if self.enabled(id, prefs) {
                self.send(id, win, cx);
            }
        }
    }

    fn dismiss(&self, win: &mut Window, cx: &mut Context<Self>) {
        // Closing an override-redirect menu can leave X focus at the root.
        // Return keyboard shortcuts to the pin on an explicit dismissal.
        let desk = &cx.global::<Core>().desktop;
        if desk.focused() == Some(native_id(win))
            && let Ok(pin) = self.owner.read(cx)
            && !pin.hidden
        {
            desk.focus(pin.id);
        }
        win.remove_window();
    }
    fn send(&mut self, key: &'static str, win: &mut Window, cx: &mut Context<Self>) {
        if key == "destroy" && !self.confirm {
            self.confirm = true;
            cx.notify();
            return;
        }
        let owner = self.owner;
        win.remove_window();
        cx.defer(move |cx| {
            let _ = owner.update(cx, |p, w, cx| {
                if !matches!(key, "close" | "hide" | "destroy") {
                    cx.global::<Core>().desktop.focus(p.id);
                }
                p.run(key, w, cx)
            });
        });
    }
}
impl Render for Menu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = card()
            .size_full()
            .rounded_none()
            .p(px(9.))
            .gap(px(3.))
            .shadow_none()
            .font_family(crate::ui::font(cx))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(
                heading("layers", "贴图操作")
                    .pl(px(8.))
                    .child(spacer())
                    .child(
                        action("dismiss", "close", "", false)
                            .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
                    ),
            );
        if self.confirm {
            let message =
                "销毁这张贴图并从历史删除关联截图和选区？不会删除你另存的文件或清空系统剪贴板。";
            return root.child(div().p(px(16.)).child(message)).child(
                row()
                    .justify_end()
                    .gap(px(6.))
                    .child(action("cancel", "", "取消", false).on_click(cx.listener(
                        |s, _, _, cx| {
                            s.confirm = false;
                            cx.notify()
                        },
                    )))
                    .child(
                        action("destroy", "trash", "确认销毁", false)
                            .text_color(crate::ui::tone(0xbc4141))
                            .on_click(cx.listener(|s, _, w, cx| s.send("destroy", w, cx))),
                    ),
            );
        }
        let mut body = div()
            .id("options")
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .on_mouse_move(cx.listener(|s, _: &MouseMoveEvent, _, cx| {
                if s.cursor.take().is_some() {
                    cx.notify();
                }
            }))
            .gap(px(2.));
        for (i, pair) in LIST.chunks(2).enumerate() {
            if [3, 8, 12].contains(&i) {
                body = body.child(
                    div()
                        .flex_none()
                        .h(px(1.))
                        .my(px(3.))
                        .mx(px(6.))
                        .bg(crate::ui::tone(HAIR)),
                )
            }
            let mut line = row().gap(px(5.)).flex_none();
            for &(id, glyph, label, hint) in pair {
                let (id, glyph, label, hint) = self.item((id, glyph, label, hint));
                let enabled = self.enabled(id, cx.global::<Prefs>());
                let focused = self.cursor.is_some_and(|n| self.item(LIST[n]).0 == id);
                let on = self.selected.contains(&id) && enabled;
                let color = if id == "destroy" {
                    0xb84040
                } else if on {
                    TEAL
                } else {
                    INK
                };
                line = line.child(
                    row()
                        .id(id)
                        .flex_1()
                        .h(px(30.))
                        .rounded(px(6.))
                        .px(px(8.))
                        .gap(px(6.))
                        .text_color(crate::ui::tone(color))
                        .when(on, |d| d.bg(crate::ui::tone(GREEN)))
                        .when(focused, |d| {
                            d.bg(crate::ui::tone(HOVER))
                                .border_1()
                                .border_color(crate::ui::tone(TEAL))
                        })
                        .child(icon(glyph, color, 16.))
                        .child(label)
                        .child(spacer())
                        .child(
                            muted(if self.live && id == "normal" {
                                String::new()
                            } else {
                                crate::shortcuts::Scope::Pin.title(
                                    id,
                                    hint,
                                    &cx.global::<Prefs>().shortcuts,
                                )
                            })
                            .text_size(px(11.))
                            .truncate(),
                        )
                        .when(!enabled, |d| d.opacity(0.4))
                        .when(enabled, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.bg(crate::ui::tone(HOVER)))
                                .on_click(cx.listener(move |s, _, w, cx| s.send(id, w, cx)))
                        }),
                );
            }
            body = body.child(line)
        }
        root = root.child(body);
        root
    }
}
