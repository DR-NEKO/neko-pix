//! Image coordinates never depend on a pin's display scale.
use crate::annotations::Annotations;
use image::{RgbaImage, imageops};
use std::sync::Arc;

pub type Pos = (i32, i32);

#[derive(Copy, Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn valid(self) -> bool {
        self.x >= 0
            && self.y >= 0
            && self.w > 0
            && self.h > 0
            && self.x.checked_add(self.w).is_some()
            && self.y.checked_add(self.h).is_some()
    }
    pub fn of(image: &RgbaImage) -> Self {
        Self::new(0, 0, image.width() as i32, image.height() as i32)
    }
    pub fn from_points((x, y): Pos, (u, v): Pos) -> Self {
        Self::new(
            x.min(u),
            y.min(v),
            (x - u).abs().max(1),
            (y - v).abs().max(1),
        )
    }
    pub fn restrict(self, (x, y): Pos) -> Pos {
        (
            x.clamp(self.x, self.x + self.w),
            y.clamp(self.y, self.y + self.h),
        )
    }
    pub fn contains(self, (x, y): Pos) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn offset(self, dx: i32, dy: i32, area: Self) -> Self {
        Self::new(
            (self.x + dx).clamp(area.x, area.x + area.w - self.w),
            (self.y + dy).clamp(area.y, area.y + area.h - self.h),
            self.w,
            self.h,
        )
    }
    pub fn intersect(self, area: Self) -> Option<Self> {
        let (x, y) = area.restrict((self.x, self.y));
        let (u, v) = area.restrict((self.x + self.w, self.y + self.h));
        (u > x && v > y).then(|| Self::new(x, y, u - x, v - y))
    }
    pub fn anchors(self) -> [Pos; 8] {
        let (x, y, w, h) = (self.x, self.y, self.w, self.h);
        [
            (x, y),
            (x + w / 2, y),
            (x + w, y),
            (x + w, y + h / 2),
            (x + w, y + h),
            (x + w / 2, y + h),
            (x, y + h),
            (x, y + h / 2),
        ]
    }
    pub fn resize(self, index: usize, (x, y): Pos) -> Self {
        let (u, v) = self.anchors()[(index + 4) % 8];
        let mut out = Self::from_points((u, v), (x, y));
        if matches!(index, 1 | 5) {
            out.x = self.x;
            out.w = self.w
        }
        if matches!(index, 3 | 7) {
            out.y = self.y;
            out.h = self.h
        }
        out
    }
    pub fn crop(&self, image: &RgbaImage) -> RgbaImage {
        // Copy contiguous rows for the usual in-bounds selection. Keep
        // imageops' clipping behaviour on partially off-screen rectangles.
        if self.valid() && self.intersect(Self::of(image)) == Some(*self) {
            let stride = image.width() as usize * 4;
            let row = self.w as usize * 4;
            let mut start = self.y as usize * stride + self.x as usize * 4;
            let mut out = Vec::with_capacity(row * self.h as usize);
            for _ in 0..self.h {
                out.extend_from_slice(&image.as_raw()[start..start + row]);
                start += stride;
            }
            return RgbaImage::from_raw(self.w as u32, self.h as u32, out)
                .expect("one complete RGBA row per selection line");
        }
        imageops::crop_imm(
            image,
            self.x as u32,
            self.y as u32,
            self.w as u32,
            self.h as u32,
        )
        .to_image()
    }
}

#[derive(Clone)]
pub struct Meta {
    /// Shared by a capture, its re-edits and closures for permanent deletion.
    pub family: u64,
    pub private: bool,
    /// Kept in process only. Editing, cropping and saving never embeds it.
    pub original: Option<Arc<str>>,
    /// Only set by a deliberate image-file import and consumed at first open.
    pub animation: Option<std::path::PathBuf>,
}
pub fn unique_id() -> u64 {
    use std::{
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as u64;
    let mut old = LAST.load(Ordering::Relaxed);
    loop {
        let id = now.max(old + 1);
        match LAST.compare_exchange_weak(old, id, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return id,
            Err(observed) => old = observed,
        }
    }
}
impl Default for Meta {
    fn default() -> Self {
        Self {
            family: unique_id(),
            private: false,
            original: None,
            animation: None,
        }
    }
}
#[derive(Clone)]
pub struct Document {
    pub meta: Meta,
    pub base: Arc<RgbaImage>,
    pub marks: Annotations,
}
impl Document {
    pub fn new(base: RgbaImage) -> Self {
        Self {
            meta: Meta::default(),
            base: Arc::new(base),
            marks: Annotations::default(),
        }
    }
    pub fn flat(&self) -> Arc<RgbaImage> {
        if self.marks.is_empty() {
            self.base.clone()
        } else {
            Arc::new(self.render())
        }
    }
    pub fn render(&self) -> RgbaImage {
        self.marks.render(&self.base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crop_preserves_padding_edges_and_alpha() {
        let image = RgbaImage::from_fn(17, 9, |x, y| {
            image::Rgba([x as u8, y as u8, 55, (x * y) as u8])
        });
        for (x, y, w, h) in [(0, 0, 17, 9), (2, 1, 7, 3), (16, 8, 1, 1), (1, 1, 17, 9)] {
            let expected = imageops::crop_imm(&image, x, y, w, h).to_image();
            assert_eq!(
                Rect::new(x as i32, y as i32, w as i32, h as i32).crop(&image),
                expected
            );
        }
    }
    #[test]
    fn reverse_drag_and_resize() {
        let r = Rect::from_points((35, 60), (10, 20));
        assert_eq!(r, Rect::new(10, 20, 25, 40));
        assert_eq!(r.resize(1, (18, 8)), Rect::new(10, 8, 25, 52));
        assert_eq!(r.resize(7, (6, 42)), Rect::new(6, 20, 29, 40));
        assert_eq!(r.resize(2, (2, 10)), Rect::new(2, 10, 8, 50));
    }
    #[test]
    fn fit_uses_exclusive_edges() {
        let frame = Rect::new(0, 0, 100, 100);
        let r = Rect::new(20, 25, 50, 40);
        assert_eq!(r.offset(80, -31, frame), Rect::new(50, 0, 50, 40));
        assert!(!r.contains((70, 30)));
        assert_eq!(
            frame.intersect(Rect::new(-20, 40, 25, 80)),
            Some(Rect::new(0, 40, 5, 60))
        );
        assert!(frame.intersect(Rect::new(100, 0, 1, 1)).is_none());
    }
}
