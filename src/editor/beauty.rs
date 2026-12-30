//! A live output preview. A single worker coalesces slider changes so that
//! dragging on a large image never queues multiple full-size renders.
use super::*;
use crate::frame::{INKS, PAPERS, PRESETS, Style as Look};
use std::{cell::Cell, rc::Rc};
const LANES: [(&str, u16); 4] = [("圆角", 160), ("边框", 24), ("边距", 256), ("投影", 100)];
pub(super) struct Studio {
    source: Arc<RgbaImage>,
    style: Look,
    pixels: Option<Arc<RgbaImage>>,
    thumb: Option<Arc<RenderImage>>,
    working: Option<Task<()>>,
    waiting: Option<&'static str>,
    undo: Vec<Look>,
    redo: Vec<Look>,
    drag: Option<usize>,
    left: Rc<Cell<f32>>,
    note: String,
}
impl Studio {
    pub(super) fn release(&mut self, cx: &mut App) {
        if let Some(image) = self.thumb.take() {
            cx.drop_image(image, None)
        }
    }
    fn value(&self, i: usize) -> u16 {
        [
            self.style.radius,
            self.style.border,
            self.style.margin,
            self.style.shadow,
        ][i]
    }
    fn set(&mut self, i: usize, n: u16) -> bool {
        let n = n.min(LANES[i].1);
        if n == self.value(i) {
            return false;
        }
        match i {
            0 => self.style.radius = n,
            1 => self.style.border = n,
            2 => self.style.margin = n,
            _ => self.style.shadow = n,
        }
        true
    }
    fn bookmark(&mut self) {
        if self.undo.last() != Some(&self.style) {
            self.undo.push(self.style)
        }
        if self.undo.len() > 64 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub(super) fn current(&self) -> Option<Arc<RgbaImage>> {
        self.pixels.clone()
    }
    fn step(&mut self, id: &str) {
        let (from, to) = if id == "undo" {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        while let Some(s) = from.pop() {
            if self.style != s {
                to.push(self.style);
                self.style = s;
                break;
            }
        }
    }
}

impl Editor {
    pub(super) fn decorate(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.close_panel(w, cx);
        self.notice.clear();
        let style = self.last_look.unwrap_or_default();
        self.beauty = Some(Studio {
            source: Arc::new(self.region_image()),
            style,
            working: None,
            thumb: None,
            pixels: None,
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
            waiting: None,
            left: Rc::new(Cell::new(0.)),
            note: String::new(),
        });
        self.restyle(w, cx);
    }
    fn restyle(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(studio) = self.beauty.as_mut() else {
            return;
        };
        studio.note.clear();
        studio.pixels = None;
        studio.waiting = None;
        cx.notify();
        if studio.working.is_some() {
            return;
        }
        let source = studio.source.clone();
        let style = studio.style;
        studio.working = Some(cx.spawn_in(w, async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let data = style.render(&source)?;
                    let mut small = thumbnail(&data, 1480, 1024);
                    checker(&mut small);
                    Ok::<_, anyhow::Error>((Arc::new(data), texture(small)))
                })
                .await;
            let _ = weak.update_in(cx, |s, w, cx| {
                let Some(studio) = s.beauty.as_mut() else {
                    return;
                };
                studio.working = None;
                let queued = studio.waiting.take();
                if studio.style != style {
                    s.restyle(w, cx);
                    s.beauty.as_mut().unwrap().waiting = queued;
                    return;
                }
                studio.release(cx);
                match result {
                    Ok((data, thumb)) => {
                        studio.pixels = Some(data);
                        studio.thumb = Some(thumb);
                        if let Some(id) = queued {
                            s.beauty_action(id, w, cx)
                        }
                    }
                    Err(err) => studio.note = err.to_string(),
                }
                cx.notify()
            });
        }))
    }
    fn beauty_action(&mut self, id: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(studio) = self.beauty.as_mut() else {
            return;
        };
        self.notice.clear();
        match id {
            "cancel" => {
                self.last_look = Some(studio.style);
                self.beauty.take().unwrap().release(cx);
                self.focus.focus(w, cx)
            }
            "undo" | "redo" => {
                studio.step(id);
                self.restyle(w, cx)
            }
            "remember" => {
                let style = studio.style;
                studio.note = match prefs::update(cx, |p| p.favorite_frame = Some(style)) {
                    Ok(()) => "已存为常用样式".into(),
                    Err(e) => format!("无法保存样式  {e}"),
                };
            }
            "favorite" => {
                if let Some(style) = cx.global::<Prefs>().favorite_frame {
                    studio.bookmark();
                    studio.style = style;
                    self.restyle(w, cx);
                } else {
                    studio.note = "调好样式后点击右侧星标收藏".into()
                }
            }
            "save" | "save-as" | "copy" | "pin" | "ok" => {
                if studio.working.is_some() {
                    studio.waiting = Some(id)
                } else if studio.pixels.is_some() {
                    let r = self.selected.unwrap();
                    if let Err(e) = self.output(id, r, w, cx) {
                        self.notice = e.to_string()
                    }
                }
            }
            _ => (),
        }
        cx.notify()
    }
    pub(super) fn beauty_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Context<Self>) {
        let c = k.modifiers.control;
        let id = match k.key.as_str() {
            "escape" => "cancel",
            "enter" if self.owner.is_some() => "ok",
            "enter" => "copy",
            "s" if c && k.modifiers.shift => "save",
            "s" if c => "save-as",
            "c" if c => "copy",
            "t" if c => "pin",
            "z" if c && !k.modifiers.shift => "undo",
            "y" | "z" if c => "redo",
            "b" if c => "remember",
            "5" => "favorite",
            key if matches!(key, "1" | "2" | "3" | "4") => {
                let index = key.parse::<usize>().unwrap() - 1;
                self.apply_look(PRESETS[index].1, w, cx);
                return;
            }
            _ => return,
        };
        self.beauty_action(id, w, cx)
    }
    fn apply_look(&mut self, next: Look, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(st) = self.beauty.as_mut()
            && st.style != next
        {
            st.bookmark();
            st.style = next;
            self.restyle(w, cx)
        }
    }
    fn slide(&mut self, x: Pixels, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(st) = self.beauty.as_mut()
            && let Some(i) = st.drag
        {
            let t = ((f32::from(x) - st.left.get()) / 136.).clamp(0., 1.);
            if st.set(i, (t * f32::from(LANES[i].1)).round() as u16) {
                self.restyle(w, cx)
            }
        }
    }
    fn controls(&self, cx: &Context<Self>) -> Div {
        let st = self.beauty.as_ref().unwrap();
        let style = st.style;
        let mut presets = row().w_full().gap(px(3.));
        for (i, (name, look)) in PRESETS.into_iter().enumerate() {
            presets = presets.child(
                dynamic(("look", i), "", name, style == look)
                    .flex_1()
                    .min_w_0()
                    .px(px(5.))
                    .on_click(cx.listener(move |s, _, w, cx| s.apply_look(look, w, cx))),
            );
        }
        presets = presets.child(
            chip(
                "favorite",
                "",
                "常用",
                cx.global::<Prefs>().favorite_frame == Some(style),
            )
            .on_click(cx.listener(|s, _, w, cx| s.beauty_action("favorite", w, cx))),
        );
        let mut fields = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .w_full()
            .child(
                row().child(muted("样式预设")).child(spacer()).child(
                    chip("remember", "star", "存为常用", false)
                        .on_click(cx.listener(|s, _, w, cx| s.beauty_action("remember", w, cx))),
                ),
            )
            .child(presets)
            .child(div().h(px(1.)).bg(tone(HAIR)).my(px(3.)));
        for (i, (title, max)) in LANES.iter().copied().enumerate() {
            let n = st.value(i);
            let extent = 136. * f32::from(n) / f32::from(max);
            let mut lane = row()
                .gap(px(6.))
                .w_full()
                .h(px(32.))
                .child(div().w(px(34.)).child(title));
            for (symbol, dir) in [("minus", -1), ("plus", 1)] {
                if dir == 1 {
                    let left = st.left.clone();
                    lane = lane.child(
                        div()
                            .id(("rail", i))
                            .relative()
                            .w(px(136.))
                            .h(px(26.))
                            .cursor_pointer()
                            .child(
                                canvas(
                                    |_, _, _| (),
                                    move |b, (), _, _| left.set(f32::from(b.origin.x)),
                                )
                                .size_full()
                                .absolute()
                                .inset_0(),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(11.))
                                    .left_0()
                                    .right_0()
                                    .h(px(4.))
                                    .rounded_full()
                                    .bg(tone(HAIR)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(11.))
                                    .left_0()
                                    .w(px(extent))
                                    .h(px(4.))
                                    .rounded_full()
                                    .bg(tone(TEAL)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(6.))
                                    .left(px(extent - 7.))
                                    .size(px(14.))
                                    .rounded_full()
                                    .border_2()
                                    .border_color(tone(TEAL))
                                    .bg(tone(WHITE))
                                    .shadow_sm(),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                                    if let Some(st) = &mut s.beauty {
                                        st.bookmark();
                                        st.drag = Some(i)
                                    }
                                    s.slide(e.position.x, w, cx)
                                }),
                            ),
                    )
                }
                lane = lane.child(
                    dynamic((symbol, i), symbol, "", false)
                        .min_w(px(23.))
                        .w(px(23.))
                        .px_0()
                        .h(px(24.))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            if let Some(st) = &mut s.beauty {
                                let n =
                                    (i32::from(st.value(i)) + dir).clamp(0, i32::from(max)) as u16;
                                if n != st.value(i) {
                                    st.bookmark();
                                    st.set(i, n);
                                    s.restyle(w, cx)
                                }
                            }
                        })),
                )
            }
            fields = fields.child(lane.child(spacer()).child(muted(format!(
                "{}{}",
                n,
                if i == 3 { "%" } else { " px" }
            ))))
        }
        let mut inks = row().gap(px(6.)).child(div().w(px(44.)).child("线色"));
        for (i, color) in INKS.into_iter().enumerate() {
            let look = Look {
                ink: color,
                border: style.border.max(1),
                ..style
            };
            inks = inks.child(
                swatch(
                    i,
                    "ink",
                    color,
                    color,
                    style.ink == color && style.border != 0,
                )
                .on_click(cx.listener(move |s, _, w, cx| s.apply_look(look, w, cx))),
            )
        }
        let mut papers = row().justify_between();
        for (i, &(_, a, b)) in PAPERS.iter().enumerate() {
            papers = papers.child(
                swatch(i, "paper", a, b, style.paper as usize == i).on_click(cx.listener(
                    move |s, _, w, cx| {
                        s.apply_look(
                            Look {
                                paper: i as u8,
                                ..style
                            },
                            w,
                            cx,
                        )
                    },
                )),
            )
        }
        fields
            .child(inks)
            .child(div().h(px(1.)).bg(tone(HAIR)).my(px(3.)))
            .child(
                row()
                    .child("背景")
                    .child(spacer())
                    .child(muted(PAPERS[style.paper as usize].0)),
            )
            .child(papers)
            .child(muted(if style.shadow > 0 && style.margin == 0 {
                "增加边距可显示外投影"
            } else {
                "拖动调节，点击 − / + 逐像素微调"
            }))
    }
    pub(super) fn beauty_view(&self, v: View, cx: &mut Context<Self>) -> Div {
        let st = self.beauty.as_ref().unwrap();
        let size = st.style.size(st.source.dimensions()).ok();
        let dim = |size: (u32, u32)| format!("{} × {}", size.0, size.1);
        let mut preview = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .bg(tone(0xe9eff3))
            .p(px(16.))
            .overflow_hidden();
        if let Some(img_data) = &st.thumb {
            preview = preview.child(
                img(img_data.clone())
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
        }
        let button = |id: &'static str, glyph, label| {
            action(id, glyph, label, false)
                .on_click(cx.listener(move |s, _, w, cx| s.beauty_action(id, w, cx)))
        };
        let text = if !self.notice.is_empty() {
            self.notice.clone()
        } else if !st.note.is_empty() {
            st.note.clone()
        } else if st.waiting.is_some() {
            "正在生成最终图片…".into()
        } else if st.working.is_some() {
            "更新预览…".into()
        } else {
            "Esc 返回标注".into()
        };
        let narrow = v.w < 696.;
        let mut body = row()
            .w_full()
            .h(px((v.h - 166.).clamp(200., 408.)))
            .gap(px(16.));
        body = body.child(preview).child(
            div()
                .id("look-scroll")
                .h_full()
                .w(px(302.))
                .flex_none()
                .overflow_y_scroll()
                .child(self.controls(cx)),
        );
        div()
            .absolute()
            .inset_0()
            .bg(rgba(0x0a1526ad))
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    s.slide(e.position.x, w, cx)
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| {
                    if let Some(st) = &mut s.beauty {
                        st.drag = None
                    }
                }),
            )
            .child(
                card()
                    .w(px((v.w - 26.).clamp(350., 990.)))
                    .child(
                        row()
                            .gap(px(8.))
                            .child(heading("sparkle", "画布美化"))
                            .when(!narrow, |d| {
                                d.child(muted(format!(
                                    "{}   →   {} px",
                                    dim(st.source.dimensions()),
                                    size.map(dim).unwrap_or_else(|| "…".into())
                                )))
                            })
                            .child(spacer())
                            .child(
                                button("undo", "undo", "")
                                    .when(st.undo.is_empty(), |d| d.opacity(0.35)),
                            )
                            .child(
                                button("redo", "redo", "")
                                    .when(st.redo.is_empty(), |d| d.opacity(0.35)),
                            )
                            .child(sep())
                            .child(button("cancel", "close", "")),
                    )
                    .child(body)
                    .child(
                        row()
                            .gap(px(6.))
                            .child(muted(text).flex_1().min_w_0().truncate())
                            .child(button("save-as", "save-as", "另存为"))
                            .child(button("pin", "pin", "贴图"))
                            .when(self.owner.is_some(), |d| {
                                d.child(button("ok", "check", "应用"))
                            })
                            .child(button("copy", "copy", "复制")),
                    ),
            )
    }
}
fn swatch(i: usize, group: &'static str, a: u32, b: u32, chosen: bool) -> Stateful<Div> {
    let disk = div()
        .size_full()
        .rounded_full()
        .overflow_hidden()
        .border_1()
        .border_color(rgba(0x74869445))
        .when(a != b, |d| {
            d.bg(linear_gradient(
                135.,
                linear_color_stop(rgb(a), 0.),
                linear_color_stop(rgb(b), 1.),
            ))
        })
        .when(a == b && a != 0, |d| d.bg(rgb(a)))
        .when(a == 0, |d| {
            d.bg(tone(WHITE))
                .flex()
                .items_center()
                .justify_center()
                .child(icon("grid", MUTED, 15.))
        });
    div()
        .id((group, i))
        .size(px(28.))
        .rounded_full()
        .border_2()
        .p(px(2.))
        .border_color(if chosen { tone(TEAL) } else { tone(WHITE) })
        .cursor_pointer()
        .hover(|s| s.border_color(tone(0x95d9d0)))
        .child(disk)
}
