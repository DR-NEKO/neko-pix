use super::{Geometry, Mark, Pos, Tool, text_size};
use crate::document::Rect;

fn distance(p: Pos, a: Pos, b: Pos) -> f32 {
    let (dx, dy) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
    let (x, y) = ((p.0 - a.0) as f32, (p.1 - a.1) as f32);
    let t = ((x * dx + y * dy) / (dx * dx + dy * dy).max(1.)).clamp(0., 1.);
    (x - t * dx).hypot(y - t * dy)
}

impl Mark {
    pub(super) fn translate(&mut self, (dx, dy): Pos) {
        for p in &mut self.points {
            p.0 += dx;
            p.1 += dy
        }
    }

    pub(super) fn bounds(&self) -> Rect {
        let a = self.points[0];
        if self.tool == Tool::Text {
            let (w, h) = text_size(&self.text, self.style);
            return Rect::new(a.0, a.1, w, h);
        }
        if self.tool == Tool::Number {
            let radius = 11 + self.style.width as i32;
            let (x, y) = *self.points.last().unwrap();
            return Rect::new(x - radius, y - radius, radius * 2, radius * 2);
        }
        let mut min = a;
        let mut max = a;
        for &(x, y) in &self.points {
            min.0 = min.0.min(x);
            min.1 = min.1.min(y);
            max.0 = max.0.max(x);
            max.1 = max.1.max(y);
        }
        Rect::from_points(min, max)
    }

    pub(super) fn hit(&self, p: Pos, tolerance: i32) -> bool {
        let b = self.bounds();
        let width = self.style.width as i32;
        let radius = match self.tool {
            Tool::Highlight => width * 5 / 2,
            Tool::Arrow => width * 2,
            _ => width / 2,
        };
        let range = tolerance + radius;
        let dx = (b.x - p.0).max(p.0 - b.x - b.w);
        let dy = (b.y - p.1).max(p.1 - b.y - b.h);
        if dx.max(dy) > range {
            return false;
        }
        match self.tool {
            Tool::Rect if self.style.geometry == Geometry::Round => {
                let radius = (self.style.radius as f32).min((b.w.min(b.h) as f32) * 0.5);
                let (x, y) = (dx as f32 + radius, dy as f32 + radius);
                let sdf = x.max(0.).hypot(y.max(0.)) + x.max(y).min(0.) - radius;
                if self.style.filled {
                    sdf <= range as f32
                } else {
                    sdf.abs() <= range as f32
                }
            }
            Tool::Rect if matches!(self.style.geometry, Geometry::Triangle | Geometry::Diamond) => {
                let a = b.anchors();
                let shape: &[usize] = if self.style.geometry == Geometry::Triangle {
                    &[1, 4, 6, 1]
                } else {
                    &[1, 3, 5, 7, 1]
                };
                shape
                    .windows(2)
                    .any(|pair| distance(p, a[pair[0]], a[pair[1]]) <= range as f32)
                    || (self.style.filled
                        && shape.windows(2).all(|pair| {
                            let (u, v) = a[pair[0]];
                            let (r, s) = a[pair[1]];
                            i64::from(r - u) * i64::from(p.1 - v)
                                >= i64::from(s - v) * i64::from(p.0 - u)
                        }))
            }
            Tool::Rect if !self.style.filled => dx.max(dy) >= -range,
            Tool::Ellipse => {
                let (rx, ry) = (b.w as f32 * 0.5, b.h as f32 * 0.5);
                let x = (p.0 - b.x) as f32 - rx;
                let y = (p.1 - b.y) as f32 - ry;
                let within = |extra: f32| {
                    rx + extra > 0.
                        && ry + extra > 0.
                        && (x / (rx + extra)).hypot(y / (ry + extra)) <= 1.
                };
                within(range as f32) && (self.style.filled || !within(-(range as f32)))
            }
            Tool::Pen | Tool::Line | Tool::Polyline | Tool::Highlight | Tool::Arrow => {
                self.points.len() == 1
                    || self
                        .points
                        .windows(2)
                        .any(|pair| distance(p, pair[0], pair[1]) <= range as f32)
            }
            Tool::Number => distance(p, self.points[0], self.points[0]) <= (b.w / 2 + range) as f32,
            _ => true,
        }
    }

    // The opposite corner stays fixed, including when the user crosses it.
    pub(super) fn resize(&mut self, corner: usize, target: Pos) {
        let b = self.bounds();
        let fixed = b.anchors()[(corner * 2 + 4) % 8];
        let origin = b.anchors()[corner * 2 % 8];
        let scale = |p: i32, o: i32, f: i32, t: i32| {
            let span = t - f;
            let span = if span == 0 { (o - f).signum() } else { span };
            f + ((p - f) as f32 * span as f32 / (o - f) as f32).round() as i32
        };
        if self.points.len() == 1 && matches!(self.tool, Tool::Mask | Tool::Pixelate | Tool::Blur) {
            self.points = vec![fixed, target];
            return;
        }
        for p in &mut self.points {
            p.0 = scale(p.0, origin.0, fixed.0, target.0);
            p.1 = scale(p.1, origin.1, fixed.1, target.1);
        }
    }
}
