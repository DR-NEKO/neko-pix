use super::*;
pub(crate) type Item = (&'static str, &'static str, &'static str, &'static str);
pub(crate) const LIST: &[Item] = &[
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
pub(crate) fn default_items() -> Vec<String> {
    ["copy", "pen", "save-as", "pin", "lock", "close"]
        .into_iter()
        .map(String::from)
        .collect()
}

pub(crate) fn valid_items(ids: &[String]) -> bool {
    (1..=LIST.len()).contains(&ids.len())
        && ids
            .iter()
            .enumerate()
            .all(|(i, id)| LIST.iter().any(|item| item.0 == id) && !ids[..i].contains(id))
}

// Anchor all states to the original click, including when the menu must
// grow upwards or to the left at a monitor edge. Sizes here are native.
fn bounds(area: Rect, anchor: Pos, sf: f32, compact: Option<usize>, confirm: bool) -> Rect {
    let (width, height) = if confirm {
        (380., 196.)
    } else if let Some(n) = compact {
        (232., 52. + 32. * n.min(10) as f32)
    } else {
        (414., 594.)
    };
    let w = ((width * sf).ceil() as i32).min(area.w).max(1);
    let h = ((height * sf).ceil() as i32).min((area.h - 4).max(1));
    Rect::new(
        (anchor.0 + 8).min(area.x + area.w - w - 6).max(area.x),
        (anchor.1 + 6).min(area.y + area.h - h - 6).max(area.y),
        w,
        h,
    )
}

fn position(id: u32, r: Rect, cx: &App) {
    let d = &cx.global::<Core>().desktop;
    d.position(id, r.x, r.y, r.w as u32, r.h as u32);
    let _ = d.outline(id, Some(&crate::launcher::shape(r.w, r.h)), 0);
}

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
    let label = cx.global::<Prefs>().label("pin", key, label);
    let hint = crate::shortcuts::Scope::Pin.title(key, default, &cx.global::<Prefs>().shortcuts);
    if hint.is_empty() {
        label.to_string()
    } else {
        format!("{label}  {hint}")
    }
}

// Do not use on_click for compact entries. A drag can return to its
// original row before release, and must never execute the action there.
struct RowPress {
    from: usize,
    start: Point<Pixels>,
    at: Point<Pixels>,
    dragging: bool,
    timer: Option<Task<()>>,
}
impl RowPress {
    fn moved(&self, at: Point<Pixels>) -> bool {
        self.dragging
            || (at.x - self.start.x).abs() >= px(5.)
            || (at.y - self.start.y).abs() >= px(5.)
    }
}

fn move_row<T>(items: &mut Vec<T>, from: usize, to: usize) {
    let item = items.remove(from);
    items.insert(to, item);
}

struct Menu {
    owner: WindowHandle<Pin>,
    focus: FocusHandle,
    anchor: Pos,
    short: Vec<Item>,
    expanded: bool,
    selected: Vec<&'static str>,
    original: bool,
    live: bool,
    confirm: bool,
    cursor: Option<usize>,
    scroll: ScrollHandle,
    press: Option<RowPress>,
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
    let sf = win.scale_factor();
    let prefs = cx.global::<Prefs>();
    let short: Vec<Item> = if prefs.pin_menu_compact {
        prefs
            .pin_menu_items
            .iter()
            .filter_map(|id| LIST.iter().find(|item| item.0 == id).copied())
            .collect()
    } else {
        vec![]
    };
    let r = bounds(
        area,
        pointer,
        sf,
        (!short.is_empty()).then_some(short.len()),
        false,
    );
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
        options(
            at(
                r.x as f32 / sf,
                r.y as f32 / sf,
                r.w as f32 / sf,
                r.h as f32 / sf,
            ),
            true,
        ),
        move |win, cx| {
            win.set_window_title("贴图操作 · NekoPix");
            let id = native_id(win);
            win.on_next_frame(move |_, cx| {
                position(id, r, cx);
                cx.global::<Core>().desktop.focus(id)
            });
            cx.new(|cx: &mut Context<Menu>| {
                cx.observe_window_activation(win, move |s, w, cx| {
                    if w.is_window_active() {
                        return;
                    }
                    if s.press.take().is_some() {
                        cx.notify();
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
                    anchor: pointer,
                    short,
                    expanded: false,
                    selected,
                    original,
                    live,
                    confirm: false,
                    cursor: None,
                    scroll: ScrollHandle::new(),
                    press: None,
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
    fn motion(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = &mut self.press else { return };
        if !press.moved(e.position) {
            return;
        }
        press.at = e.position;
        if !press.dragging {
            press.dragging = true;
            if self.scroll.max_offset().y > px(0.) {
                // The timer is owned by this gesture. Holding the pointer
                // near either edge scrolls even without new motion events.
                press.timer = Some(cx.spawn(async move |weak, cx| {
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(36))
                            .await;
                        if weak
                            .update(cx, |s, cx| {
                                if let Some(press) = &s.press
                                    && scroll_edge(&s.scroll, press.at)
                                {
                                    cx.notify();
                                }
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                }));
            }
        }
        cx.notify();
    }

    fn release(&mut self, e: &MouseUpEvent, win: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = self.press.take() else {
            return;
        };
        cx.notify();
        let Some(to) = row_at(&self.scroll, e.position, self.short.len()) else {
            return;
        };
        let from = press.from;
        if !press.moved(e.position) {
            let id = self.item(self.short[from]).0;
            if from == to && self.enabled(id, cx.global::<Prefs>()) {
                self.send(id, win, cx);
            }
            return;
        }
        if from == to {
            return;
        }
        let current = &cx.global::<Prefs>().pin_menu_items;
        if !current
            .iter()
            .map(String::as_str)
            .eq(self.short.iter().map(|item| item.0))
        {
            self.dismiss(win, cx);
            return;
        }
        match crate::prefs::update(cx, |p| move_row(&mut p.pin_menu_items, from, to)) {
            Ok(()) => {
                move_row(&mut self.short, from, to);
                self.scroll.scroll_to_item(to);
                crate::settings::sync_order(cx);
            }
            Err(e) => crate::report(format!("保存贴图菜单顺序失败  {e}"), cx),
        }
    }

    fn compact(&self) -> bool {
        !self.short.is_empty() && !self.expanded
    }
    fn items(&self) -> &[Item] {
        if self.compact() { &self.short } else { LIST }
    }
    fn resize(&mut self, win: &Window, cx: &mut Context<Self>) {
        let area = cx.global::<Core>().desktop.work_area_at(self.anchor);
        let rows = self.compact().then_some(self.short.len());
        position(
            native_id(win),
            bounds(area, self.anchor, win.scale_factor(), rows, self.confirm),
            cx,
        );
        self.cursor = None;
        self.scroll = ScrollHandle::new();
        cx.notify();
    }
    fn toggle(&mut self, win: &Window, cx: &mut Context<Self>) {
        self.expanded = !self.expanded;
        self.resize(win, cx);
    }
    fn settings(&self, win: &mut Window, cx: &mut Context<Self>) {
        win.remove_window();
        cx.defer(crate::settings::open_pin_menu);
    }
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
        if self.press.is_some() {
            if k.key == "escape" {
                self.press = None;
                cx.notify();
            }
            return;
        }
        if k.key == "escape" {
            if self.confirm {
                self.confirm = false;
                self.resize(win, cx);
            } else if !e.is_held {
                self.dismiss(win, cx);
            }
            return;
        }
        if self.confirm {
            return;
        }
        let compact = self.compact();
        let plain = !k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform;
        if plain
            && ((compact && k.key == "right")
                || (self.expanded && k.key == "left" && self.cursor.is_none())
                || (compact && k.key == "enter" && self.cursor == Some(self.short.len())))
        {
            if !e.is_held {
                self.toggle(win, cx);
            }
            return;
        }
        let prefs = cx.global::<Prefs>();
        let columns = if compact { 1 } else { 2 };
        let step: isize = match k.key.as_str() {
            "up" => -columns,
            "down" => columns,
            "left" => -1,
            "right" => 1,
            "tab" if k.modifiers.shift => -1,
            "tab" => 1,
            _ => 0,
        };
        if step != 0 && plain {
            let count = self.items().len() + usize::from(compact);
            let mut index = self
                .cursor
                .map_or(if step < 0 { count - 1 } else { 0 }, |n| {
                    n.wrapping_add_signed(step)
                });
            // Preserve the column vertically. Skip actions disabled for this pin.
            while index < count {
                // The last keyboard stop in compact mode is the fixed footer.
                let entry = self.items().get(index).copied();
                if entry.is_none_or(|it| self.enabled(self.item(it).0, prefs)) {
                    self.cursor = Some(index);
                    if !compact {
                        let row = index / 2;
                        let separators = [3, 8, 12].into_iter().filter(|i| *i <= row).count();
                        self.scroll.scroll_to_item(row + separators);
                    } else if entry.is_some() {
                        self.scroll.scroll_to_item(index);
                    }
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
            "enter" => self
                .cursor
                .and_then(|n| self.items().get(n))
                .map(|it| self.item(*it).0),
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
            self.resize(win, cx);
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
        let compact = self.compact();
        let settings = dynamic("edit-menu", "settings", "", false)
            .on_click(cx.listener(|s, _, w, cx| s.settings(w, cx)));
        let mut root = card()
            .size_full()
            .p(px(if compact && !self.confirm { 6. } else { 9. }))
            .gap(px(3.))
            .shadow_none()
            .font_family(crate::ui::font(cx))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key));
        if !compact || self.confirm {
            root = root.child(
                heading("layers", "贴图操作")
                    .flex_none()
                    .pl(px(8.))
                    .child(spacer())
                    .when(self.expanded && !self.confirm, |d| {
                        d.child(
                            dynamic("collapse", "list", "收起", false)
                                .on_click(cx.listener(|s, _, w, cx| s.toggle(w, cx))),
                        )
                    })
                    .when(!self.confirm, |d| {
                        d.child(
                            dynamic("edit-full-menu", "settings", "", false)
                                .on_click(cx.listener(|s, _, w, cx| s.settings(w, cx))),
                        )
                    })
                    .child(
                        action("dismiss", "close", "", false)
                            .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
                    ),
            );
        }
        if self.confirm {
            let message =
                "销毁这张贴图并从历史删除关联截图和选区？不会删除你另存的文件或清空系统剪贴板。";
            return root.child(div().p(px(16.)).child(message)).child(
                row()
                    .justify_end()
                    .gap(px(6.))
                    .child(action("cancel", "", "取消", false).on_click(cx.listener(
                        |s, _, w, cx| {
                            s.confirm = false;
                            s.resize(w, cx)
                        },
                    )))
                    .child(
                        action("destroy", "trash", "确认销毁", false)
                            .text_color(crate::ui::tone(0xbc4141))
                            .on_click(cx.listener(|s, _, w, cx| s.send("destroy", w, cx))),
                    ),
            );
        }
        let preview = self
            .press
            .as_ref()
            .filter(|p| p.dragging)
            .and_then(|p| row_at(&self.scroll, p.at, self.short.len()).map(|to| (p.from, to)));
        let mut reordered;
        let items = if let Some((from, to)) = preview {
            reordered = self.short.clone();
            move_row(&mut reordered, from, to);
            &reordered[..]
        } else {
            self.items()
        };
        if compact {
            root = root
                .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|s, _, _, cx| {
                        if s.press.take().is_some() {
                            cx.notify();
                        }
                    }),
                )
                .child(crate::ui::grabbed_motion(cx.listener(Self::motion)));
        }
        let mut body = div()
            .id("options")
            .flex_1()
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
        let columns = if compact { 1 } else { 2 };
        for (i, pair) in items.chunks(columns).enumerate() {
            if !compact && [3, 8, 12].contains(&i) {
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
            for (col, item) in pair.iter().enumerate() {
                let (id, glyph, label, hint) = self.item(*item);
                let prefs = cx.global::<Prefs>();
                let label = if id == "destroy" || item.2 != label {
                    label.to_owned()
                } else {
                    prefs.label("pin", id, label).to_owned()
                };
                let enabled = self.enabled(id, prefs);
                let focused = self.cursor == Some(i * columns + col);
                let lifted = preview.is_some_and(|(_, to)| to == i);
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
                        .min_w_0()
                        .h(px(30.))
                        .rounded(px(6.))
                        .px(px(8.))
                        .gap(px(6.))
                        .text_color(crate::ui::tone(color))
                        .when(on, |d| d.bg(crate::ui::tone(GREEN)))
                        .when(focused || lifted, |d| {
                            d.bg(crate::ui::tone(HOVER))
                                .border_1()
                                .border_color(crate::ui::tone(TEAL))
                        })
                        .child(icon(glyph, color, 16.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .when(!compact && label.chars().count() > 6, |d| {
                                    d.text_size(px(11.))
                                })
                                .child(label),
                        )
                        .child(
                            muted(if lifted {
                                "松开排序".to_owned()
                            } else if self.live && id == "normal" {
                                String::new()
                            } else {
                                crate::shortcuts::Scope::Pin.title(
                                    id,
                                    hint,
                                    &cx.global::<Prefs>().shortcuts,
                                )
                            })
                            .text_size(px(11.))
                            .flex_none()
                            .max_w(px(if compact { 76. } else { 62. }))
                            .truncate(),
                        )
                        .when(!enabled, |d| d.opacity(0.4))
                        .when(enabled && preview.is_none(), |d| {
                            d.cursor_pointer().hover(|s| s.bg(crate::ui::tone(HOVER)))
                        })
                        .when(preview.is_some(), |d| d.cursor(CursorStyle::ClosedHand))
                        .when(compact, |d| {
                            d.on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, e: &MouseDownEvent, _, _| {
                                    s.cursor = None;
                                    s.press = Some(RowPress {
                                        from: i,
                                        start: e.position,
                                        at: e.position,
                                        dragging: false,
                                        timer: None,
                                    });
                                }),
                            )
                        })
                        .when(!compact && enabled, |d| {
                            d.on_click(cx.listener(move |s, _, w, cx| s.send(id, w, cx)))
                        }),
                );
            }
            body = body.child(line)
        }
        root = root.child(body);
        if compact {
            let focused = self.cursor == Some(self.short.len());
            root = root
                .child(div().flex_none().h(px(1.)).mx(px(6.)).bg(tone(HAIR)))
                .child(
                    row()
                        .flex_none()
                        .h(px(32.))
                        .gap(px(4.))
                        .child(
                            row()
                                .id("expand")
                                .flex_1()
                                .h(px(30.))
                                .rounded(px(6.))
                                .cursor_pointer()
                                .px(px(8.))
                                .gap(px(6.))
                                .text_color(tone(TEAL))
                                .when(focused, |d| d.bg(tone(GREEN)))
                                .hover(|d| d.bg(tone(HOVER)))
                                .child(icon("more", TEAL, 16.))
                                .child("展开全部")
                                .child(spacer())
                                .child(icon("arrow-right", TEAL, 15.))
                                .on_click(cx.listener(|s, _, w, cx| s.toggle(w, cx))),
                        )
                        .child(sep())
                        .child(settings),
                );
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::{LIST, Rect, RowPress, bounds, default_items, move_row, valid_items};
    use gpui::{point, px};

    #[test]
    fn a_drag_returning_to_its_start_is_not_a_click() {
        let start = point(px(25.), px(16.));
        let mut press = RowPress {
            from: 0,
            start,
            at: start,
            dragging: false,
            timer: None,
        };
        assert!(!press.moved(point(px(29.), px(15.))));
        assert!(press.moved(point(px(25.), px(21.))));
        press.dragging = true;
        assert!(press.moved(start));
    }

    #[test]
    fn dragging_a_row_shifts_the_items_between() {
        let mut items = default_items();
        move_row(&mut items, 0, 3);
        assert_eq!(&items[..4], ["pen", "save-as", "pin", "copy"]);
        move_row(&mut items, 3, 0);
        assert_eq!(items, default_items());
    }

    #[test]
    fn short_menu_keeps_order_and_accepts_any_action() {
        assert!(valid_items(&default_items()));
        let all = LIST
            .iter()
            .rev()
            .map(|it| it.0.to_string())
            .collect::<Vec<_>>();
        assert!(valid_items(&all));
        assert!(valid_items(&["destroy".into()]));
    }

    #[test]
    fn all_menu_states_stay_on_the_clicked_monitor() {
        for area in [Rect::new(0, 0, 640, 480), Rect::new(640, 36, 1920, 1044)] {
            let p = (area.x + area.w - 1, area.y + area.h - 1);
            for sf in [1., 1.5, 2.] {
                for n in [None, Some(1), Some(6), Some(LIST.len())] {
                    for confirm in [true, false] {
                        let r = bounds(area, p, sf, n, confirm);
                        assert_eq!(r.intersect(area), Some(r));
                    }
                }
            }
        }
        let area = Rect::new(0, 0, 1280, 800);
        assert_eq!(
            bounds(area, (50, 30), 1., Some(6), false),
            Rect::new(58, 36, 232, 244)
        );
        assert!(
            bounds(area, (50, 30), 1., Some(1), true).h
                > bounds(area, (50, 30), 1., Some(1), false).h
        );
    }
}
