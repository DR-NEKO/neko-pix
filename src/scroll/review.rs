//! The cut preview never reads the live desktop. Bounds are transformed
//! between logical GPUI pixels and the visible source excerpts, also on HiDPI.
use super::*;
use crate::stitch::Stitcher;
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Debug)]
struct View {
    right: bool,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    scale: f32,
    start: u32,
    end: u32,
}
impl View {
    fn new(
        (width, height): (f32, f32),
        right: bool,
        len: u32,
        cross: u32,
        detail: bool,
        offset: u32,
    ) -> Self {
        let (vw, vh) = ((width - 48.).max(32.), (height - 178.).max(32.));
        let (along, across) = if right { (vw, vh) } else { (vh, vw) };
        let max_scale = (across / cross as f32).min(1.);
        let scale = if detail {
            max_scale
        } else {
            max_scale.min(along / len as f32)
        };
        let visible = if detail {
            ((along / scale).floor() as u32).clamp(1, len)
        } else {
            len
        };
        let start = offset.min(len - visible);
        let (w, h) = if right {
            (visible, cross)
        } else {
            (cross, visible)
        };
        let (w, h) = (w as f32 * scale, h as f32 * scale);
        Self {
            right,
            x: (width - w) * 0.5,
            y: 68. + (vh - h) * 0.5,
            w,
            h,
            scale,
            start,
            end: start + visible,
        }
    }
    fn hit(&self, p: Point<Pixels>, clamp: bool) -> Option<u32> {
        let (x, y) = (f32::from(p.x) - self.x, f32::from(p.y) - self.y);
        if !clamp && (x < 0. || y < 0. || x > self.w || y > self.h) {
            return None;
        }
        let at = if self.right { x } else { y };
        Some(self.start + ((at / self.scale).round() as u32).min(self.end - self.start))
    }
    fn highlight(&self, range: &Range<u32>) -> Option<Div> {
        let span = (range.start.max(self.start))..(range.end.min(self.end));
        if span.is_empty() {
            return None;
        }
        let first = (span.start - self.start) as f32 * self.scale;
        let size = (span.len() as f32 * self.scale).max(1.);
        let rect = if self.right {
            layer(self.x + first, self.y, size, self.h)
        } else {
            layer(self.x, self.y + first, self.w, size)
        };
        Some(
            rect.bg(rgba(0xe763423d))
                .border_1()
                .border_color(rgb(0xe45b3f)),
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
#[derive(Default)]
pub(super) struct Review {
    tex: Option<Arc<RenderImage>>,
    view: Option<View>,
    selection: Option<Range<u32>>,
    anchor: Option<u32>,
    detail: bool,
    offset: u32,
    note: String,
}
impl Review {
    pub fn clear(&mut self, cx: &mut App) {
        if let Some(old) = self.tex.take() {
            cx.drop_image(old, None)
        }
    }
    fn slide(&mut self, amount: i32) {
        if let Some(v) = self.view {
            self.offset = v.start.saturating_add_signed(amount);
        }
    }
    fn down(&mut self, p: Point<Pixels>) {
        let Some(v) = self.view else { return };
        let Some(at) = v.hit(p, false) else { return };
        let edge = (6. / v.scale).ceil() as u32;
        if let Some(r) = &self.selection {
            if at.abs_diff(r.start) <= edge {
                self.anchor = Some(r.end);
                return;
            }
            if at.abs_diff(r.end) <= edge {
                self.anchor = Some(r.start);
                return;
            }
        }
        self.selection = None;
        self.anchor = Some(at);
        self.note.clear();
    }
    fn drag(&mut self, p: Point<Pixels>) {
        if let Some(origin) = self.anchor
            && let Some(at) = self.view.and_then(|v| v.hit(p, true))
        {
            self.selection = (origin != at).then_some(origin.min(at)..origin.max(at));
        }
    }
    fn change(&mut self, key: &str, strip: &mut Stitcher) -> Result<()> {
        match key {
            "undo" => {
                strip.cuts.undo();
            }
            "redo" => {
                strip.cuts.redo();
            }
            "cut" | "keep" => {
                strip.cuts.edit(
                    self.selection.clone().context("先在图片上拖选一段")?,
                    key == "keep",
                )?;
            }
            "zoom" => {
                self.detail = !self.detail;
                self.offset = if self.detail {
                    self.selection
                        .as_ref()
                        .map_or(0, |r| r.start.saturating_sub(24))
                } else {
                    0
                };
                return Ok(());
            }
            "reset" => {
                self.selection = None;
                self.note.clear();
                return Ok(());
            }
            _ => return Ok(()),
        }
        self.selection = None;
        self.note.clear();
        self.view = None;
        Ok(())
    }
}
impl Bar {
    pub(super) fn review_open(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(side) = &self.side {
            side.hide(cx);
        }
        self.review = Some(Default::default());
        let desk = &cx.global::<Core>().desktop;
        let screen = desk.work_area();
        let area = self.cfg.area;
        let monitor = desk
            .monitors()
            .into_iter()
            .find(|r| r.contains((area.x + area.w / 2, area.y + area.h / 2)))
            .and_then(|r| r.intersect(screen))
            .unwrap_or(screen);
        let (width, height) = (
            ((876. * w.scale_factor()) as i32).min(monitor.w),
            ((612. * w.scale_factor()) as i32).min(monitor.h),
        );
        let bounds = Rect::new(
            monitor.x + (monitor.w - width) / 2,
            monitor.y + (monitor.h - height) / 2,
            width,
            height,
        );
        let id = native_id(w);
        w.set_window_title("裁剪长图 · NekoPix");
        self.prior_focus = desk.focused().filter(|&v| v != id && v != 0);
        position(bounds, id, cx);
        desk.focus(id);
        self.focus.focus(w, cx);
        cx.notify();
    }
    fn review_close(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut r) = self.review.take() {
            r.clear(cx)
        }
        w.set_window_title("采集 · NekoPix");
        let id = native_id(w);
        position(self.bounds, id, cx);
        let desk = &cx.global::<Core>().desktop;
        if let Some(prior) = self.prior_focus.take()
            && desk.focused() == Some(id)
        {
            desk.focus(prior);
        }
        self.message = "已暂停，选择滚动方式".into();
        self.refresh(w, cx);
    }
    fn review_act(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.hover.clear();
        if self.in_flight {
            return;
        }
        let Some(r) = &mut self.review else { return };
        match key {
            "back" => self.review_close(w, cx),
            "quit" if r.selection.is_some() => {
                r.selection = None;
                r.note.clear();
            }
            "quit" => self.review_close(w, cx),
            "done" | "split" if r.selection.is_some() => {
                r.note = "请先点删除或保留，也可按 Esc 清除选择".into()
            }
            "done" => self.request(Command::Done, w, cx),
            "split" => self.save_parts(w, cx),
            _ => {
                if let Some(s) = &mut self.state
                    && let Err(e) = r.change(key, &mut s.strip)
                {
                    r.note = e.to_string()
                }
            }
        }
        cx.notify()
    }
    fn save_parts(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.state.take() else { return };
        self.in_flight = true;
        let output = cx
            .global::<Prefs>()
            .for_action(crate::routes::Route::Scroll);
        cx.spawn_in(w, async move |weak, cx| {
            let (state, result) = cx
                .background_executor()
                .spawn(async move {
                    let result = s.strip.save_segments(&output);
                    (s, result)
                })
                .await;
            let _ = weak.update_in(cx, |s, _, cx| {
                s.state = Some(state);
                s.in_flight = false;
                if let Some(r) = &mut s.review {
                    r.note = match result {
                        Ok(n) => format!("已保存 {n} 段 PNG"),
                        Err(e) => format!("{e:#}"),
                    };
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn review_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let key = match k.key.as_ref() {
            "escape" => "quit",
            "enter" => "done",
            "delete" | "backspace" => "cut",
            "z" if k.modifiers.control && k.modifiers.shift => "redo",
            "z" if k.modifiers.control => "undo",
            "y" if k.modifiers.control => "redo",
            "s" if k.modifiers.control => "split",
            "space" => "zoom",
            "up" | "left" | "right" | "down" | "pageup" | "pagedown" | "home" | "end" => {
                let Some(r) = &mut self.review else { return };
                let Some(v) = r.view else { return };
                let len = self.state.as_ref().map_or(v.end, |s| s.strip.cuts.len());
                let direction = if matches!(k.key.as_ref(), "up" | "left" | "pageup" | "home") {
                    -1
                } else {
                    1
                };
                if let Some(range) = r.selection.as_mut()
                    && !k.key.starts_with("page")
                {
                    if k.modifiers.shift {
                        range.end = range
                            .end
                            .saturating_add_signed(direction)
                            .clamp(range.start + 1, len)
                    } else {
                        range.start = range
                            .start
                            .saturating_add_signed(direction)
                            .min(range.end - 1)
                    }
                } else {
                    r.detail = true;
                    r.slide(if matches!(k.key.as_ref(), "home" | "end") {
                        direction * 100000
                    } else {
                        direction * (v.end - v.start) as i32 / 2
                    })
                }
                cx.notify();
                return;
            }
            _ => return,
        };
        self.review_act(key, w, cx)
    }
    fn review_button(
        &self,
        id: &'static str,
        glyph: &'static str,
        label: &'static str,
        key: &'static str,
        active: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        action(id, glyph, "", active)
            .size(px(34.))
            .px_0()
            .on_hover(Self::hint(label, cx))
            .on_click(cx.listener(move |s, _, w, cx| s.review_act(key, w, cx)))
    }
    pub(super) fn review_ui(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let size = w.viewport_size();
        let (width, height) = (f32::from(size.width), f32::from(size.height));
        let mut root = div()
            .relative()
            .size_full()
            .bg(tone(WHITE))
            .border_1()
            .border_color(tone(HAIR))
            .overflow_hidden()
            .font_family(crate::ui::font(cx))
            .text_size(px(13.))
            .text_color(tone(INK))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::review_key));
        let Some(state) = self.state.as_ref() else {
            return root
                .flex()
                .items_center()
                .justify_center()
                .child("正在输出长图，请稍候…");
        };
        let r = self.review.as_mut().unwrap();
        let len = state.strip.cuts.len();
        let v = View::new(
            (width, height),
            self.cfg.right,
            len,
            state.strip.cross(),
            r.detail,
            r.offset,
        );
        if r.view != Some(v) || r.tex.is_none() {
            r.clear(cx);
            r.tex = Some(texture(
                state
                    .strip
                    .preview(v.start..v.end, (v.scale * w.scale_factor()).min(1.)),
            ));
            r.view = Some(v);
            r.offset = v.start;
        }
        let detail = r.detail;
        let (out_w, out_h) = state.strip.dimensions(len);
        let label = format!("{out_w} × {out_h}");
        let selection = r.selection.clone();
        let info = if let Some((title, _)) = &self.hover.state {
            title.to_string()
        } else if !r.note.is_empty() {
            r.note.clone()
        } else if let Some(part) = &selection {
            format!("{} – {}   ·   已选 {} px", part.start, part.end, part.len())
        } else if detail {
            format!("{} – {}  /  {len} px", v.start, v.end)
        } else {
            String::new()
        };
        let image = r.tex.clone().unwrap();
        let selected = selection.is_some();
        let delete = self.review_button("delete", "cut", "删除选段  Delete", "cut", selected, cx);
        let keep = self.review_button("retain", "crop", "仅留选段", "keep", false, cx);
        let split = self.review_button("export", "save", "分段保存  Ctrl+S", "split", false, cx);
        let done = self.review_button("ok", "check", "完成贴图  Enter", "done", false, cx);
        let mut canvas = layer(16., 59., width - 34., height - 162.)
            .bg(tone(HOVER))
            .rounded(px(9.));
        canvas = canvas.child(
            layer(v.x - 16., v.y - 59., v.w, v.h)
                .child(img(image).size_full().object_fit(ObjectFit::Fill)),
        );
        root = root.child(canvas);
        if let Some(highlight) = selection
            .as_ref()
            .and_then(|selection| v.highlight(selection))
        {
            root = root.child(highlight);
        }
        let handle_start = v.start as f32 / len as f32 * (width - 36.);
        let handle_size = (v.end - v.start) as f32 / len as f32 * (width - 36.);
        root.child(
            row()
                .absolute()
                .left(px(14.))
                .right(px(14.))
                .top(px(8.))
                .gap(px(5.))
                .child(self.review_button("back", "back", "返回滚动  Esc", "back", false, cx))
                .child(sep())
                .child(icon("scroll", TEAL, 17.))
                .child(muted(label))
                .child(spacer())
                .child(self.review_button(
                    "zoom",
                    "search",
                    if detail {
                        "查看全图  Space"
                    } else {
                        "查看细节  Space"
                    },
                    "zoom",
                    detail,
                    cx,
                ))
                .child(sep())
                .child(
                    self.review_button("undo", "undo", "撤销  Ctrl+Z", "undo", false, cx)
                        .opacity(if state.strip.cuts.can_undo() {
                            1.
                        } else {
                            0.38
                        }),
                )
                .child(
                    self.review_button("redo", "redo", "重做  Ctrl+Y", "redo", false, cx)
                        .opacity(if state.strip.cuts.can_redo() {
                            1.
                        } else {
                            0.38
                        }),
                ),
        )
        .child(
            layer(16., 58., width - 34., height - 160.)
                .cursor(CursorStyle::Crosshair)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, e: &MouseDownEvent, _, cx| {
                        if let Some(r) = &mut s.review {
                            r.down(e.position);
                            cx.notify()
                        }
                    }),
                )
                .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                    if let Some(r) = &mut s.review
                        && let Some(v) = r.view
                    {
                        let delta = e.delta.pixel_delta(px(18.));
                        let amt = f32::from(delta.y) + f32::from(delta.x);
                        if amt != 0. {
                            r.detail = true;
                            let step = if v.start == 0
                                && s.state
                                    .as_ref()
                                    .is_some_and(|st| v.end == st.strip.cuts.len())
                            {
                                60
                            } else {
                                ((v.end - v.start) / 5).max(1)
                            };
                            r.slide(if amt > 0. {
                                -(step as i32)
                            } else {
                                step as i32
                            });
                            cx.notify()
                        }
                    }
                })),
        )
        .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
            if let Some(r) = &mut s.review
                && r.anchor.is_some()
                && e.pressed_button == Some(MouseButton::Left)
            {
                r.drag(e.position);
                cx.notify()
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|s, e: &MouseUpEvent, _, cx| {
                if let Some(r) = &mut s.review
                    && r.anchor.is_some()
                {
                    r.drag(e.position);
                    r.anchor = None;
                    cx.notify()
                }
            }),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|s, _, _, cx| {
                if let Some(r) = &mut s.review {
                    r.anchor = None;
                    cx.notify()
                }
            }),
        )
        .when(detail, |d| {
            d.child(layer(17. + handle_start, height - 105., handle_size, 3.).bg(tone(TEAL)))
        })
        .child(
            row()
                .absolute()
                .left(px(19.))
                .right(px(18.))
                .bottom(px(62.))
                .h(px(32.))
                .child(muted(info).truncate().flex_1())
                .when(selected, |d| {
                    d.child(self.review_button(
                        "clear",
                        "close",
                        "清除选择  Esc",
                        "reset",
                        false,
                        cx,
                    ))
                }),
        )
        .child(
            row()
                .absolute()
                .left(px(16.))
                .right(px(16.))
                .bottom(px(15.))
                .gap(px(5.))
                .child(delete.opacity(if selected { 1. } else { 0.6 }))
                .child(keep.opacity(if selected { 1. } else { 0.6 }))
                .child(spacer())
                .child(split)
                .child(done),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::View;
    use gpui::{point, px};
    #[test]
    fn preview_edges_map_to_exact_exclusive_end() {
        for right in [false, true] {
            for detail in [false, true] {
                let v = View::new((850., 572.), right, 16000, 990, detail, 15012);
                assert_eq!(
                    v.hit(point(px(v.x + v.w), px(v.y + v.h)), true),
                    Some(v.end)
                );
                assert_eq!(v.hit(point(px(v.x), px(v.y)), false), Some(v.start));
                assert!(v.hit(point(px(v.x - 1.), px(v.y)), false).is_none());
            }
        }
    }
}
