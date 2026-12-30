use super::*;
use crate::document::Rect;

impl Editor {
    fn start_entry(
        &mut self,
        index: Option<usize>,
        pos: Pos,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let label = index
            .and_then(|i| self.marks.get(i))
            .map(|m| m.text.clone())
            .unwrap_or_default();
        let at = index
            .and_then(|i| self.marks.bounds(i))
            .map(|b| (b.x, b.y))
            .unwrap_or(pos);
        let input = cx.new(|cx| TextInput::multiline(label, 5, cx));
        // A bubbling mouse-down would otherwise immediately refocus the canvas.
        win.prevent_default();
        input.update(cx, |i, cx| i.focus(win, cx));
        self.entry = Some(Entry { at, index, input });
        cx.notify()
    }
    pub(super) fn commit_text(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        // A button or canvas click can arrive before the XIM reset. Let the
        // input method finish first, without consuming the annotation.
        if self
            .entry
            .as_ref()
            .is_some_and(|entry| entry.input.read(cx).is_composing())
        {
            return;
        }
        if let Some(entry) = self.entry.take() {
            let text = entry.input.read(cx).text();
            if !text.trim().is_empty() {
                self.marks.set_text(entry.index, entry.at, text, self.style);
                self.picked = entry.index;
                self.dirty = true;
            }
            self.focus.focus(win, cx);
            cx.notify();
        }
    }
    pub(super) fn style_changed(&mut self, cx: &mut Context<Self>) {
        // Picking a stamp, mask or old object must not change the pen's
        // default color or make the next arrow semi-transparent.
        let tool = self.active_tool();
        if tool != Tool::Move && tool != Tool::Stamp {
            self.styles.insert(tool, self.style);
            if !self.spec.private {
                cx.set_global(LastStyles(self.styles.clone()));
            }
        }
        if let Some(index) = self.picked {
            self.marks.restyle(index, self.style);
            self.dirty = true;
        }
        cx.notify()
    }
    fn pick(&mut self, i: usize) {
        if let Some(m) = self.marks.get(i) {
            self.style = m.style;
            self.picked = Some(i);
            self.tool = Tool::Move;
        }
    }
    fn tolerance(&self) -> i32 {
        (5. / self.scale).ceil() as i32
    }
    fn object_handle(&self, p: Pos) -> Option<usize> {
        self.marks.handles(self.picked?).iter().position(|(x, y)| {
            let d = self.tolerance() + 1;
            (p.0 - x).abs() <= d && (p.1 - y).abs() <= d
        })
    }
    fn edge_gap(&self) -> i32 {
        // The resize band survives hidden handles. Large visible handles
        // also need their outside half to remain clickable on HiDPI.
        ((f32::from(self.handle_size) * 0.5).max(6.) / self.scale).ceil() as i32
    }
    pub(super) fn candidate_handle(&self) -> Option<usize> {
        if self.selected.is_some()
            || self.drag.is_some()
            || !self.resizable()
            || self.picker.is_some()
        {
            return None;
        }
        selection::candidate_edge(self.candidate(), self.pointer, self.area(), self.edge_gap())
    }
    fn area_handle(&self, p: Pos) -> Option<usize> {
        if !self.resizable() {
            return None;
        }
        let r = self.selected?;
        // Shrink the inner hit zone when drawing right up to an edge.
        let gap = if self.tool == Tool::Move || !r.contains(p) {
            self.edge_gap()
        } else {
            1
        };
        selection::handle(r, p, gap)
    }
    fn sizing(&self, i: usize, rect: Rect) -> Drag {
        let anchor = rect.anchors()[i];
        let gap = (anchor.0 - self.pointer.0, anchor.1 - self.pointer.1);
        Drag::Size(i, rect, gap)
    }
    pub(super) fn end_pan(&mut self) {
        if let Some((start, old)) = self.pan.take()
            && let Some(rect) = self.selected
        {
            let i = match self.drag {
                Some(Drag::Size(i, original, _)) => {
                    let left = start.0 < original.anchors()[(i + 4) % 8].0;
                    let top = start.1 < original.anchors()[(i + 4) % 8].1;
                    match i {
                        3 | 7 => {
                            if left {
                                7
                            } else {
                                3
                            }
                        }
                        1 | 5 => {
                            if top {
                                1
                            } else {
                                5
                            }
                        }
                        _ => {
                            if top {
                                if left { 0 } else { 2 }
                            } else if left {
                                6
                            } else {
                                4
                            }
                        }
                    }
                }
                Some(Drag::Select(_)) => {
                    let left = start.0 < old.x + old.w / 2;
                    let top = start.1 < old.y + old.h / 2;
                    if top {
                        if left { 0 } else { 2 }
                    } else if left {
                        6
                    } else {
                        4
                    }
                }
                _ => return,
            };
            self.drag = Some(self.sizing(i, rect));
        }
    }
    pub(super) fn cursor(&self) -> CursorStyle {
        if self.picker.is_some() {
            return CursorStyle::Crosshair;
        }
        if self.pan.is_some() {
            return CursorStyle::ClosedHand;
        }
        let resize = |i: usize| {
            [
                CursorStyle::ResizeUpLeftDownRight,
                CursorStyle::ResizeUpDown,
                CursorStyle::ResizeUpRightDownLeft,
                CursorStyle::ResizeLeftRight,
            ][i % 4]
        };
        if self.drag.is_some() {
            return match self.drag {
                Some(Drag::Size(i, ..)) => resize(i),
                Some(Drag::Move(..) | Drag::Object { .. }) => CursorStyle::ClosedHand,
                _ => CursorStyle::Crosshair,
            };
        }
        let Some(r) = self.selected else {
            return self
                .candidate_handle()
                .map_or(CursorStyle::Crosshair, resize);
        };
        let p = self.pointer;
        if self.picked.is_some() && self.object_handle((p.0 - r.x, p.1 - r.y)).is_some() {
            return CursorStyle::OpenHand;
        }
        if let Some(i) = self.area_handle(p) {
            return resize(i);
        }
        if r.contains(p) {
            if self.tool == Tool::Text {
                return CursorStyle::IBeam;
            }
            if self.tool == Tool::Move {
                return CursorStyle::OpenHand;
            }
        }
        CursorStyle::Crosshair
    }

    pub(super) fn down(&mut self, e: &MouseDownEvent, win: &mut Window, cx: &mut Context<Self>) {
        self.interactive = true;
        self.format_shift = false;
        if self.entry.is_some() {
            self.commit_text(win, cx);
            return;
        }
        if self.panel.is_some() {
            self.close_panel(win, cx);
            return;
        }
        self.notice.clear();
        self.hover.clear();
        let p = self.view(win).to_source(e.position);
        if let Some(picker) = self.picker {
            // A click with a stationary mouse confirms the pixel shown in
            // the lens, including any arrow-key corrections.
            if self.nudge_origin.take() != Some(p) {
                self.pointer = p;
            }
            self.confirm_picker(picker, win, cx);
            return;
        }
        self.update_candidate_pointer(p);
        self.before_drag = self.selected;
        self.before_candidate = self.selected.is_none().then(|| self.candidate());
        self.on_release = None;
        self.pan = None;
        if let Some(i) = self.candidate_handle() {
            let r = self.candidate();
            self.change_rect(r);
            self.drag = Some(self.sizing(i, r));
            cx.notify();
            return;
        }
        if let Some(r) = self.selected {
            let local = (p.0 - r.x, p.1 - r.y);
            if self.marks.drawing_polyline() {
                if e.click_count >= 2 || !r.contains(p) {
                    self.marks.finish_polyline()
                } else {
                    self.marks.vertex(self.draw_pos(e.modifiers.shift));
                }
                self.dirty = true;
                cx.notify();
                return;
            }
            if let Some(index) = self.picked
                && let Some(handle) = self.object_handle(local)
            {
                self.marks.edit();
                self.drag = Some(Drag::Object {
                    index,
                    anchor: local,
                    handle: Some(handle),
                });
                cx.notify();
                return;
            }
            if let Some(i) = self.area_handle(p) {
                self.drag = Some(self.sizing(i, r));
                self.picked = None;
                cx.notify();
                return;
            }
            if r.contains(p) {
                if self.tool == Tool::Move || e.modifiers.control {
                    if let Some(index) = self.marks.hit(local, self.tolerance()) {
                        self.pick(index);
                        if e.click_count >= 2 && self.active_tool() == Tool::Text {
                            self.start_entry(Some(index), local, win, cx);
                            return;
                        }
                        self.marks.edit();
                        self.drag = Some(Drag::Object {
                            index,
                            anchor: local,
                            handle: None,
                        });
                        cx.notify();
                        return;
                    }
                    if e.click_count >= 2 {
                        let op = if self.recording.is_some() {
                            "confirm-record"
                        } else {
                            cx.global::<Prefs>().double_click.command()
                        };
                        self.act(op, win, cx);
                        return;
                    }
                    self.picked = None;
                    if self.resizable() {
                        self.drag = Some(Drag::Move(p, r))
                    }
                } else if self.tool == Tool::Text {
                    let old = self
                        .marks
                        .hit(local, 1)
                        .filter(|i| self.marks.get(*i).is_some_and(|m| m.tool == Tool::Text));
                    if let Some(i) = old {
                        self.pick(i);
                    }
                    self.start_entry(old, local, win, cx);
                } else if self.tool == Tool::Eraser {
                    self.drag = Some(Drag::Erase);
                    self.marks.edit();
                    self.dirty |= self.marks.erase(local, self.tolerance());
                } else {
                    self.marks.start(self.tool, local, self.style);
                    if self.tool == Tool::Polyline {
                        self.marks.vertex(local);
                    } else {
                        self.drag = Some(Drag::Draw);
                    }
                    self.dirty = true
                }
                cx.notify();
                return;
            }
            if !self.resizable() {
                return;
            }
            if !self.marks.is_empty() && !self.crop {
                self.notice = "有标注时请拖动选区边缘调整范围".into();
                cx.notify();
                return;
            }
        }
        self.picked = None;
        self.tool = Tool::Move;
        self.drag = Some(Drag::Select(selection::boundary(p, self.area())));
        self.hidden = true;
        cx.notify();
    }

    fn update_candidate_pointer(&mut self, p: Pos) {
        if self.selected.is_none() && self.drag.is_none() {
            let old = self.candidate();
            // Hold the window just across its border. Otherwise the
            // exclusive right/bottom pixel would switch windows on press.
            self.edge_candidate = (!old.contains(p)
                && selection::handle(old, p, self.edge_gap()).is_some())
            .then_some(old);
        }
        self.pointer = p;
    }
    pub(super) fn track(&mut self, e: &MouseMoveEvent, win: &mut Window, cx: &mut Context<Self>) {
        let old = self.cursor();
        if self.preview.is_some() && self.pointer != self.view(win).to_source(e.position) {
            self.interactive = true;
            cx.notify();
        }
        if self.picker.is_some() {
            let at = self.view(win).to_source(e.position);
            if self.nudge_origin == Some(at) {
                return;
            }
            self.nudge_origin = None;
            if at != self.pointer {
                self.pointer = at;
                cx.notify();
            }
            return;
        }
        let was_magnified = self.magnify;
        let previous = self.selected.is_none().then(|| self.candidate());
        self.update_candidate_pointer(self.view(win).to_source(e.position));
        self.magnify = self.picker.is_some() || e.modifiers.alt;
        if self.selected.is_none() {
            self.targets.moved(self.pointer);
            if self.targets.scope == Scope::Content
                && self.targets.cycle.is_empty()
                && self.drag.is_none()
            {
                self.targets
                    .inspect(self.pointer, &self.base, &cx.global::<Core>().desktop, 0)
            }
        }
        self.move_drag(e.modifiers.shift, e.modifiers.alt);
        if self.drag.is_some()
            || self.magnify
            || was_magnified
            || self.preview_lens()
            || previous.is_some_and(|r| r != self.candidate())
            || self.dirty
            || old != self.cursor()
        {
            cx.notify()
        }
    }

    fn draw_pos(&self, shift: bool) -> Pos {
        let p = self.relative(self.pointer);
        if !shift {
            return p;
        }
        let Some(start) = self.marks.origin() else {
            return p;
        };
        let area = self.local_area();
        let pos = match self.tool {
            Tool::Line | Tool::Polyline | Tool::Arrow | Tool::Highlight => {
                selection::align(start, p)
            }
            Tool::Rect | Tool::Ellipse | Tool::Spot | Tool::Loupe => {
                let size = (start.0 - p.0).abs().max((start.1 - p.1).abs());
                let (sx, sy) = (
                    if p.0 < start.0 { -1 } else { 1 },
                    if p.1 < start.1 { -1 } else { 1 },
                );
                let size = size
                    .min(if sx < 0 {
                        start.0
                    } else {
                        area.w - 1 - start.0
                    })
                    .min(if sy < 0 {
                        start.1
                    } else {
                        area.h - 1 - start.1
                    });
                (start.0 + sx * size, start.1 + sy * size)
            }
            _ => p,
        };
        (pos.0.clamp(0, area.w - 1), pos.1.clamp(0, area.h - 1))
    }
    pub(super) fn move_drag(&mut self, shift: bool, alt: bool) {
        let area = self.area();
        let p = area.restrict(self.pointer);
        if let Some((start, r)) = self.pan {
            let (x, y) = selection::offset(start, p, shift);
            self.change_rect(r.offset(x, y, area));
            return;
        }
        match self.drag {
            Some(Drag::Select(start)) => {
                if (p.0 - start.0).abs() > 2 || (p.1 - start.1).abs() > 2 {
                    self.change_rect(selection::constrained(
                        start,
                        selection::boundary(p, area),
                        area,
                        self.ratio.or(shift.then_some((1, 1))),
                    ));
                }
            }
            Some(Drag::Size(i, r, gap)) => {
                let q = area.restrict((p.0 + gap.0, p.1 + gap.1));
                let point = (
                    if p.0 == 0 || p.0 >= area.w - 1 {
                        selection::boundary(p, area).0
                    } else {
                        q.0
                    },
                    if p.1 == 0 || p.1 >= area.h - 1 {
                        selection::boundary(p, area).1
                    } else {
                        q.1
                    },
                );
                let ratio = self.ratio.or(shift.then_some((1, 1)));
                self.change_rect(if alt {
                    selection::centered(r, i, point, area, ratio)
                } else {
                    selection::resize(r, i, point, area, ratio)
                });
            }
            Some(Drag::Move(start, r)) => {
                let (x, y) = selection::offset(start, p, shift);
                self.change_rect(r.offset(x, y, area))
            }
            Some(Drag::Object {
                index,
                anchor,
                handle,
            }) => {
                self.marks
                    .transform(index, anchor, self.relative(p), handle, self.local_area());
                self.dirty = true;
            }
            Some(Drag::Erase) => {
                if self.selected.is_some_and(|r| r.contains(p)) {
                    self.dirty |= self.marks.erase(self.relative(p), self.tolerance());
                }
            }
            Some(Drag::Draw) | None if self.drag.is_some() || self.marks.drawing_polyline() => {
                self.marks.update(self.draw_pos(shift));
                self.dirty = true
            }
            _ => {}
        }
    }
    pub(super) fn up(&mut self, e: &MouseUpEvent, win: &mut Window, cx: &mut Context<Self>) {
        self.pointer = self.view(win).to_source(e.position);
        if !matches!(self.drag, Some(Drag::Erase)) {
            self.move_drag(e.modifiers.shift, e.modifiers.alt)
        }
        self.end_pan();
        if let Some(drag) = self.drag.take() {
            match drag {
                Drag::Select(start)
                    if self.selected.is_none()
                        || ((start.0 - self.pointer.0).abs() <= 2
                            && (start.1 - self.pointer.1).abs() <= 2) =>
                {
                    if self.owner.is_none() {
                        self.change_rect(self.candidate())
                    }
                }
                Drag::Draw => {
                    self.marks.finish(self.draw_pos(e.modifiers.shift));
                    self.dirty = true
                }
                Drag::Object { .. } | Drag::Erase => self.marks.commit(),
                _ => {}
            }
            self.hidden = false;
            cx.notify();
            if let Some(action) = self.on_release.take() {
                self.act(action, win, cx);
            }
        }
    }
    pub(super) fn scroll(&mut self, e: &ScrollEvent, win: &mut Window, cx: &mut Context<Self>) {
        if !self.load_desktop(win, cx) {
            return;
        }
        self.interactive = true;
        self.format_shift = false;
        let dy = f32::from(e.delta.pixel_delta(px(18.)).y);
        if dy.abs() < 0.1 || self.drag.is_some() || self.panel.is_some() || self.entry.is_some() {
            return;
        }
        let step = if dy > 0. { 1 } else { -1 };
        if self.magnify || e.modifiers.alt {
            // Wheel down follows the same order as Tab.
            self.format = self.format.step(-step);
        } else if self.selected.is_none() {
            self.edge_candidate = None;
            self.targets
                .inspect(self.pointer, &self.base, &cx.global::<Core>().desktop, step)
        } else if self.active_tool() != Tool::Move {
            if self.active_tool() == Tool::Text {
                self.style.size = (self.style.size as i32 + 2 * step).clamp(8, 320) as u32;
            } else {
                self.style.width = (self.style.width as i32 + step).clamp(1, 40) as u32;
            }
            self.style_changed(cx)
        } else if self.resizable()
            && let Some(r) = self.selected
            && r.contains(self.pointer)
        {
            self.change_rect(selection::wheel(r, step > 0, self.area(), self.ratio))
        }
        cx.notify();
    }
    fn confirm_picker(&mut self, picker: Picker, win: &mut Window, cx: &mut Context<Self>) {
        if !self.load_desktop(win, cx) {
            return;
        }
        match picker {
            Picker::Ink(ink) => self.sample_ink(ink, cx),
            Picker::Clipboard => {
                if !self.area().contains(self.pointer) {
                    self.notice = "请在图片内取色".into();
                } else if let Err(e) = copy_text(self.value(), cx) {
                    self.notice = format!("复制色值失败  {e}");
                } else if self.selected.is_some() {
                    // Keep in-progress crops and annotations. Never add a
                    // screenshot to history for a clipboard-only operation.
                    self.picker = None;
                    self.magnify = false;
                    self.notice = format!("已复制  {}", self.value());
                } else {
                    win.remove_window();
                    return;
                }
                cx.notify();
            }
        }
    }
    pub(super) fn back(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.format_shift = false;
        if self.spec.pick_color {
            win.remove_window();
            return;
        }
        if self.picker.take().is_some() {
            self.magnify = false;
        } else if self.panel.is_some() {
            self.close_panel(win, cx)
        } else if self.entry.is_some() {
            self.entry = None;
            self.focus.focus(win, cx)
        } else if self.marks.drawing_polyline() {
            self.marks.finish_polyline();
            self.dirty = true;
        } else if self.drag.is_some() {
            self.cancel_drag()
        } else if self.picked.take().is_some() || self.tool != Tool::Move {
            self.tool = Tool::Move;
        } else if self.selected.is_some() && self.owner.is_none() && self.marks.is_empty() {
            self.selected = None;
            self.cut = None;
            self.dirty = true;
        } else {
            win.remove_window()
        }
        cx.notify()
    }
    fn cancel_drag(&mut self) {
        self.on_release = None;
        self.marks.cancel();
        self.pan = None;
        if matches!(
            self.drag.take(),
            Some(Drag::Move(..) | Drag::Size(..) | Drag::Select(..))
        ) {
            if let Some(r) = self.before_drag {
                self.change_rect(r);
            } else if self.owner.is_none() && self.marks.is_empty() {
                // The pointer may now be over a different window. Keep the
                // original candidate until the next actual pointer move.
                self.selected = None;
                self.edge_candidate = self.before_candidate;
            }
        }
        self.dirty = true;
        self.hidden = false;
    }
    pub(super) fn act(&mut self, name: &str, win: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, rect)) = &self.partial
            && self.selected.is_none()
            && self.candidate() == *rect
            && matches!(name, "copy" | "pin" | "pin-copy")
            && self.spec.plan.is_none()
            && !self.spec.joining
            && !cx.global::<Prefs>().autosave
            && self.recording.is_none()
        {
            let image = self.base.clone();
            if let Err(e) = self.deliver(name, *rect, Some(image), win, cx) {
                self.notice = e.to_string();
                cx.notify();
            }
            return;
        }
        // The first frame can contain a cropped window. A fast C should
        // sample that frozen buffer without fetching the full desktop or
        // changing the most recent screenshot region.
        if name == "color" && self.selected.is_none() && self.recording.is_none() {
            let value = if let Some((_, region)) = &self.partial
                && region.contains(self.pointer)
            {
                let (x, y) = self.pointer;
                let [r, g, b, _] = self.base[((x - region.x) as u32, (y - region.y) as u32)].0;
                self.format.value([r, g, b], self.pointer, &self.template)
            } else if self.load_desktop(win, cx) {
                self.value()
            } else {
                return;
            };
            if let Err(e) = copy_text(value, cx) {
                self.notice = format!("复制色值失败  {e}");
                cx.notify();
            } else {
                win.remove_window();
            }
            return;
        }
        if name != "close" && !self.load_desktop(win, cx) {
            return;
        }
        self.commit_text(win, cx);
        if self.entry.is_some() {
            return;
        }
        self.hover.clear();
        self.notice.clear();
        if name == "pick-color" && self.recording.is_none() {
            self.close_panel(win, cx);
            self.format = cx.global::<Prefs>().color_pair()[0];
            self.picker = Some(Picker::Clipboard);
            self.nudge_origin = None;
            self.pointer = self.view(win).to_source(win.mouse_position());
            self.edge_candidate = None;
            self.magnify = true;
            cx.notify();
            return;
        }
        if name == "color"
            && matches!(
                self.active_tool(),
                Tool::Rect
                    | Tool::Ellipse
                    | Tool::Line
                    | Tool::Polyline
                    | Tool::Pen
                    | Tool::Arrow
                    | Tool::Mask
                    | Tool::Text
                    | Tool::Number
                    | Tool::Highlight
            )
        {
            self.sample_ink(Ink::Primary, cx);
            return;
        }
        let sel = self.selected.unwrap_or_else(|| self.candidate());
        if self.recording.is_some() && !matches!(name, "size" | "move") {
            if !matches!(
                name,
                "copy" | "video" | "video-options" | "confirm-record" | "close"
            ) {
                return;
            }
            if name != "close" && (sel.w < 16 || sel.h < 16) {
                self.notice = "请框选至少 16 × 16 像素".into();
                cx.notify();
                return;
            }
            let mut request = self.recording.take().unwrap();
            if name != "close" {
                request.area = Some(sel)
            }
            win.remove_window();
            cx.spawn(async move |_, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(95))
                    .await;
                cx.update(|cx| crate::media::request(request, false, cx))
            })
            .detach();
            return;
        }
        if self.marks.drawing_polyline() {
            self.marks.finish_polyline();
            self.dirty = true
        }
        if let Some(&(tool, _, _, _)) = TOOLS.iter().find(|(_, id, _, _)| name == *id) {
            if self.selected.is_none() {
                self.change_rect(sel);
            }
            self.picked = None;
            self.close_panel(win, cx);
            self.tool = tool;
            if tool == Tool::Text {
                cx.background_executor()
                    .spawn(async {
                        let _ = crate::annotations::font_families();
                    })
                    .detach();
            }
            self.style = self.styles.get(&tool).copied().unwrap_or_else(|| {
                if tool == Tool::Mask {
                    Style::new([25, 33, 44, 255], 3)
                } else {
                    Style::default()
                }
            });
            self.hidden = false;
            cx.notify();
            return;
        }
        if self.cut.is_some()
            && matches!(
                name,
                "refresh" | "size" | "crop" | "scroll" | "horizontal" | "video" | "video-options"
            )
        {
            self.close_panel(win, cx);
            self.notice = "自由选区已锁定范围，按 S 重新编辑或还原矩形".into();
            cx.notify();
            return;
        }
        match name {
            "beauty" => {
                if self.selected.is_none() {
                    self.change_rect(sel)
                }
                self.decorate(win, cx);
                return;
            }
            "cutout" => {
                self.start_cut(win, cx);
                return;
            }
            "return-paste" => {
                self.close_panel(win, cx);
                if self.owner.is_some()
                    || self.spec.joining
                    || self.spec.plan.is_some()
                    || self.targets.paste.is_none()
                {
                    self.notice = "没有可确认的原窗口，本次只复制".into();
                } else {
                    self.returning = !self.returning;
                    self.notice.clear();
                }
                cx.notify();
                return;
            }
            "more" => {
                self.panel = if self.panel == Some(Panel::More) {
                    None
                } else {
                    Some(Panel::More)
                };
                cx.notify();
                return;
            }
            "redact" => {
                if self.selected.is_none() {
                    self.change_rect(sel)
                }
                self.audit_begin(win, cx);
                return;
            }
            "quick-text" => {
                if self.selected.is_none() {
                    self.change_rect(sel)
                }
                self.close_panel(win, cx);
                self.notice = "正在本地提字，Esc 取消".into();
                let handle = win.window_handle();
                let language = cx.global::<Prefs>().ocr_lang;
                let fmt = cx.global::<Prefs>().quick_format;
                let pixels = Arc::new(self.region_image());
                self.quick_read = Some(crate::ocr::Job::start(
                    pixels,
                    language,
                    crate::ocr::Layout::Block,
                    cx,
                    move |s, result, cx| {
                        s.quick_read = None;
                        match result.and_then(|r| crate::copy_text(fmt.apply(&r.text), cx)) {
                            Ok(()) => {
                                if s.owner.is_none() && !s.spec.private {
                                    cx.global_mut::<History>().capture(
                                        &s.meta,
                                        s.cut.is_none().then_some(sel),
                                        None,
                                    );
                                }
                                cx.defer(move |cx| {
                                    let _ = handle.update(cx, |_, w, _| w.remove_window());
                                });
                            }
                            Err(e) => {
                                s.notice = e.to_string();
                                cx.notify()
                            }
                        }
                    },
                ));
                cx.notify();
                return;
            }
            "scan" => {
                if self.selected.is_none() {
                    self.change_rect(sel)
                }
                self.close_panel(win, cx);
                let frame = Arc::new(self.region_image());
                let sheet = cx.new(|cx| crate::codes_view::Sheet::new(frame, false, win, cx));
                cx.subscribe_in(&sheet, win, |s, _, _: &crate::codes_view::Closed, w, cx| {
                    s.codes = None;
                    s.focus.focus(w, cx);
                    cx.notify();
                })
                .detach();
                self.codes = Some(sheet);
                cx.notify();
                return;
            }
            "watermark" => {
                if self.selected.is_none() {
                    self.change_rect(sel)
                }
                self.watermark_sheet(win, cx);
                return;
            }
            "size" => {
                if self.selected.is_none() {
                    self.change_rect(sel)
                }
                self.size_panel(sel, win, cx);
                return;
            }
            "crop" if self.owner.is_some() => {
                self.crop = !self.crop;
                self.picked = None;
                self.tool = Tool::Move;
                if !self.crop {
                    self.change_rect(self.area())
                }
                self.close_panel(win, cx);
                cx.notify();
                return;
            }
            "private" => {
                self.spec.private = !self.spec.private;
                self.close_panel(win, cx);
                cx.notify();
                return;
            }
            "undo" | "redo" => {
                self.picked = None;
                if name == "undo" {
                    self.marks.undo()
                } else {
                    self.marks.redo()
                }
                self.dirty = true;
                cx.notify();
                return;
            }
            "duplicate" | "delete" | "edit" => {
                if let Some(i) = self.picked {
                    match name {
                        "delete" => {
                            self.marks.delete(i);
                            self.picked = None;
                        }
                        "edit" if self.active_tool() == Tool::Text => {
                            self.start_entry(Some(i), (0, 0), win, cx)
                        }
                        "duplicate" => self.picked = self.marks.duplicate(i, self.local_area()),
                        _ => {}
                    }
                    self.dirty = true;
                    cx.notify();
                }
                return;
            }
            "refresh" if self.owner.is_none() => {
                if !self.marks.is_empty() {
                    self.notice = "刷新会更换底图，请先保存或撤销标注".into();
                    cx.notify();
                    return;
                }
                let mut spec = self.spec;
                self.spec.joining = false;
                spec.initial = self.selected;
                spec.delay = 0;
                spec.repeat = false;
                spec.preset = false;
                spec.screen = false;
                win.remove_window();
                cx.spawn(async move |_, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(150))
                        .await;
                    cx.update(|cx| crate::command(crate::Command::Custom(spec), cx))
                })
                .detach();
                return;
            }
            "close" => {
                win.remove_window();
                return;
            }
            _ => {}
        }
        self.close_panel(win, cx);
        let result = self.output(name, sel, win, cx);
        if let Err(e) = result {
            self.notice = format!("{e}");
            cx.notify()
        }
    }

    pub(super) fn output(
        &mut self,
        name: &str,
        sel: Rect,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        if name == "live" {
            anyhow::ensure!(
                self.owner.is_none()
                    && self.cut.is_none()
                    && self.marks.is_empty()
                    && self.beauty.is_none(),
                "窗口贴图需要未标注的矩形屏幕选区"
            );
            pin::window_pin(&self.targets.windows, sel, self.spec.private, cx)?;
            win.remove_window();
            return Ok(());
        }
        if name == "copy"
            && let Some(plan) = self.spec.plan
        {
            crate::workflow::capture(self.document(), self.cut.is_none().then_some(sel), plan, cx)?;
            win.remove_window();
            return Ok(());
        }
        let name = if self.spec.joining && name == "copy" {
            "collage"
        } else {
            name
        };
        let needs_image = matches!(
            name,
            "print" | "save" | "save-as" | "copy" | "pin" | "pin-copy" | "ocr" | "collage"
        );
        let image = needs_image.then(|| {
            self.beauty
                .as_ref()
                .and_then(|s| s.current())
                .unwrap_or_else(|| {
                    if sel == self.area() && self.marks.is_empty() && self.cut.is_none() {
                        self.base.clone()
                    } else {
                        Arc::new(self.region_image())
                    }
                })
        });
        let autosave = needs_image
            && !matches!(name, "collage" | "print")
            && !self.spec.private
            && cx.global::<Prefs>().autosave;
        if matches!(name, "save" | "save-as") || autosave {
            let quick = name != "save-as";
            let route = crate::routes::Route::image_action(name, self.owner.is_some());
            let form = cx.new(|cx| {
                save_as::Form::new(
                    image.as_ref().unwrap().clone(),
                    quick,
                    false,
                    route,
                    win,
                    cx,
                )
            });
            let name = name.to_owned();
            cx.subscribe_in(&form, win, move |s, _, event: &save_as::Event, win, cx| {
                s.saving = None;
                s.focus.focus(win, cx);
                if let save_as::Event::Saved(path) = event {
                    cx.global_mut::<Core>().info = format!("已保存  {}", path.display());
                    if let Err(e) = s.deliver(&name, sel, image.clone(), win, cx) {
                        s.notice = format!("已存文件，后续操作失败  {e}");
                    }
                }
                cx.notify()
            })
            .detach();
            self.saving = Some(form);
            cx.notify();
            return Ok(());
        }
        self.deliver(name, sel, image, win, cx)
    }

    fn deliver(
        &mut self,
        name: &str,
        sel: Rect,
        image: Option<Arc<RgbaImage>>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let pixels = || image.as_deref().expect("image action");
        match name {
            "print" => crate::paper::preview(image.as_ref().unwrap().clone(), cx).detach(),
            "collage" => crate::collage::push(
                "截图",
                image.as_ref().unwrap().clone(),
                self.spec.private,
                cx,
            )?,
            "copy" => {
                crate::copy_image_ref(pixels(), cx)?;
                if self.returning
                    && let Some(target) = self.targets.paste.clone()
                {
                    let version = cx.global::<Core>().clipboard_version;
                    let valid = target.confirm(&cx.global::<Core>().desktop, native_id(win));
                    cx.spawn(async move |_, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(140))
                            .await;
                        cx.update(|cx| {
                            let result = if version != cx.global::<Core>().clipboard_version {
                                Err(anyhow::anyhow!("剪贴板已更新"))
                            } else if valid {
                                target.send(&cx.global::<Core>().desktop)
                            } else {
                                Err(anyhow::anyhow!("无法确认原窗口"))
                            };
                            match result {
                                Ok(()) => crate::workflow::done(
                                    format!("已复制并向 {} 请求粘贴", target.name()),
                                    cx,
                                ),
                                Err(e) => {
                                    crate::workflow::done(format!("已复制 · {e}，未粘回"), cx)
                                }
                            }
                        });
                    })
                    .detach();
                }
            }
            "color" => copy_text(self.value(), cx)?,
            "position" | "origin" => {
                let (x, y) = if name == "origin" {
                    (sel.x, sel.y)
                } else {
                    self.pointer
                };
                copy_text(
                    format!(
                        "{}, {}",
                        x.clamp(0, self.area().w - 1),
                        y.clamp(0, self.area().h - 1)
                    ),
                    cx,
                )?
            }
            "swatch" => {
                let color = Format::Hex.value(self.sample(self.pointer), self.pointer, "");
                let mut card = Document::new(crate::cards::render(&color)?);
                card.meta.original = Some(color.into());
                card.meta.private = self.spec.private;
                pin::open(card, None, cx)
            }
            "save" | "save-as" => {}
            "scroll" | "horizontal" | "video" | "video-options" if self.owner.is_none() => {
                anyhow::ensure!(
                    self.marks.is_empty(),
                    "长截图和录屏将读取实时画面，请先撤销标注"
                );
                use crate::media::{self, Mode};
                let mode = match name {
                    "video" => Mode::Video,
                    "video-options" => Mode::Setup,
                    "horizontal" => Mode::Right,
                    _ => Mode::Down,
                };
                let target = self
                    .targets
                    .windows
                    .iter()
                    .find(|(_, bounds)| bounds.intersect(sel) == Some(sel))
                    .map(|&(id, _)| id);
                anyhow::ensure!(
                    self.targets.screens == cx.global::<Core>().desktop.monitors(),
                    "显示器布局已改变，请刷新底图"
                );
                media::start(sel, mode, win.scale_factor(), self.spec.private, target, cx)?
            }
            "ocr" => {
                let spec = Capture {
                    initial: Some(sel),
                    private: self.spec.private,
                    pointer: self.spec.pointer,
                    ..Default::default()
                };
                let resume = Resume {
                    doc: Document {
                        base: self.base.clone(),
                        marks: self.marks.clone(),
                        meta: self.meta.clone(),
                    },
                    targets: self.targets.clone(),
                    cut: self.cut.clone(),
                    spec,
                    owner: self.owner,
                };
                ocr_view::review(image.as_ref().unwrap().clone(), Some(resume), cx)
            }
            "pin" | "pin-copy" => {
                let doc = self.document_with_pixels(image.as_ref());
                if name == "pin-copy" || cx.global::<Prefs>().copy_pin {
                    crate::copy_image_ref(pixels(), cx)?
                }
                let pos = self.owner.is_none().then_some((sel.x, sel.y));
                pin::open(doc, pos, cx);
            }
            "ok" if self.owner.is_some() => {
                let doc = self.document();
                self.owner
                    .unwrap()
                    .update(cx, |p, w, cx| p.replace(doc, w, cx))?;
            }
            _ => return Ok(()),
        }
        if self.owner.is_none() && !self.spec.private {
            cx.global_mut::<History>()
                .capture(&self.meta, self.cut.is_none().then_some(sel), image)
        }
        win.remove_window();
        Ok(())
    }
    pub(super) fn key(&mut self, e: &KeyDownEvent, win: &mut Window, cx: &mut Context<Self>) {
        self.interactive = true;
        if self.saving.is_some() || self.codes.is_some() {
            return;
        }
        let k = &e.keystroke;
        if k.key != "shift" {
            self.format_shift = false;
        }
        if cx.has_active_drag() {
            if k.key == "escape" {
                cx.stop_active_drag(win);
                self.hover.clear();
                cx.notify();
            }
            return;
        }
        if self.beauty.is_some() {
            self.beauty_key(k, win, cx);
            return;
        }
        if self.cutting.is_some() {
            self.cut_key(k, win, cx);
            return;
        }
        if self.audit.is_some() {
            self.audit_key(k, cx);
            return;
        }
        let key = k.key.as_str();
        if self.quick_read.is_some() {
            if key == "escape" {
                self.quick_read = None;
                self.notice.clear();
                cx.notify();
            }
            return;
        }
        let (ctrl, shift, alt) = (k.modifiers.control, k.modifiers.shift, k.modifiers.alt);
        if let Some(entry) = &self.entry {
            if entry.input.read(cx).is_composing() {
                return;
            }
            match key {
                "enter" if shift => entry.input.update(cx, |i, cx| i.newline(win, cx)),
                "enter" => self.commit_text(win, cx),
                "escape" => self.back(win, cx),
                _ => {}
            }
            return;
        }
        if let Some(picker) = self.picker {
            match key {
                "escape" => self.back(win, cx),
                "enter" | "c" if !alt && (!ctrl || matches!(picker, Picker::Clipboard)) => {
                    self.confirm_picker(picker, win, cx)
                }
                _ if !alt && !ctrl && matches!(picker, Picker::Clipboard) => {
                    if let Ok(digit @ 0..=9) = key.parse::<usize>() {
                        self.format = crate::color::FORMATS[(digit + 9) % 10];
                        cx.notify();
                    }
                }
                _ => {}
            }
            if !matches!(key, "left" | "right" | "up" | "down" | "tab") {
                return;
            }
        }
        if matches!(
            self.panel,
            Some(Panel::Font | Panel::Ink(_) | Panel::Metric(_))
        ) {
            return self.style_key(k, win, cx);
        }
        if self.panel == Some(Panel::Stamp) {
            return self.watermark_key(k, win, cx);
        }
        if self.panel == Some(Panel::Size) {
            if self.fields.composing(cx) {
                return;
            }
            match key {
                "tab" => self.fields.advance(shift, win, cx),
                "escape" => self.close_panel(win, cx),
                "enter" => self.apply_size(false, win, cx),
                _ => {}
            }
            return;
        }
        if key == "escape" && self.panel.is_some() {
            self.close_panel(win, cx);
            return;
        }
        if e.is_held
            && !matches!(
                key,
                "left" | "right" | "up" | "down" | "backspace" | "delete"
            )
            && !(ctrl && matches!(key, "z" | "y"))
        {
            return;
        }
        if self.drag.is_some() {
            if key == "escape" {
                self.cancel_drag();
                cx.notify()
            } else if key == "space"
                && self.pan.is_none()
                && matches!(self.drag, Some(Drag::Select(..) | Drag::Size(..)))
                && let Some(r) = self.selected
            {
                self.pan = Some((self.pointer, r));
                cx.notify();
            } else if self.recording.is_none()
                && self.spec.plan.is_none()
                && !self.spec.joining
                && matches!(
                    self.drag,
                    Some(Drag::Select(..) | Drag::Size(..) | Drag::Move(..))
                )
                && let Some(action @ ("copy" | "pin" | "pin-copy")) =
                    crate::shortcuts::Scope::Editor.dispatch(k, cx.global::<Prefs>())
            {
                // Honor the final pointer position, including a last motion
                // coalesced into ButtonRelease. Esc/right-click cancels both.
                self.on_release = Some(action);
            }
            return;
        }
        if self.marks.drawing_polyline() {
            match key {
                "escape" => self.marks.cancel(),
                "enter" => self.marks.finish_polyline(),
                "backspace" | "delete" => self.marks.previous_vertex(),
                _ => return,
            }
            self.dirty = true;
            cx.notify();
            return;
        }
        if key == "escape" && self.picked.take().is_some() {
            cx.notify();
            return;
        }
        if let Some(id) = crate::shortcuts::Scope::Editor.dispatch(k, cx.global::<Prefs>()) {
            if self.selected.is_none() && TOOLS.iter().any(|t| t.1 == id) {
                return;
            }
            self.act(id, win, cx);
            return;
        }
        let op = match key {
            "escape" => "close",
            "enter" if self.owner.is_some() => "ok",
            "enter" => "copy",
            "delete" | "backspace" => "delete",
            "z" if ctrl && shift => "redo",
            "a" if ctrl => {
                if self.resizable() {
                    self.change_rect(self.area());
                    self.picked = None;
                    cx.notify()
                }
                return;
            }
            "r" if !shift && !alt && !ctrl && self.owner.is_none() => {
                if let Some(area) = cx.global::<crate::history::History>().last_area() {
                    self.change_rect(area);
                    self.picked = None;
                } else {
                    self.notice = "还没有可复用的选区".into()
                }
                cx.notify();
                return;
            }
            "tab" if alt || self.magnify => {
                self.format = self.format.step(if shift { -1 } else { 1 });
                cx.notify();
                return;
            }
            "tab" if self.selected.is_none() => {
                if !self.load_desktop(win, cx) {
                    return;
                }
                self.edge_candidate = None;
                self.targets.cycle.clear();
                self.targets.scope = self.targets.scope.next();
                if self.targets.scope == Scope::Content {
                    self.targets
                        .inspect(self.pointer, &self.base, &cx.global::<Core>().desktop, 0)
                }
                cx.notify();
                return;
            }
            "space" => {
                self.hidden = !self.hidden;
                cx.notify();
                return;
            }
            "i" if alt => {
                if self.load_desktop(win, cx) {
                    self.sample_ink(Ink::Primary, cx);
                }
                return;
            }
            "left" | "right" | "up" | "down" => {
                let n = if shift { 10 } else { 1 };
                let d = match key {
                    "left" => (-n, 0),
                    "right" => (n, 0),
                    "up" => (0, -n),
                    _ => (0, n),
                };
                if alt || self.magnify || self.selected.is_none() {
                    let area = self.area();
                    if self.picker.is_some() {
                        self.nudge_origin.get_or_insert(self.pointer);
                    }
                    self.edge_candidate = None;
                    self.pointer = (
                        (self.pointer.0 + d.0).clamp(0, area.w - 1),
                        (self.pointer.1 + d.1).clamp(0, area.h - 1),
                    );
                    self.magnify = true;
                } else if let Some(i) = self.picked {
                    self.marks.nudge(i, d, self.local_area());
                    self.dirty = true;
                } else if self.resizable()
                    && let Some(r) = self.selected
                {
                    let changed = if ctrl || shift {
                        selection::adjust_edge(r, d, ctrl, self.area())
                    } else {
                        r.offset(d.0, d.1, self.area())
                    };
                    self.change_rect(changed);
                }
                cx.notify();
                return;
            }
            _ => return,
        };
        self.act(op, win, cx)
    }
}
