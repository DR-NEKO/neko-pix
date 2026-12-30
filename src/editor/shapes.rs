//! The selection workspace lives inside the frozen screenshot. The original
//! editor and its undo stack survive Escape, OCR round-trips and mask edits.
use super::*;
use crate::cutout::{Matte, Op, Selection, Shape, Step};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    #[default]
    Lasso,
    Polygon,
    Window,
    Box,
}
#[derive(Default)]
pub(super) struct Pad {
    steps: Vec<Step>,
    redo: Vec<Step>,
    mode: Mode,
    op: Op,
    gesture: Op,
    path: Vec<Pos>,
    mask: Option<Matte>,
    outline: Option<Arc<RenderImage>>,
    note: String,
    bottom: bool,
}
impl Pad {
    fn release(&mut self, cx: &mut App) {
        if let Some(img) = self.outline.take() {
            cx.drop_image(img, None)
        }
    }
    fn refresh(&mut self, area: Rect, cx: &mut App) {
        self.release(cx);
        self.mask = None;
        self.note.clear();
        match Matte::build(&self.steps, area) {
            Ok(Some(mask)) => {
                self.outline = Some(texture(mask.outline()));
                self.mask = Some(mask);
            }
            Ok(None) if !self.steps.is_empty() => self.note = "选区为空，请再添加一块或撤销".into(),
            Err(e) => self.note = e.to_string(),
            _ => {}
        }
    }
    fn commit(&mut self, shape: Shape, area: Rect, cx: &mut App) {
        self.path.clear();
        if self.steps.len() >= 128 {
            self.note = "已添加 128 块，请先应用或撤销".into();
            return;
        }
        if self.gesture == Op::Remove && self.mask.is_none() {
            self.note = "先选取内容，再从选区减去".into();
            return;
        }
        if shape.bounds().and_then(|r| r.intersect(area)).is_none() {
            self.note = "请重新勾勒完整轮廓".into();
            return;
        }
        self.steps.push(Step {
            op: self.gesture,
            shape,
        });
        self.redo.clear();
        self.refresh(area, cx);
        if self.op == Op::New {
            self.op = Op::Add
        }
    }
    fn finish(&mut self, area: Rect, cx: &mut App) {
        if self.path.len() < 3 {
            self.note = "至少需要三个顶点".into();
            return;
        }
        let points = std::mem::take(&mut self.path);
        self.commit(Shape::Path(points.into()), area, cx);
    }
    fn down(&mut self, p: Pos, e: &MouseDownEvent, area: Rect, targets: &Targets, cx: &mut App) {
        self.note.clear();
        if self.path.is_empty() {
            self.gesture = if e.modifiers.control {
                Op::Remove
            } else if e.modifiers.shift {
                Op::Add
            } else {
                self.op
            };
        }
        match self.mode {
            Mode::Window => {
                if let Some(window) = Shape::window(p, &targets.windows, area) {
                    self.commit(window, area, cx)
                } else {
                    self.note = "指针下没有可见窗口，可按 R 手动框选".into()
                }
            }
            Mode::Polygon => {
                if self.path.len() >= 3
                    && (e.click_count >= 2
                        || self.path[0]
                            .0
                            .abs_diff(p.0)
                            .max(self.path[0].1.abs_diff(p.1))
                            <= 5)
                {
                    self.finish(area, cx);
                } else if self.path.last() != Some(&p) && self.path.len() < 4096 {
                    self.path.push(p);
                }
            }
            _ => self.path = vec![p],
        }
    }
    fn motion(&mut self, p: Pos) {
        if self.mode == Mode::Lasso
            && self.path.len() < 16_384
            && self
                .path
                .last()
                .is_some_and(|q| (q.0 - p.0).abs() + (q.1 - p.1).abs() >= 2)
        {
            self.path.push(p)
        }
    }
    fn up(&mut self, p: Pos, area: Rect, cx: &mut App) {
        let Some(&start) = self.path.first() else {
            return;
        };
        match self.mode {
            Mode::Box => {
                self.path.clear();
                if start.0 != p.0 && start.1 != p.1 {
                    self.commit(Shape::Box(Rect::from_points(start, p)), area, cx)
                }
            }
            Mode::Lasso => {
                self.motion(p);
                if self.path.len() < 3 {
                    self.path.clear();
                    self.note = "按住左键沿对象边缘画一圈".into()
                } else {
                    self.finish(area, cx)
                }
            }
            _ => {}
        }
    }
    fn line(&self, p: Pos, targets: &Targets, area: Rect) -> Vec<Pos> {
        let outline = |r: Rect| {
            vec![
                (r.x, r.y),
                (r.x + r.w, r.y),
                (r.x + r.w, r.y + r.h),
                (r.x, r.y + r.h),
                (r.x, r.y),
            ]
        };
        match self.mode {
            Mode::Window => Shape::window(p, &targets.windows, area)
                .and_then(|s| s.bounds())
                .map(outline)
                .unwrap_or_default(),
            Mode::Box => self
                .path
                .first()
                .map(|&a| outline(Rect::from_points(a, p)))
                .unwrap_or_default(),
            _ => {
                let mut draft = self.path.clone();
                if !draft.is_empty() {
                    draft.push(p)
                }
                draft
            }
        }
    }
}
impl Editor {
    pub(super) fn start_cut(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.close_panel(win, cx);
        self.hidden = false;
        self.tool = Tool::Move;
        self.picked = None;
        let mut pad = Pad::default();
        if let Some(old) = &self.cut {
            pad.steps = old.steps.clone();
            pad.op = Op::Add;
        } else if let Some(r) = self.selected {
            pad.steps.push(Step {
                op: Op::New,
                shape: Shape::Box(r),
            });
        }
        pad.refresh(self.area(), cx);
        self.cutting = Some(pad);
        cx.notify()
    }
    pub(super) fn release_cut(&mut self, cx: &mut App) {
        if let Some(mut pad) = self.cutting.take() {
            pad.release(cx)
        }
    }
    fn cut_action(&mut self, id: &str, win: &mut Window, cx: &mut Context<Self>) {
        let area = self.area();
        self.hover.clear();
        let Some(pad) = self.cutting.as_mut() else {
            return;
        };
        match id {
            "lasso" | "polygon" | "window" | "box" => {
                pad.path.clear();
                pad.note.clear();
                pad.mode = match id {
                    "polygon" => Mode::Polygon,
                    "window" if self.owner.is_none() => Mode::Window,
                    "box" => Mode::Box,
                    _ => Mode::Lasso,
                }
            }
            "replace" | "add" | "subtract" => {
                pad.op = match id {
                    "add" => Op::Add,
                    "subtract" => Op::Remove,
                    _ => Op::New,
                };
                if !pad.path.is_empty() {
                    pad.gesture = pad.op
                }
                pad.note.clear();
            }
            "undo" if !pad.path.is_empty() => {
                if pad.mode == Mode::Polygon {
                    pad.path.pop();
                } else {
                    pad.path.clear()
                }
            }
            "undo" | "redo" => {
                if id == "undo" {
                    if let Some(step) = pad.steps.pop() {
                        pad.redo.push(step)
                    }
                } else if let Some(step) = pad.redo.pop() {
                    pad.steps.push(step)
                }
                pad.refresh(area, cx);
                if pad.mask.is_none() {
                    pad.op = Op::New
                }
            }
            "flip" => pad.bottom = !pad.bottom,
            "rect" => {
                self.release_cut(cx);
                self.cut = None;
                self.dirty = true;
                self.notice = "已恢复矩形范围".into()
            }
            "cancel" => {
                self.release_cut(cx);
            }
            "escape" => {
                if !pad.path.is_empty() {
                    pad.path.clear();
                    pad.note.clear()
                } else {
                    self.release_cut(cx)
                }
            }
            "apply" | "copy" | "pin" => {
                if !pad.path.is_empty() {
                    if pad.mode == Mode::Polygon {
                        pad.finish(area, cx);
                        if id == "apply" || !pad.path.is_empty() {
                            cx.notify();
                            return;
                        }
                    } else {
                        return;
                    }
                }
                if let Some(matte) = pad.mask.take() {
                    let steps = std::mem::take(&mut pad.steps);
                    let r = matte.rect;
                    self.release_cut(cx);
                    self.cut = None;
                    self.change_rect(r);
                    self.cut = Some(Selection { steps, matte });
                    self.dirty = true;
                    self.notice = "透明选区　·　S 调整轮廓　·　可继续标注".into();
                    if id != "apply" {
                        self.act(id, win, cx)
                    }
                } else {
                    pad.note = "请先选择要保留的区域".into();
                }
            }
            _ => {}
        }
        cx.notify()
    }
    pub(super) fn cut_key(&mut self, k: &Keystroke, win: &mut Window, cx: &mut Context<Self>) {
        let ctrl = k.modifiers.control;
        let cmd = match k.key.as_str() {
            "z" if ctrl && k.modifiers.shift => "redo",
            "z" if ctrl => "undo",
            "y" if ctrl => "redo",
            "t" if ctrl => "pin",
            "c" if ctrl => "copy",
            "r" if ctrl => "rect",
            "escape" => "escape",
            "backspace" | "delete" => "undo",
            "enter" => "apply",
            "space" => "flip",
            "f" => "lasso",
            "p" => "polygon",
            "w" if self.owner.is_none() => "window",
            "r" => "box",
            "1" => "replace",
            "2" | "+" | "=" => "add",
            "3" | "-" => "subtract",
            _ => return,
        };
        self.cut_action(cmd, win, cx)
    }
    pub(super) fn cut_view(&self, v: View, cx: &mut Context<Self>) -> Div {
        let pad = self.cutting.as_ref().unwrap();
        let area = self.area();
        let (l, t, w, h) = v.rect(area);
        let pad_layer = |x: f32, y: f32, width: f32, height: f32| {
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(width))
                .h(px(height))
        };
        let mut surface = div()
            .absolute()
            .inset_0()
            .cursor(CursorStyle::Crosshair)
            .child(
                pad_layer(l, t, w, h).child(
                    img(self.texture.clone())
                        .size_full()
                        .object_fit(ObjectFit::Fill),
                ),
            );
        if let (Some(img_data), Some(rect)) = (&self.marked, self.selected)
            && !self.marks.is_empty()
        {
            let (x, y, rw, rh) = v.rect(rect);
            surface = surface.child(
                pad_layer(x, y, rw, rh).child(
                    img(img_data.clone())
                        .size_full()
                        .object_fit(ObjectFit::Fill),
                ),
            )
        }
        surface = surface.child(div().absolute().inset_0().bg(rgba(0x0c142839)));
        if let (Some(mask), Some(tint)) = (&pad.mask, &pad.outline) {
            let (x, y, rw, rh) = v.rect(mask.rect);
            surface = surface.child(
                pad_layer(x, y, rw, rh)
                    .child(img(tint.clone()).size_full().object_fit(ObjectFit::Fill)),
            )
        }
        let points = pad.line(self.pointer, &self.targets, area);
        if points.len() >= 2 {
            let color = if (if pad.path.is_empty() {
                pad.op
            } else {
                pad.gesture
            }) == Op::Remove
            {
                0xff805e
            } else {
                0x30f0cd
            };
            let path = canvas(
                move |_, _, _| (),
                move |_, (), win, _| {
                    for (width, stroke) in [(3.4, 0x182832), (1.65, color)] {
                        let mut path = PathBuilder::stroke(px(width));
                        for (i, &point_xy) in points.iter().enumerate() {
                            let (x, y) = v.pos(point_xy);
                            if i == 0 {
                                path.move_to(point(px(x), px(y)))
                            } else {
                                path.line_to(point(px(x), px(y)))
                            }
                        }
                        if let Ok(line) = path.build() {
                            win.paint_path(line, rgb(stroke))
                        }
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full();
            surface = surface.child(path)
        }
        if pad.mode == Mode::Polygon {
            for (i, &p) in pad.path.iter().take(512).enumerate() {
                let (x, y) = v.pos(p);
                surface = surface.child(
                    pad_layer(x - 4., y - 4., 8., 8.)
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(0x0b403a))
                        .bg(rgb(if i == 0 { 0x34f9ca } else { WHITE })),
                )
            }
        }
        let mut root = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(0x1d2733))
            .font_family(crate::ui::font(cx))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(
                surface
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                            let p = area.restrict(v.to_source(e.position));
                            s.pointer = p;
                            if let Some(pad) = &mut s.cutting {
                                pad.down(p, e, area, &s.targets, cx);
                                cx.notify()
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                        let p = area.restrict(v.to_source(e.position));
                        s.pointer = p;
                        if let Some(pad) = &mut s.cutting {
                            pad.motion(p);
                            if !pad.path.is_empty() || pad.mode == Mode::Window {
                                cx.notify()
                            }
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseUpEvent, _, cx| {
                            let p = area.restrict(v.to_source(e.position));
                            s.pointer = p;
                            if let Some(pad) = &mut s.cutting {
                                pad.up(p, area, cx);
                                cx.notify()
                            }
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|s, _, w, cx| s.cut_action("undo", w, cx)),
                    ),
            );
        if !pad.path.is_empty() && pad.mode != Mode::Polygon {
            return root;
        }
        let small = v.w < 497.;
        let btn = |id: &'static str, icon: &'static str, label: &'static str, on: bool| {
            let key = match id {
                "lasso" => "F",
                "polygon" => "P",
                "window" => "W",
                "box" => "R",
                "replace" => "1",
                "add" => "2",
                "subtract" => "3",
                "rect" => "Ctrl+R",
                "undo" => "Ctrl+Z",
                "redo" => "Ctrl+Y",
                "cancel" => "Esc",
                _ => "",
            };
            action(id, icon, "", on)
                .w(px(34.))
                .px_0()
                .on_hover(self.hint(label, key, cx))
                .on_click(cx.listener(move |s, _, w, cx| s.cut_action(id, w, cx)))
        };
        let mut modes = row().gap(px(2.));
        for (mode, id, icon, name) in [
            (Mode::Lasso, "lasso", "lasso", "套索"),
            (Mode::Polygon, "polygon", "polyline", "折线"),
            (Mode::Window, "window", "layers", "窗口"),
            (Mode::Box, "box", "rect", "矩形"),
        ] {
            if mode != Mode::Window || self.owner.is_none() {
                modes = modes.child(btn(id, icon, name, pad.mode == mode));
            }
        }
        let operations = row()
            .gap(px(2.))
            .child(btn("replace", "capture", "新建", pad.op == Op::New))
            .child(btn("add", "plus", "添加", pad.op == Op::Add))
            .child(btn("subtract", "minus", "减去", pad.op == Op::Remove))
            .child(sep())
            .child(btn("undo", "undo", "撤销", false))
            .child(btn("redo", "redo", "重做", false))
            .when(self.cut.is_some(), |d| {
                d.child(btn("rect", "reset", "还原", false))
            })
            .child(sep())
            .child(btn("cancel", "close", "取消", false))
            .child(
                action("ok", "check", "", true)
                    .on_hover(self.hint(
                        if pad.mode == Mode::Polygon && !pad.path.is_empty() {
                            "闭合"
                        } else {
                            "完成"
                        },
                        "Enter",
                        cx,
                    ))
                    .on_click(cx.listener(|s, _, w, cx| s.cut_action("apply", w, cx))),
            );
        let bar = if small {
            panel().flex_col().child(modes).child(operations)
        } else {
            panel().child(modes).child(sep()).child(operations)
        };
        let dock = row()
            .absolute()
            .left_0()
            .w_full()
            .justify_center()
            .when(pad.bottom, |d| d.bottom(px(18.)))
            .when(!pad.bottom, |d| d.top(px(18.)))
            .child(bar.occlude());
        let help = if let Some((title, key)) = &self.hover.state {
            format!("{title}  {key}")
        } else if !pad.note.is_empty() {
            pad.note.clone()
        } else if let Some(m) = &pad.mask {
            format!("{} × {}", m.rect.w, m.rect.h)
        } else {
            return root.child(dock);
        };
        root = root.child(dock).child(
            row()
                .absolute()
                .left_0()
                .w_full()
                .justify_center()
                .when(pad.bottom, |d| d.top(px(16.)))
                .when(!pad.bottom, |d| d.bottom(px(16.)))
                .child(
                    row()
                        .text_size(px(12.))
                        .bg(rgba(0x122030ee))
                        .text_color(rgb(WHITE))
                        .rounded(px(8.))
                        .px_3()
                        .py_2()
                        .child(help),
                ),
        );
        root
    }
}
