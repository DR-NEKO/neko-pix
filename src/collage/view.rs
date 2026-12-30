use super::model::Layout;
use super::*;
use crate::document::Rect;

#[derive(Clone, Copy)]
pub(super) struct Fit {
    left: f32,
    top: f32,
    scale: f32,
    anchor: Pos,
}
fn origin(data: &Board, layout: &Layout) -> Pos {
    if data.style.mode != Mode::Free {
        return (0, 0);
    }
    let first = &data.pieces[0].item;
    (layout.boxes[0].x - first.x, layout.boxes[0].y - first.y)
}
impl Fit {
    fn new(w: f32, h: f32, b: &Board, l: &Layout) -> Self {
        let scale = ((w - 48.) / l.width as f32)
            .min((h - 48.) / l.height as f32)
            .clamp(0.0001, 1.);
        Self {
            scale,
            left: (w - l.width as f32 * scale) * 0.5,
            top: (h - l.height as f32 * scale) * 0.5,
            anchor: origin(b, l),
        }
    }
    fn shift(mut self, b: &Board, l: &Layout) -> Self {
        let (x, y) = origin(b, l);
        self.left += (self.anchor.0 - x) as f32 * self.scale;
        self.top += (self.anchor.1 - y) as f32 * self.scale;
        self
    }
    fn map(self, r: Rect) -> (f32, f32, f32, f32) {
        (
            self.left + r.x as f32 * self.scale,
            self.top + r.y as f32 * self.scale,
            (r.w as f32 * self.scale).max(1.),
            (r.h as f32 * self.scale).max(1.),
        )
    }
}
fn layer(x: f32, y: f32, w: f32, h: f32) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w.max(1.)))
        .h(px(h.max(1.)))
}
fn tag(text: impl Into<SharedString>) -> Div {
    row()
        .px(px(6.))
        .h(px(20.))
        .rounded(px(5.))
        .text_size(px(11.))
        .bg(tone(GREEN))
        .text_color(tone(TEAL))
        .child(text.into())
}
fn section(label: &'static str) -> Div {
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(13.))
        .child(label)
}
impl Studio {
    fn button(
        &self,
        id: &'static str,
        glyph: &'static str,
        label: impl Into<SharedString>,
        active: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        dynamic(id, glyph, label, active).on_click(cx.listener(move |s, _, w, cx| s.act(id, w, cx)))
    }
    pub(super) fn close_allowed(&mut self, cx: &mut Context<Self>) -> bool {
        if self.loading {
            return false;
        }
        if self.state.serial == self.saved || self.state.board.pieces.is_empty() {
            return true;
        }
        self.panel = Some(Panel::Leave { quit: false });
        cx.notify();
        false
    }
    pub(super) fn guard(&self, w: &mut Window, cx: &Context<Self>) {
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |s, cx| s.close_allowed(cx)).unwrap_or(true)
        })
    }
    fn start(
        &mut self,
        index: usize,
        fit: Fit,
        resize: bool,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.loading || self.panel.is_some() || index >= self.state.board.pieces.len() {
            return;
        }
        self.focus.focus(w, cx);
        self.state.index = index;
        self.note.clear();
        self.problem = false;
        self.drag = Some(Drag {
            index,
            fit,
            start: self.state.clone(),
            resize,
            press: e.position,
            snap: Default::default(),
            moved: false,
        });
        cx.notify();
        cx.stop_propagation()
    }
    fn drag(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            return;
        }
        if e.pressed_button != Some(MouseButton::Left) {
            return self.release(cx);
        }
        let d = self.drag.as_mut().unwrap();
        let (dx, dy) = (
            f32::from(e.position.x - d.press.x),
            f32::from(e.position.y - d.press.y),
        );
        if !d.moved && dx.abs() + dy.abs() < 3. {
            return;
        }
        d.moved = true;
        let mut next = d.start.clone();
        let b = &mut next.board;
        let i = d.index;
        let Ok(layout) = b.layout() else { return };
        let r = layout.boxes[i];
        let (dx, dy) = (
            (dx / d.fit.scale).round() as i32,
            (dy / d.fit.scale).round() as i32,
        );
        if d.resize {
            let factor = if r.w >= r.h {
                (r.w + dx) as f32 / r.w as f32
            } else {
                (r.h + dy) as f32 / r.h as f32
            };
            let item = &mut b.pieces[i].item;
            item.zoom = ((item.zoom as f32 * factor).round() as i32).clamp(5, 400) as u16;
        } else if b.style.mode == Mode::Free {
            let item = &b.pieces[i].item;
            let delta = if e.modifiers.alt {
                0
            } else {
                (5. / d.fit.scale).round().clamp(1., 160.) as i32
            };
            let p = (
                (item.x + dx).clamp(-999999, 999999),
                (item.y + dy).clamp(-999999, 999999),
            );
            d.snap = b.move_near(i, p, delta).unwrap_or_default()
        } else {
            let row = b.style.mode == Mode::Row;
            let axis = |r: &Rect| if row { r.x + r.w / 2 } else { r.y + r.h / 2 };
            let pos = axis(&r) + if row { dx } else { dy };
            let (new, _) = layout
                .boxes
                .iter()
                .enumerate()
                .min_by_key(|(_, r)| (axis(r) - pos).abs())
                .unwrap();
            next.index = new;
            let value = b.pieces.remove(i);
            b.pieces.insert(new, value);
        }
        if b.layout().is_ok() {
            self.state = next;
            self.note.clear();
            self.problem = false;
        } else {
            self.note = "已到导出尺寸上限".into();
            self.problem = true;
        }
        cx.notify()
    }
    fn release(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.drag.take() {
            if d.moved {
                let after = std::mem::replace(&mut self.state, d.start);
                self.commit(after, cx);
            }
            cx.notify()
        }
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        let k = &e.keystroke;
        let (ctrl, shift) = (k.modifiers.control, k.modifiers.shift);
        if self.drag.is_some() {
            if k.key == "escape"
                && let Some(d) = self.drag.take()
            {
                self.state = d.start;
                cx.notify()
            }
            return;
        }
        if let Some(panel) = &self.panel {
            if matches!(panel,Panel::File(f) if f.read(cx).is_composing()) {
                return;
            }
            match k.key.as_str() {
                "escape" => self.act("cancel", w, cx),
                "enter" if matches!(panel, Panel::File(_)) => self.act("open-file", w, cx),
                "d" if k.modifiers.alt && matches!(panel, Panel::Leave { .. }) => {
                    self.act("discard", w, cx)
                }
                "enter" if !self.state.board.private() => self.act("draft", w, cx),
                _ => {}
            }
            return;
        }
        let action = match k.key.as_str() {
            "escape" => "close",
            "v" if ctrl => "paste",
            "c" if ctrl => "copy",
            "s" if ctrl && shift => "save",
            "s" if ctrl => "save-as",
            "d" if ctrl => "draft",
            "t" if ctrl => "pin",
            "o" if ctrl => "drafts",
            "i" if ctrl => "file",
            "l" if ctrl => "path",
            "z" if ctrl && shift => "redo",
            "z" if ctrl => "undo",
            "y" if ctrl => "redo",
            "1" => "column",
            "2" => "row",
            "3" => "free",
            "r" if !ctrl => "rotate",
            "a" if !ctrl => "capture",
            "delete" if ctrl && shift => "clear",
            "delete" | "backspace" => "delete",
            "=" | "+" => "plus",
            "-" => "minus",
            "0" => "actual",
            "tab" => {
                let n = self.state.board.pieces.len();
                if n > 0 {
                    self.state.index = (self.state.index + if shift { n - 1 } else { 1 }) % n;
                    cx.notify()
                }
                return;
            }
            "left" | "up" | "right" | "down" => {
                let forward = matches!(k.key.as_str(), "right" | "down");
                if self.state.board.style.mode != Mode::Free || ctrl {
                    if forward { "next" } else { "previous" }
                } else {
                    let mut next = self.state.clone();
                    if let Some(p) = next.board.pieces.get_mut(next.index) {
                        let value = if shift { 10 } else { 1 } * if forward { 1 } else { -1 };
                        if matches!(k.key.as_str(), "up" | "down") {
                            p.item.y += value
                        } else {
                            p.item.x += value
                        }
                        self.commit(next, cx)
                    }
                    return;
                }
            }
            _ => return,
        };
        self.act(action, w, cx);
        cx.stop_propagation()
    }
    fn header(&self, compact: bool, cx: &Context<Self>) -> Div {
        let b = &self.state.board;
        row()
            .flex_none()
            .h(px(52.))
            .px(px(14.))
            .gap(px(7.))
            .bg(tone(WHITE))
            .border_b_1()
            .border_color(tone(HAIR))
            .child(
                heading("combine", "拼图")
                    .h_full()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            )
            .when(!b.pieces.is_empty(), |d| {
                d.child(tag(format!("{} 张", b.pieces.len())))
            })
            .when(b.private(), |d| d.child(tag("私密")))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            )
            .child(
                self.button("undo", "undo", "", false, cx)
                    .when(self.past.is_empty(), |b| b.opacity(0.38)),
            )
            .child(
                self.button("redo", "redo", "", false, cx)
                    .when(self.future.is_empty(), |b| b.opacity(0.38)),
            )
            .child(sep())
            .child(
                self.button(
                    "draft",
                    "download",
                    if compact {
                        "存草稿"
                    } else {
                        "存草稿  Ctrl+D"
                    },
                    false,
                    cx,
                )
                .when(b.private(), |d| d.opacity(0.4)),
            )
            .child(self.button("drafts", "history", "草稿", self.page == Page::Drafts, cx))
            .child(sep())
            .child(
                action("minimize", "minimize", "", false).on_click(|_, w, _| w.minimize_window()),
            )
            .child(
                action("close", "close", "", false)
                    .on_click(cx.listener(|s, _, w, cx| s.act("close", w, cx))),
            )
    }
    fn top(&self, compact: bool, cx: &Context<Self>) -> Div {
        let b = &self.state.board;
        let mut modes = row()
            .gap(px(2.))
            .p(px(3.))
            .rounded(px(9.))
            .bg(tone(WHITE))
            .border_1()
            .border_color(tone(HAIR));
        for (id, glyph, title, mode) in [
            ("column", "arrow-down", "竖排", Mode::Column),
            ("row", "arrow-right", "横排", Mode::Row),
            ("free", "move", "自由", Mode::Free),
        ] {
            modes = modes.child(
                self.button(id, glyph, title, b.style.mode == mode, cx)
                    .h(px(28.)),
            )
        }
        row()
            .flex_none()
            .h(px(51.))
            .gap(px(6.))
            .px(px(14.))
            .bg(tone(WHITE))
            .border_b_1()
            .border_color(tone(HAIR))
            .child(self.button("capture", "capture", "截图", false, cx))
            .child(self.button("file", "folder", "文件", false, cx))
            .child(self.button(
                "paste",
                "clipboard",
                if compact { "粘贴" } else { "粘贴  Ctrl+V" },
                false,
                cx,
            ))
            .child(self.button(
                "sources",
                "layers",
                "贴图与历史",
                self.page == Page::Sources,
                cx,
            ))
            .child(spacer())
            .child(modes)
    }
    fn assets(&mut self, cx: &mut Context<Self>) {
        let pieces = &self.state.board.pieces;
        self.images.retain(|(id, angle), v| {
            let used = pieces.iter().any(|p| p.id == *id && p.item.turn == *angle);
            if !used {
                cx.drop_image(v.clone(), None)
            }
            used
        });
        for p in pieces {
            self.images.entry((p.id, p.item.turn)).or_insert_with(|| {
                let small = thumbnail(&p.src, 1190, 900);
                texture(match p.item.turn {
                    1 => image::imageops::rotate90(&small),
                    2 => image::imageops::rotate180(&small),
                    3 => image::imageops::rotate270(&small),
                    _ => small,
                })
            });
        }
    }
    fn scene(&self, width: f32, height: f32, cx: &Context<Self>) -> Div {
        let b = &self.state.board;
        let mut root = div()
            .relative()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .rounded(px(11.))
            .bg(tone(0xe5edf1))
            .overflow_hidden();
        let Ok(layout) = b.layout() else {
            return root
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.))
                .child(
                    row()
                        .size(px(60.))
                        .rounded(px(17.))
                        .justify_center()
                        .bg(tone(WHITE))
                        .child(icon("combine", TEAL, 31.)),
                )
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(16.))
                        .child("拖入图片开始拼图"),
                )
                .child(muted("也可以截图、粘贴或从贴图与历史里挑选"))
                .child(
                    row()
                        .gap(px(8.))
                        .pt(px(5.))
                        .child(
                            action("new", "capture", "截一张", false)
                                .on_click(cx.listener(|s, _, w, cx| s.act("capture", w, cx))),
                        )
                        .child(
                            action("load", "folder", "添加文件", false)
                                .on_click(cx.listener(|s, _, w, cx| s.act("file", w, cx))),
                        ),
                );
        };
        let fit = self.drag.as_ref().map_or_else(
            || Fit::new(width, height, b, &layout),
            |d| d.fit.shift(b, &layout),
        );
        let (cw, ch) = (
            layout.width as f32 * fit.scale,
            layout.height as f32 * fit.scale,
        );
        let bg = COLORS[b.style.bg as usize].1;
        let mut paper = layer(fit.left, fit.top, cw, ch)
            .shadow_md()
            .bg(rgb(if bg == 0 { 0xf6f8fa } else { bg }));
        if bg == 0 {
            // The pattern lives only on the preview. Full transparency remains
            // intact in bake(), including holes created by free selection.
            paper = paper.overflow_hidden();
            // Use fixed-size tiles so the checker retains square cells even
            // on a single tall page or a very wide strip of captures.
            for row in 0..(ch / 420.).ceil() as usize {
                for col in 0..(cw / 680.).ceil() as usize {
                    paper = paper.child(
                        layer(col as f32 * 680., row as f32 * 420., 680., 420.)
                            .child(img(self.checker.clone()).w(px(680.)).h(px(420.))),
                    );
                }
            }
        }
        root = root.child(paper);
        for (i, (p, r)) in b.pieces.iter().zip(&layout.boxes).enumerate() {
            let (x, y, w, h) = fit.map(*r);
            let image = &self.images[&(p.id, p.item.turn)];
            root = root.child(
                layer(x, y, w, h)
                    .cursor(CursorStyle::OpenHand)
                    .child(
                        img(image.clone())
                            .w(px(w))
                            .h(px(h))
                            .object_fit(ObjectFit::Fill),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            s.start(i, fit, false, e, w, cx)
                        }),
                    )
                    .on_scroll(cx.listener(move |s, e: &ScrollEvent, w, cx| {
                        if s.drag.is_some() || s.loading {
                            return;
                        }
                        let n = f32::from(e.delta.pixel_delta(px(20.)).y);
                        if i < s.state.board.pieces.len() && n.abs() > 0.1 {
                            s.state.index = i;
                            s.act(if n > 0. { "plus" } else { "minus" }, w, cx)
                        }
                    })),
            );
        }
        if let Some(r) = layout.boxes.get(self.state.index) {
            let (x, y, w, h) = fit.map(*r);
            let index = self.state.index;
            root = root.child(
                layer(x - 1.5, y - 1.5, w + 3., h + 3.)
                    .border_2()
                    .border_color(rgb(0x08a28d)),
            );
            if let Some(d) = &self.drag {
                if let Some(edge) = d.snap.0 {
                    root = root.child(
                        layer(x + edge as f32 * fit.scale, 0., 1., height).bg(rgba(0x00a78daa)),
                    )
                }
                if let Some(edge) = d.snap.1 {
                    root = root.child(
                        layer(0., y + edge as f32 * fit.scale, width, 1.).bg(rgba(0x00a78daa)),
                    )
                }
            }
            root = root.child(
                layer(x + w - 6., y + h - 6., 13., 13.)
                    .rounded(px(3.))
                    .bg(rgb(WHITE))
                    .border_2()
                    .border_color(rgb(0x008575))
                    .cursor(CursorStyle::ResizeUpLeftDownRight)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            s.start(index, fit, true, e, w, cx)
                        }),
                    ),
            );
        }
        root
    }
    fn selection(&self, compact: bool, cx: &Context<Self>) -> Div {
        let b = &self.state.board;
        let Some(p) = b.pieces.get(self.state.index) else {
            return row().child(muted("支持 PNG、JPEG、WebP 等图片和 .npix 草稿"));
        };
        let free = b.style.mode == Mode::Free;
        let text = if free {
            format!("X {}    Y {}", p.item.x, p.item.y)
        } else if compact {
            format!("第 {} 张", self.state.index + 1)
        } else {
            p.item.label.clone()
        };
        row()
            .flex_none()
            .gap(px(if compact { 2. } else { 5. }))
            .w_full()
            .child(muted(text).flex_1().min_w_0().truncate())
            .child(self.button("minus", "minus", "", false, cx).px(px(4.)))
            .child(
                self.button("actual", "", format!("{}%", p.item.zoom), false, cx)
                    .px(px(4.))
                    .min_w(px(51.)),
            )
            .child(self.button("plus", "plus", "", false, cx).px(px(4.)))
            .child(sep())
            .child(self.button(
                "rotate",
                "rotate-right",
                if compact { "" } else { "旋转" },
                false,
                cx,
            ))
            .child(self.button(
                "previous",
                if free { "arrow-down" } else { "arrow-up" },
                if compact {
                    ""
                } else if free {
                    "下移一层"
                } else {
                    "前移"
                },
                false,
                cx,
            ))
            .child(self.button(
                "next",
                if free { "arrow-up" } else { "arrow-down" },
                if compact {
                    ""
                } else if free {
                    "上移一层"
                } else {
                    "后移"
                },
                false,
                cx,
            ))
            .child(self.button("delete", "trash", "", false, cx))
    }

    fn counter(
        &self,
        name: &'static str,
        v: u16,
        minus: &'static str,
        plus: &'static str,
        cx: &Context<Self>,
    ) -> Div {
        row()
            .h(px(30.))
            .gap(px(6.))
            .child(muted(name))
            .child(spacer())
            .child(
                self.button(minus, "minus", "", false, cx)
                    .min_w(px(26.))
                    .h(px(25.))
                    .px(px(2.)),
            )
            .child(div().min_w(px(48.)).text_center().child(format!("{v} px")))
            .child(
                self.button(plus, "plus", "", false, cx)
                    .min_w(px(26.))
                    .h(px(25.))
                    .px(px(2.)),
            )
    }
    fn stack(&self, width: f32, cx: &Context<Self>) -> Div {
        let board = &self.state.board;
        let style = board.style;
        let mut options = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .flex_none()
            .px(px(13.))
            .py(px(7.))
            .child(
                row().child(section("画布设置")).child(spacer()).child(
                    self.button("reset", "reset", "复位", false, cx)
                        .text_size(px(12.))
                        .h(px(25.))
                        .px(px(5.)),
                ),
            );
        if style.mode != Mode::Free {
            let mut align = row().gap(px(3.)).justify_between();
            let col = style.mode == Mode::Column;
            for (k, id, label) in [
                (Align::Start, "start", if col { "居左" } else { "顶部" }),
                (Align::Center, "center", "居中"),
                (Align::End, "end", if col { "居右" } else { "底部" }),
            ] {
                align = align.child(
                    self.button(id, "", label, k == style.align, cx)
                        .h(px(27.))
                        .flex_1()
                        .px(px(3.)),
                )
            }
            options = options.child(align)
        } else {
            options = options.child(muted("拖动对齐，按 Alt 暂停吸附").h(px(27.)))
        }
        options = options
            .child(self.counter(
                if style.mode == Mode::Free {
                    "吸附间距"
                } else {
                    "间距"
                },
                style.gap,
                "gap-down",
                "gap-up",
                cx,
            ))
            .child(self.counter("外边距", style.pad, "pad-down", "pad-up", cx))
            .child(
                row()
                    .child(muted("背景"))
                    .child(spacer())
                    .child(muted(COLORS[style.bg as usize].0)),
            );
        let mut colors = row().justify_between();
        for (idx, (_, color)) in COLORS.iter().enumerate() {
            let selected = style.bg as usize == idx;
            colors = colors.child(
                div()
                    .id(("bg", idx))
                    .size(px(((width - 28.) / 9.).min(24.)))
                    .rounded_full()
                    .p(px(1.5))
                    .border_2()
                    .border_color(tone(if selected { TEAL } else { WHITE }))
                    .hover(|d| d.border_color(tone(0x80cec0)))
                    .cursor_pointer()
                    .child(
                        row()
                            .size_full()
                            .rounded_full()
                            .justify_center()
                            .bg(rgb(*color))
                            .border_1()
                            .border_color(rgba(0x8a97a04f))
                            .when(idx == 0, |d| {
                                d.bg(rgb(WHITE)).child(icon("grid", MUTED, 14.))
                            }),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if !s.loading && s.state.board.style.bg as usize != idx {
                            let mut next = s.state.clone();
                            next.board.style.bg = idx as u8;
                            s.commit(next, cx)
                        }
                    })),
            )
        }
        let mut list = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(4.))
            .px(px(8.))
            .pb(px(10.));
        for (i, piece) in board.pieces.iter().enumerate() {
            let img_data = &self.images[&(piece.id, piece.item.turn)];
            let active = self.state.index == i;
            let label = if width < 228. {
                format!("{}×{}", piece.src.width(), piece.src.height())
            } else {
                format!(
                    "{}×{} · {}%",
                    piece.src.width(),
                    piece.src.height(),
                    piece.item.zoom
                )
            };
            let info = if piece.private {
                "私密图片".into()
            } else {
                piece.item.label.clone()
            };
            list = list.child(
                row()
                    .id(("piece", i))
                    .h(px(56.))
                    .flex_none()
                    .w_full()
                    .gap(px(8.))
                    .px(px(7.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(active, |d| d.bg(tone(GREEN)))
                    .hover(|d| d.bg(tone(HOVER)))
                    .child(muted(format!("{}", i + 1)).w(px(15.)))
                    .child(
                        img(img_data.clone())
                            .w(px(46.))
                            .h(px(40.))
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .flex_1()
                            .gap(px(3.))
                            .child(div().truncate().child(info))
                            .child(muted(label).text_size(px(11.)).truncate()),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if i < s.state.board.pieces.len() {
                            s.state.index = i;
                            cx.notify()
                        }
                    })),
            )
        }
        if board.pieces.is_empty() {
            list = list.child(muted("图片会按加入顺序排列").px(px(7.)).py(px(9.)))
        }
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h(px(325.))
            .child(options.child(colors))
            .child(div().flex_none().bg(tone(HAIR)).h(px(1.)).my(px(6.)))
            .child(
                row()
                    .h(px(34.))
                    .flex_none()
                    .px(px(14.))
                    .child(section("图片顺序"))
                    .child(spacer())
                    .child(muted("Tab 切换")),
            )
            .child(
                list.id("collage-stack")
                    .overflow_y_scroll()
                    .track_scroll(&self.stack_scroll),
            )
    }
    fn others(&self, cx: &Context<Self>) -> Div {
        let mut list = div().flex().flex_col().px(px(10.)).gap(px(4.)).pb(px(12.));
        if self.page == Page::Drafts {
            list = list
                .child(section("最近的拼图草稿").p(px(6.)))
                .child(muted("载入后可撤销").px(px(6.)).pb(px(7.)));
            for (idx, path) in self.recent.iter().enumerate() {
                let path = path.clone();
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                let mut parts = name.split('-');
                let (date, time, shape) = (
                    parts.nth(1).unwrap_or(""),
                    parts.next().unwrap_or(""),
                    parts.next().unwrap_or(""),
                );
                let stamp = if time.len() == 6 && time.is_ascii() {
                    format!("{}  {}:{}:{}", date, &time[..2], &time[2..4], &time[4..])
                } else {
                    name.to_string()
                };
                let text = if shape.is_empty() {
                    "打开独立草稿".into()
                } else {
                    format!("{} px", shape.replace('x', " × "))
                };
                list = list.child(
                    row()
                        .id(("resume", idx))
                        .h(px(55.))
                        .gap(px(8.))
                        .p(px(7.))
                        .rounded(px(7.))
                        .cursor_pointer()
                        .hover(|d| d.bg(tone(HOVER)))
                        .child(icon("combine", TEAL, 18.))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .child(div().truncate().child(stamp))
                                .child(muted(text).truncate()),
                        )
                        .on_click(
                            cx.listener(move |s, _, w, cx| s.load(vec![path.clone()], w, cx)),
                        ),
                )
            }
            if self.recent.is_empty() {
                list = list.child(muted("Ctrl+D 保存当前拼图").p(px(6.)))
            }
            return list;
        }
        list = list.child(section("桌面贴图").p(px(6.)));
        let mut count = 0;
        for handle in pin::session::all(cx) {
            let Ok(p) = handle.read(cx) else { continue };
            count += 1;
            let title = if p.doc.meta.private {
                "私密贴图".into()
            } else {
                format!("贴图 {count}  ·  {}", p.group)
            };
            let dims = format!("{} × {}", p.doc.base.width(), p.doc.base.height());
            list = list.child(
                row()
                    .id(("live", p.id as usize))
                    .h(px(58.))
                    .px(px(6.))
                    .gap(px(7.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(|d| d.bg(tone(HOVER)))
                    .child(
                        img(p.preview.clone())
                            .w(px(62.))
                            .h(px(44.))
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(title))
                            .child(muted(dims)),
                    )
                    .child(icon("plus", TEAL, 16.))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let Ok(pin) = handle.read(cx) else {
                            return s.status("贴图已关闭", true, cx);
                        };
                        let value = Piece::new("贴图", pin.doc.flat(), pin.doc.meta.private);
                        if let Err(e) = s.add(vec![value], cx) {
                            s.status(e.to_string(), true, cx)
                        } else {
                            s.page = Page::Sources
                        }
                    })),
            )
        }
        if count == 0 {
            list = list.child(muted("桌面上还没有贴图").p(px(6.)))
        }
        list = list.child(section("最近截图与关闭的贴图").p(px(6.)));
        let mut any = false;
        for record in cx
            .global::<History>()
            .entries
            .iter()
            .filter(|r| r.kind != Kind::Area)
            .take(24)
        {
            any = true;
            let id = record.id;
            let thumbnail = self.thumbs.get(&id);
            let dims = format!("{} × {}", record.width, record.height);
            list = list.child(
                row()
                    .id(("recent", id as usize))
                    .h(px(58.))
                    .px(px(6.))
                    .gap(px(7.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(|d| d.bg(tone(HOVER)))
                    .child(div().w(px(62.)).h(px(44.)).when_some(thumbnail, |d, p| {
                        d.child(img(p.clone()).size_full().object_fit(ObjectFit::Contain))
                    }))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(div().truncate().child(record.age()))
                            .child(muted(dims)),
                    )
                    .child(icon("plus", TEAL, 16.))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let result = cx.global::<History>().pixels(id).and_then(|pixels| {
                            s.add(vec![Piece::new("历史图片", pixels, false)], cx)
                        });
                        if let Err(e) = result {
                            s.status(e.to_string(), true, cx)
                        } else {
                            s.page = Page::Sources
                        }
                    })),
            )
        }
        if !any {
            list = list.child(muted("没有可用的图片记录").p(px(6.)))
        }
        list
    }
    fn side(&self, width: f32, cx: &Context<Self>) -> Div {
        let mut tabs = row().gap(px(4.)).p(px(9.)).flex_none().justify_between();
        for (id, name, page) in [
            ("stack", "画布", Page::Stack),
            ("sources-tab", "素材", Page::Sources),
            ("drafts-tab", "草稿", Page::Drafts),
        ] {
            tabs = tabs.child(
                dynamic(id, "", name, self.page == page)
                    .flex_1()
                    .px(px(4.))
                    .h(px(29.))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.act(
                            match page {
                                Page::Stack => "stack",
                                Page::Drafts => "drafts",
                                Page::Sources => "sources",
                            },
                            w,
                            cx,
                        )
                    })),
            )
        }
        div()
            .w(px(width))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(tone(HAIR))
            .bg(tone(WHITE))
            .child(tabs)
            .child(
                div()
                    .id(match self.page {
                        Page::Stack => "pictures",
                        Page::Sources => "history",
                        Page::Drafts => "draft-list",
                    })
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(if self.page == Page::Stack {
                        self.stack(width, cx)
                    } else {
                        self.others(cx)
                    }),
            )
    }
    fn modal(&self, p: &Panel, cx: &Context<Self>) -> Div {
        let mut sheet = card().w(px(456.));
        match p {
            Panel::File(field) => {
                sheet = sheet
                    .child(heading("folder", "添加本地图片或打开拼图草稿"))
                    .child(muted(
                        "输入绝对路径或 ~/ 开头的路径，也可把文件直接拖到画布。",
                    ))
                    .child(field.clone())
                    .child(
                        row()
                            .justify_end()
                            .gap(px(8.))
                            .child(self.button("cancel", "", "取消", false, cx))
                            .child(
                                action("ok", "folder", "打开", false)
                                    .on_click(cx.listener(|s, _, w, cx| s.act("open-file", w, cx))),
                            ),
                    );
            }
            Panel::Leave { quit } => {
                let private = self.state.board.private();
                sheet = sheet
                    .child(heading(
                        "combine",
                        if *quit {
                            "退出前保存拼图？"
                        } else {
                            "关闭未保存的拼图？"
                        },
                    ))
                    .child(muted(if private {
                        "含有私密图片，关闭后将清除内存中的编辑步骤。"
                    } else {
                        "可把图片和布局保存在本机，下次再继续。已导出的文件会保留。"
                    }))
                    .child(
                        row()
                            .gap(px(7.))
                            .justify_end()
                            .child(self.button("cancel", "", "继续编辑", false, cx))
                            .child(self.button("discard", "", "放弃草稿  Alt+D", false, cx))
                            .when(!private, |d| {
                                d.child(
                                    action("ok", "download", "存草稿并关闭", false)
                                        .on_click(cx.listener(|s, _, w, cx| s.act("draft", w, cx))),
                                )
                            }),
                    );
            }
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x0c203867))
            .flex()
            .items_center()
            .justify_center()
            .child(sheet)
    }
}
impl Render for Studio {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.assets(cx);
        let active = (self.page == Page::Stack && !self.state.board.pieces.is_empty())
            .then_some(self.state.index);
        if self.last_active != active {
            if let Some(index) = active {
                self.stack_scroll.scroll_to_item(index);
            }
            self.last_active = active;
        }
        let size = w.viewport_size();
        let (width, height) = (f32::from(size.width), f32::from(size.height));
        let compact = width < 883.;
        let side = if compact { 209. } else { 246. };
        let body = (height - 165.).max(190.);
        let stage = (width - 2. - side - 28.).max(280.);
        let b = &self.state.board;
        let message = if !self.note.is_empty() {
            self.note.clone()
        } else if b.pieces.is_empty() {
            "Ctrl+J  从选区或贴图加入".into()
        } else if b.style.mode == Mode::Free {
            "拖动定位，方向键微调，Ctrl+方向键调层次".into()
        } else {
            "拖动排序，滚轮或右下角调大小".into()
        };
        let mut left = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .p(px(14.))
            .gap(px(10.))
            .h_full()
            .child(self.scene(stage, (body - 72.).max(96.), cx));
        left = left.child(self.selection(compact, cx));
        let mut root = surface(cx)
            .relative()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_drop(cx.listener(|s, paths: &ExternalPaths, w, cx| {
                if !matches!(s.panel, Some(Panel::Leave { .. })) {
                    s.load(paths.paths().to_vec(), w, cx)
                }
            }))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(MouseButton::Left, cx.listener(|s, _, _, cx| s.release(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|s, _, _, cx| s.release(cx)))
            .child(self.header(compact, cx))
            .child(self.top(compact, cx))
            .child(
                row()
                    .w_full()
                    .h(px(body))
                    .flex_none()
                    .child(left)
                    .child(self.side(side, cx)),
            );
        let mut footer = row()
            .w_full()
            .h(px(60.))
            .flex_none()
            .px(px(15.))
            .gap(px(7.))
            .bg(tone(WHITE))
            .border_t_1()
            .border_color(tone(HAIR));
        if let Ok(layout) = b.layout() {
            footer = footer.child(tag(format!("{} × {} px", layout.width, layout.height)))
        }
        footer = footer.child(
            muted(message)
                .flex_1()
                .min_w_0()
                .truncate()
                .when(self.problem, |d| d.text_color(tone(0xb33d36))),
        );
        for (id, glyph, label) in [
            ("save-as", "save-as", "另存为"),
            ("pin", "pin", "贴图"),
            ("copy", "copy", "复制拼图"),
        ] {
            footer = footer.child(
                action(id, glyph, label, false)
                    .when(b.pieces.is_empty() || self.loading, |d| d.opacity(0.45))
                    .on_click(cx.listener(move |s, _, w, cx| s.act(id, w, cx))),
            )
        }
        root = root.child(footer);
        if let Some(p) = &self.panel {
            root = root.child(self.modal(p, cx))
        }
        root
    }
}
