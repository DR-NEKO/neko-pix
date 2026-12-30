//! A scene is a list of shared, immutable strokes. One pointer gesture produces
//! one undo step, independent of its event count. A crop only changes the
//! viewport offset; it never rewrites stroke coordinates or old revisions.
#[cfg(test)]
use super::Color;
use super::{Mark, Pos, Style, Tool};
use crate::document::Rect;
use std::{collections::VecDeque, sync::Arc};

type Scene = Vec<Arc<Mark>>;
const MAX_STEPS: usize = 96;

#[derive(Debug, Clone, Default)]
pub struct Annotations {
    pub(super) marks: Scene,
    pub(super) draft: Option<Mark>,
    pub(super) offset: Pos,
    past: VecDeque<Scene>,
    future: Vec<Scene>,
    before: Option<Scene>,
}

impl Annotations {
    /// Copy only the current image layers for an asynchronous read operation.
    pub fn snapshot(&self) -> Self {
        Self {
            marks: self.marks.clone(),
            draft: self.draft.clone(),
            offset: self.offset,
            ..Default::default()
        }
    }
    #[cfg(test)]
    pub fn begin(&mut self, tool: Tool, start: Pos, color: Color, width: u32) {
        self.start(tool, start, Style::new(color, width));
    }

    pub fn start(&mut self, tool: Tool, start: Pos, style: Style) {
        self.cancel();
        if matches!(tool, Tool::Move | Tool::Text | Tool::Eraser | Tool::Stamp) {
            return;
        }
        self.draft = Some(Mark {
            tool,
            style,
            points: vec![self.local(start)],
            text: String::new(),
            raster: None,
        });
    }

    fn local(&self, p: Pos) -> Pos {
        (p.0 - self.offset.0, p.1 - self.offset.1)
    }

    pub fn update(&mut self, point: Pos) {
        let point = self.local(point);
        let Some(mark) = self.draft.as_mut() else {
            return;
        };
        if mark.points.last() == Some(&point) {
            return;
        }
        if mark.points.len() == 1 || matches!(mark.tool, Tool::Pen | Tool::Highlight) {
            mark.points.push(point);
        } else {
            *mark.points.last_mut().unwrap() = point;
        }
    }

    pub fn vertex(&mut self, point: Pos) {
        self.update(point);
        if let Some(m) = self.draft.as_mut() {
            let last = *m.points.last().unwrap();
            m.points.push(last);
        }
    }

    pub fn previous_vertex(&mut self) {
        if let Some(m) = &mut self.draft
            && m.points.len() > 2
        {
            m.points.remove(m.points.len() - 2);
        } else {
            self.cancel()
        }
    }
    pub fn drawing_polyline(&self) -> bool {
        self.draft
            .as_ref()
            .is_some_and(|m| m.tool == Tool::Polyline)
    }
    pub fn origin(&self) -> Option<Pos> {
        let m = self.draft.as_ref()?;
        let at = m.points[m.points.len().saturating_sub(2)];
        Some((at.0 + self.offset.0, at.1 + self.offset.1))
    }

    pub fn finish_polyline(&mut self) {
        if let Some(m) = &mut self.draft {
            m.points.pop(); // remove the rubber-band preview
        }
        self.commit_draft();
    }
    pub fn finish(&mut self, point: Pos) {
        self.update(point);
        self.commit_draft();
    }

    fn commit_draft(&mut self) {
        let Some(mut mark) = self.draft.take() else {
            return;
        };
        mark.points.dedup();
        let Some(&a) = mark.points.first() else {
            return;
        };
        let b = *mark.points.last().unwrap();
        match mark.tool {
            Tool::Polyline | Tool::Line | Tool::Arrow if mark.points.len() < 2 => return,
            Tool::Rect | Tool::Ellipse | Tool::Spot | Tool::Loupe if a.0 == b.0 || a.1 == b.1 => {
                return;
            }
            Tool::Number => mark.points = vec![b],
            _ => {}
        }
        self.push(mark);
    }

    #[cfg(test)]
    pub fn add_text(&mut self, point: Pos, text: String, color: Color, width: u32) {
        self.set_text(None, point, text, Style::new(color, width));
    }
    pub fn set_text(&mut self, index: Option<usize>, at: Pos, text: String, style: Style) {
        self.cancel();
        if text.trim().is_empty() {
            return;
        }
        let mark = Mark {
            tool: Tool::Text,
            raster: None,
            points: vec![self.local(at)],
            text,
            style,
        };
        if let Some(i) = index {
            if self.marks.get(i).is_some_and(|m| m.tool == Tool::Text) {
                self.edit();
                self.marks[i] = Arc::new(mark);
                self.commit()
            }
        } else {
            self.push(mark)
        }
    }

    pub fn stamp(&mut self, image: image::RgbaImage, rect: Rect, style: Style) {
        self.push(Mark {
            tool: Tool::Stamp,
            points: vec![
                self.local((rect.x, rect.y)),
                self.local((rect.x + rect.w, rect.y + rect.h)),
            ],
            raster: Some(Arc::new(image)),
            text: String::new(),
            style,
        });
    }
    /// A user may select several lines or redact several detections in
    /// one click. Preserve separate editable objects with one undo step.
    pub fn regions(&mut self, rects: &[Rect], kind: Tool, style: Style) {
        debug_assert!(matches!(kind, Tool::Mask | Tool::Rect));
        self.cancel();
        self.edit();
        for r in rects.iter().filter(|r| r.valid()) {
            let points = vec![
                self.local((r.x, r.y)),
                self.local((r.x + r.w - 1, r.y + r.h - 1)),
            ];
            self.marks.push(Arc::new(Mark {
                tool: kind,
                style,
                points,
                text: String::new(),
                raster: None,
            }))
        }
        self.commit()
    }

    fn push(&mut self, mark: Mark) {
        self.edit();
        self.marks.push(Arc::new(mark));
        self.commit();
    }
    pub fn edit(&mut self) {
        if self.before.is_none() {
            self.before = Some(self.marks.clone())
        }
    }
    pub fn commit(&mut self) {
        let Some(prev) = self.before.take() else {
            return;
        };
        if prev == self.marks {
            return;
        }
        if self.past.len() == MAX_STEPS {
            self.past.pop_front();
        }
        self.past.push_back(prev);
        self.future.clear();
    }
    pub fn cancel(&mut self) {
        self.draft = None;
        if let Some(original) = self.before.take() {
            self.marks = original
        }
    }
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty() || self.draft.is_some() || self.before.is_some()
    }
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    /// Crop the transient preview, leaving the last committed texture
    /// untouched. Effects that sample neighbours or fill a viewport still
    /// use the complete frame. Never skip the final mask pass.
    pub fn preview_region(&self, area: Rect) -> Option<Rect> {
        let draft = self.draft.as_ref()?;
        let local = |mark: &Mark| {
            // Curved and dashed paths use floating-point tessellation
            // whose coverage can vary on translation. Keep their origin.
            mark.style.line == super::LineStyle::Solid
                && (mark.tool != Tool::Rect || mark.style.geometry == super::Geometry::Rect)
                && matches!(
                    mark.tool,
                    Tool::Pen
                        | Tool::Arrow
                        | Tool::Rect
                        | Tool::Line
                        | Tool::Polyline
                        | Tool::Highlight
                        | Tool::Mask
                )
        };
        if !local(draft) || !self.marks.iter().all(|m| local(m)) {
            return None;
        }
        let b = draft.bounds();
        let pad = 12 + 5 * draft.style.width as i32;
        Rect::new(
            b.x + self.offset.0 - pad,
            b.y + self.offset.1 - pad,
            b.w + 2 * pad + 1,
            b.h + 2 * pad + 1,
        )
        .intersect(area)
    }
    pub fn is_empty(&self) -> bool {
        self.marks.is_empty() && self.draft.is_none()
    }
    pub fn len(&self) -> usize {
        self.marks.len()
    }
    pub fn undo(&mut self) {
        if self.draft.is_some() || self.before.is_some() {
            self.cancel();
            return;
        }
        if let Some(prev) = self.past.pop_back() {
            self.future.push(std::mem::replace(&mut self.marks, prev));
        }
    }
    pub fn redo(&mut self) {
        self.cancel();
        if let Some(next) = self.future.pop() {
            self.past
                .push_back(std::mem::replace(&mut self.marks, next));
        }
    }
    #[cfg(test)]
    pub fn clear(&mut self) {
        *self = Self::default()
    }
    pub fn translate(&mut self, delta: Pos) {
        self.offset.0 += delta.0;
        self.offset.1 += delta.1;
    }
    pub fn get(&self, index: usize) -> Option<&Mark> {
        self.marks.get(index).map(AsRef::as_ref)
    }
    pub fn hit(&self, point: Pos, tolerance: i32) -> Option<usize> {
        let local = self.local(point);
        // Solid redactions are composited last, so they take precedence.
        self.marks
            .iter()
            .rposition(|m| m.tool == Tool::Mask && m.hit(local, tolerance))
            .or_else(|| self.marks.iter().rposition(|m| m.hit(local, tolerance)))
    }
    pub fn bounds(&self, index: usize) -> Option<Rect> {
        let mut b = self.get(index)?.bounds();
        b.x += self.offset.0;
        b.y += self.offset.1;
        Some(b)
    }
    pub fn handles(&self, index: usize) -> Vec<Pos> {
        let Some(mark) = self.get(index) else {
            return Vec::new();
        };
        if matches!(mark.tool, Tool::Arrow | Tool::Line | Tool::Polyline) {
            mark.points
                .iter()
                .map(|&(x, y)| (x + self.offset.0, y + self.offset.1))
                .collect()
        } else {
            let corners = self.bounds(index).unwrap().anchors();
            if matches!(mark.tool, Tool::Text | Tool::Number) {
                vec![corners[4]]
            } else {
                corners.into_iter().step_by(2).collect()
            }
        }
    }
    pub fn restyle(&mut self, i: usize, style: Style) {
        self.edit();
        if let Some(mark) = self.marks.get_mut(i) {
            Arc::make_mut(mark).style = style;
        }
        self.commit()
    }
    pub fn delete(&mut self, i: usize) {
        self.edit();
        if i < self.len() {
            self.marks.remove(i);
        }
        self.commit()
    }
    pub fn erase(&mut self, point: Pos, tolerance: i32) -> bool {
        if let Some(i) = self.hit(point, tolerance) {
            self.edit();
            self.marks.remove(i);
            true
        } else {
            false
        }
    }
    pub fn duplicate(&mut self, i: usize, area: Rect) -> Option<usize> {
        let mut mark = self.get(i)?.clone();
        let b = self.bounds(i)?;
        let dx = if b.x + b.w + 14 < area.w { 14 } else { -14 };
        let dy = if b.y + b.h + 14 < area.h { 14 } else { -14 };
        mark.translate(keep_visible(b, (dx, dy), area));
        self.push(mark);
        Some(self.len() - 1)
    }

    /// All updates in a gesture are measured against the original geometry.
    pub fn transform(
        &mut self,
        index: usize,
        start: Pos,
        point: Pos,
        handle: Option<usize>,
        area: Rect,
    ) {
        let Some(original) = self.before.as_ref().and_then(|s| s.get(index)) else {
            return;
        };
        let mut next = (**original).clone();
        let mut bounds = next.bounds();
        bounds.x += self.offset.0;
        bounds.y += self.offset.1;
        if let Some(handle) = handle {
            match next.tool {
                Tool::Line | Tool::Arrow | Tool::Polyline => {
                    if let Some(p) = next.points.get_mut(handle) {
                        *p = self.local(point);
                    }
                }
                Tool::Text => {
                    let factor = ((point.1 - bounds.y) as f32 / bounds.h.max(1) as f32).max(0.1);
                    next.style.size =
                        ((factor * next.style.size as f32).round() as u32).clamp(10, 160);
                }
                Tool::Number => {
                    let center = self.local(point);
                    let radius = (center.0 - next.points[0].0)
                        .abs()
                        .max((center.1 - next.points[0].1).abs());
                    next.style.width = (radius - 11).clamp(1, 80) as u32;
                }
                _ => {
                    let p = self.local(point);
                    next.resize(handle, p);
                }
            }
        } else {
            let delta = keep_visible(bounds, (point.0 - start.0, point.1 - start.1), area);
            next.translate(delta);
        }
        self.marks[index] = Arc::new(next);
    }
    pub fn nudge(&mut self, index: usize, delta: Pos, area: Rect) {
        self.edit();
        self.transform(index, (0, 0), delta, None, area);
        self.commit()
    }
}

// Keep as much of the object visible as possible even when an earlier crop has
// clipped it. Avoid position jumps on the first click at an already clipped edge.
fn keep_visible(b: Rect, d: Pos, area: Rect) -> Pos {
    let clamp =
        |x: i32, n: i32, limit: i32, delta: i32| delta.clamp((-x).min(0), (limit - x - n).max(0));
    (clamp(b.x, b.w, area.w, d.0), clamp(b.y, b.h, area.h, d.1))
}
