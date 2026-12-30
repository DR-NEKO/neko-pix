//! A region is an ordered list of gestures in frozen, physical image pixels.
//! Rasterize on commit, never keep a full desktop bitmap for each undo step.
use crate::document::{Pos, Rect};
use anyhow::{Context, Result, ensure};
use image::{Rgba, RgbaImage};
use std::sync::Arc;

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Op {
    #[default]
    New,
    Add,
    Remove,
}
#[derive(Clone)]
pub enum Shape {
    Box(Rect),
    Visible { target: Rect, above: Arc<[Rect]> },
    Path(Arc<[Pos]>),
}
impl Shape {
    pub fn window(point: Pos, windows: &[(u32, Rect)], area: Rect) -> Option<Self> {
        let index = windows.iter().position(|(_, r)| r.contains(point))?;
        let target = windows[index].1.intersect(area)?;
        let above = windows[..index]
            .iter()
            .filter_map(|(_, r)| r.intersect(target))
            .collect();
        Some(Self::Visible { target, above })
    }
    pub fn bounds(&self) -> Option<Rect> {
        match self {
            Self::Box(r) | Self::Visible { target: r, .. } => Some(*r),
            Self::Path(points) => {
                let &(mut x, mut y) = points.first()?;
                let (mut right, mut bottom) = (x, y);
                for &(u, v) in points.iter() {
                    x = x.min(u);
                    y = y.min(v);
                    right = right.max(u);
                    bottom = bottom.max(v);
                }
                (points.len() >= 3 && right > x && bottom > y)
                    .then(|| Rect::new(x, y, right - x, bottom - y))
            }
        }
    }
    fn raster(&self, r: Rect) -> Result<Vec<u8>> {
        match self {
            Self::Box(_) => Ok(vec![255; len(r)?]),
            Self::Visible { above, .. } => {
                let mut a = vec![255; len(r)?];
                for q in above.iter().filter_map(|t| t.intersect(r)) {
                    for y in q.y..q.y + q.h {
                        let i = row_start(r, q.x, y);
                        a[i..i + q.w as usize].fill(0)
                    }
                }
                Ok(a)
            }
            Self::Path(points) => {
                use tiny_skia::{FillRule, Mask, PathBuilder, Transform};
                let mut path = PathBuilder::new();
                for (i, &(x, y)) in points.iter().enumerate() {
                    let (x, y) = ((x - r.x) as f32, (y - r.y) as f32);
                    if i == 0 {
                        path.move_to(x, y)
                    } else {
                        path.line_to(x, y)
                    }
                }
                path.close();
                let path = path.finish().context("轮廓至少需要三个不同的点")?;
                let mut alpha = Mask::new(r.w as u32, r.h as u32).context("选区尺寸过大")?;
                alpha.fill_path(&path, FillRule::EvenOdd, true, Transform::identity());
                Ok(alpha.take())
            }
        }
    }
}
fn row_start(r: Rect, x: i32, y: i32) -> usize {
    (y - r.y) as usize * r.w as usize + (x - r.x) as usize
}
fn len(r: Rect) -> Result<usize> {
    ensure!(
        r.valid() && i64::from(r.w) * i64::from(r.h) <= 48 * 1024 * 1024,
        "选区过大，请缩小范围"
    );
    Ok(r.w as usize * r.h as usize)
}
#[derive(Clone)]
pub struct Step {
    pub op: Op,
    pub shape: Shape,
}
#[derive(Clone)]
pub struct Matte {
    pub rect: Rect,
    pub alpha: Arc<[u8]>,
}
impl Matte {
    pub fn build(steps: &[Step], area: Rect) -> Result<Option<Self>> {
        let steps = &steps[steps.iter().rposition(|s| s.op == Op::New).unwrap_or(0)..];
        let bounds = steps
            .iter()
            .filter(|s| s.op != Op::Remove)
            .filter_map(|s| s.shape.bounds()?.intersect(area))
            .reduce(|a, b| {
                let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                Rect::new(
                    x,
                    y,
                    (a.x + a.w).max(b.x + b.w) - x,
                    (a.y + a.h).max(b.y + b.h) - y,
                )
            });
        let Some(bounds) = bounds else {
            return Ok(None);
        };
        let mut alpha = vec![0; len(bounds)?];
        for step in steps {
            let Some(tile) = step.shape.bounds().and_then(|r| r.intersect(bounds)) else {
                continue;
            };
            let a = step.shape.raster(tile)?;
            for (row, src) in a.chunks_exact(tile.w as usize).enumerate() {
                let i = row_start(bounds, tile.x, tile.y + row as i32);
                let dst = &mut alpha[i..i + src.len()];
                if step.op == Op::Remove {
                    for (d, &s) in dst.iter_mut().zip(src) {
                        *d = (*d).min(255 - s);
                    }
                } else {
                    for (d, &s) in dst.iter_mut().zip(src) {
                        *d = (*d).max(s);
                    }
                }
            }
        }
        // A subtraction may move any edge. Always return a tight crop.
        let (mut x0, mut y0, mut x1, mut y1) = (bounds.w, bounds.h, 0, 0);
        for (y, row) in alpha.chunks_exact(bounds.w as usize).enumerate() {
            if let Some(x) = row.iter().position(|a| *a > 0) {
                x0 = x0.min(x as i32);
                x1 = x1.max(row.iter().rposition(|a| *a > 0).unwrap() as i32 + 1);
                y0 = y0.min(y as i32);
                y1 = y as i32 + 1;
            }
        }
        if x1 <= x0 || y1 <= y0 {
            return Ok(None);
        }
        let rect = Rect::new(bounds.x + x0, bounds.y + y0, x1 - x0, y1 - y0);
        if rect != bounds {
            for y in 0..rect.h as usize {
                let start = row_start(bounds, rect.x, rect.y + y as i32);
                alpha.copy_within(start..start + rect.w as usize, y * rect.w as usize)
            }
            alpha.truncate(len(rect)?)
        }
        Ok(Some(Self {
            rect,
            alpha: alpha.into(),
        }))
    }
    /// Clear even RGB under zero alpha, also before sampling blurs, loupes
    /// and pixelation. This prevents sampling excluded pixels into the crop.
    pub fn clip(&self, pixels: &mut RgbaImage, finish: bool) {
        assert_eq!(
            pixels.dimensions(),
            (self.rect.w as u32, self.rect.h as u32)
        );
        for (pixel, &a) in pixels.pixels_mut().zip(self.alpha.iter()) {
            if finish && a < 255 {
                pixel[3] = ((u16::from(pixel[3]) * u16::from(a) + 127) / 255) as u8;
            }
            if a == 0 || pixel[3] == 0 {
                *pixel = Rgba([0; 4])
            }
        }
    }
    pub fn outline(&self) -> RgbaImage {
        let w = self.rect.w as usize;
        let h = self.rect.h as usize;
        let mut rgba = RgbaImage::new(w as u32, h as u32);
        for (i, p) in rgba.pixels_mut().enumerate() {
            if self.alpha[i] == 0 {
                continue;
            }
            let (x, y) = (i % w, i / w);
            let edge = x == 0
                || x + 1 == w
                || y == 0
                || y + 1 == h
                || [i - 1, i + 1, i - w, i + w]
                    .into_iter()
                    .any(|j| self.alpha[j] < 128);
            *p = if edge {
                Rgba([49, 244, 211, 255])
            } else {
                Rgba([5, 174, 154, 41])
            };
        }
        rgba
    }
}
#[derive(Clone)]
pub struct Selection {
    pub steps: Vec<Step>,
    pub matte: Matte,
}
#[cfg(test)]
mod tests {
    use super::*;
    fn rect(op: Op, x: i32, y: i32, w: i32, h: i32) -> Step {
        Step {
            op,
            shape: Shape::Box(Rect::new(x, y, w, h)),
        }
    }
    #[test]
    fn visible_regions_exclude_higher_windows_and_can_be_recombined() {
        let area = Rect::new(0, 0, 9, 8);
        let windows = [(8, Rect::new(2, 1, 4, 4)), (7, Rect::new(-2, 0, 10, 8))];
        let a = Step {
            op: Op::New,
            shape: Shape::window((1, 1), &windows, area).unwrap(),
        };
        let b = Step {
            op: Op::Add,
            shape: Shape::window((3, 1), &windows, area).unwrap(),
        };
        let cut = Matte::build(std::slice::from_ref(&a), area)
            .unwrap()
            .unwrap();
        assert_eq!(cut.rect, Rect::new(0, 0, 8, 8));
        assert_eq!(cut.alpha[11], 0);
        assert_eq!(cut.alpha[14], 255);
        assert!(
            Matte::build(&[a, b], area)
                .unwrap()
                .unwrap()
                .alpha
                .iter()
                .all(|a| *a == 255)
        );
    }
    #[test]
    fn subtract_crop_rebases_composite_and_discards_hidden_rgb() {
        let steps = [
            rect(Op::New, 1, 1, 9, 9),
            rect(Op::Remove, 1, 1, 5, 9),
            rect(Op::Remove, 7, 2, 2, 3),
        ];
        let cut = Matte::build(&steps, Rect::new(0, 0, 12, 12))
            .unwrap()
            .unwrap();
        assert_eq!(cut.rect, Rect::new(6, 1, 4, 9));
        let mut image = RgbaImage::from_pixel(4, 9, Rgba([255; 4]));
        cut.clip(&mut image, false);
        assert_eq!(image[(1, 2)], Rgba([0; 4]));
        image[(2, 1)] = Rgba([128; 4]);
        cut.clip(&mut image, true);
        assert_eq!(image[(2, 1)], Rgba([0; 4]));
        assert_eq!(image[(3, 8)], Rgba([255; 4]));
    }
    #[test]
    fn diagonal_is_antialiased_and_can_replace_an_old_selection() {
        let area = Rect::new(0, 0, 16, 16);
        let a = rect(Op::Add, 1, 1, 14, 14);
        let b = Step {
            op: Op::New,
            shape: Shape::Path(vec![(3, 4), (12, 4), (3, 13)].into()),
        };
        let cut = Matte::build(&[a, b], area).unwrap().unwrap();
        assert_eq!(cut.rect, Rect::new(3, 4, 9, 9));
        assert!(cut.alpha.iter().any(|&v| v > 0 && v < 255));
        assert_eq!(cut.alpha[0], 255);
        assert_eq!(cut.alpha[80], 0);
        assert!(
            Matte::build(
                &[rect(Op::New, 0, 0, 5, 4), rect(Op::Remove, 0, 0, 6, 6)],
                area
            )
            .unwrap()
            .is_none()
        );
    }
}
