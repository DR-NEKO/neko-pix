//! Slider and orientation changes always render from a retained baseline.
//! Applying new annotations makes the result the next baseline. Resetting a
//! brightness change must never undo a later crop or privacy mask.
use super::*;
use image::imageops;
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(super) struct Effects {
    rotation: u8,
    horizontal: bool,
    vertical: bool,
    gray: bool,
    negative: bool,
    light: i16,
}
impl Effects {
    pub(super) fn is_gray(self) -> bool {
        self.gray
    }
    pub(super) fn is_inverted(self) -> bool {
        self.negative
    }
    /// Keep the same source point in sight as the image turns, including
    /// when reset undoes several rotations and flips in a single step.
    pub(super) fn transfer(self, center: viewport::Center, next: Self) -> viewport::Center {
        let reflect = |s: Self, (x, y): viewport::Center| {
            (
                if s.horizontal { 1. - x } else { x },
                if s.vertical { 1. - y } else { y },
            )
        };
        let (mut x, mut y) = reflect(self, center);
        for _ in 0..(4 + next.rotation - self.rotation) % 4 {
            (x, y) = (1. - y, x);
        }
        reflect(next, (x, y))
    }
    pub(super) fn adjust(&mut self, action: &str) -> bool {
        match action {
            "rotate-right" | "rotate" => {
                self.rotation = (self.rotation + if action == "rotate" { 3 } else { 1 }) % 4;
                std::mem::swap(&mut self.horizontal, &mut self.vertical)
            }
            "flip" => self.horizontal = !self.horizontal,
            "flip-v" => self.vertical = !self.vertical,
            "contrast" => self.gray = !self.gray,
            "negative" => self.negative = !self.negative,
            "plus" => self.light = (self.light + 12).min(240),
            "minus" => self.light = (self.light - 12).max(-240),
            "reset" => *self = Self::default(),
            _ => return false,
        }
        true
    }
    /// Map an unrotated OCR box through the exact same transforms as apply.
    pub(super) fn project(self, mut r: Rect, mut size: Pos) -> Rect {
        for _ in 0..self.rotation {
            r = Rect::new(size.1 - r.y - r.h, r.x, r.h, r.w);
            size = (size.1, size.0)
        }
        if self.horizontal {
            r.x = size.0 - r.x - r.w
        }
        if self.vertical {
            r.y = size.1 - r.y - r.h
        }
        r
    }
    pub(super) fn inverse(self, mut p: Pos, mut displayed: Pos) -> Pos {
        if self.horizontal {
            p.0 = displayed.0 - p.0 - 1
        }
        if self.vertical {
            p.1 = displayed.1 - p.1 - 1
        }
        for _ in 0..self.rotation {
            p = (p.1, displayed.0 - p.0 - 1);
            displayed = (displayed.1, displayed.0)
        }
        p
    }
    pub(super) fn apply(self, src: &Document) -> Document {
        if self == Self::default() {
            return src.clone();
        }
        let base = src.flat();
        let mut pixels = match self.rotation {
            1 => imageops::rotate90(&*base),
            2 => imageops::rotate180(&*base),
            3 => imageops::rotate270(&*base),
            _ => base.as_ref().clone(),
        };
        if self.horizontal {
            imageops::flip_horizontal_in_place(&mut pixels)
        }
        if self.vertical {
            imageops::flip_vertical_in_place(&mut pixels)
        }
        if self.negative || self.gray || self.light != 0 {
            for px in pixels.pixels_mut() {
                let [r, g, b, _] = px.0;
                let value = (54 * r as u16 + 183 * g as u16 + 19 * b as u16 + 128) / 256;
                for v in &mut px.0[..3] {
                    if self.gray {
                        *v = value as u8;
                    }
                    if self.negative {
                        *v = 255 - *v;
                    }
                    *v = (*v as i16 + self.light).clamp(0, 255) as u8;
                }
            }
        }
        let mut doc = Document::new(pixels);
        doc.meta = src.meta.clone();
        doc
    }
}
#[cfg(test)]
mod tests {
    use super::{Document, Effects};
    #[test]
    fn zoom_center_tracks_rotation_mirroring_and_reset() {
        let mut e = Effects::default();
        let mut at = (0.25, 0.625);
        for (action, expected) in [
            ("rotate-right", (0.375, 0.25)),
            ("flip-v", (0.375, 0.75)),
            ("rotate", (0.75, 0.625)),
            ("flip", (0.25, 0.625)),
            ("rotate", (0.625, 0.75)),
            ("reset", (0.25, 0.625)),
        ] {
            let previous = e;
            e.adjust(action);
            at = previous.transfer(at, e);
            assert_eq!(at, expected);
        }
    }
    #[test]
    fn transforms_round_trip_every_pixel_in_non_square_source() {
        use crate::document::Rect;
        let mut e = Effects::default();
        for action in [
            "rotate",
            "flip",
            "rotate",
            "flip-v",
            "rotate-right",
            "flip-v",
            "rotate",
            "reset",
        ] {
            e.adjust(action);
            let shown = e.project(Rect::new(0, 0, 51, 23), (51, 23));
            for x in 0..51 {
                for y in 0..23 {
                    let loc = e.project(Rect::new(x, y, 1, 1), (51, 23));
                    assert!(shown.contains((loc.x, loc.y)));
                    assert_eq!(e.inverse((loc.x, loc.y), (shown.w, shown.h)), (x, y));
                }
            }
        }
    }
    #[test]
    fn reset_returns_original_pixels_and_orientation() {
        let mut pixels = image::RgbaImage::new(3, 2);
        pixels[(0, 0)] = image::Rgba([35, 120, 255, 128]);
        pixels[(2, 1)] = image::Rgba([255; 4]);
        let doc = Document::new(pixels);
        let mut effects = Effects::default();
        effects.adjust("rotate-right");
        let result = effects.apply(&doc);
        assert_eq!(result.base.dimensions(), (2, 3));
        assert_eq!(result.base[(1, 0)], doc.base[(0, 0)]);
        effects.adjust("flip");
        effects.adjust("rotate");
        assert_eq!(effects.apply(&doc).base[(0, 1)], doc.base[(0, 0)]);
        effects.adjust("contrast");
        effects.adjust("negative");
        effects.adjust("plus");
        let px = effects.apply(&doc).base[(0, 1)];
        assert_eq!(px[0], px[2]);
        assert_eq!(px[3], 128);
        effects.adjust("reset");
        assert_eq!(effects.apply(&doc).base, doc.base)
    }
}
