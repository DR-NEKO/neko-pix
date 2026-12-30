//! A zoom factor is measured in physical display pixels per source pixel.
//! The window may be larger than a tiny image, or clip a magnified image.
//! Use the same integer image rectangle for painting, XShape and OCR.
use super::{Pin, Pos, Rect};
use gpui::{Pixels, Point, RenderImage, Window};
use std::sync::Arc;

pub(super) type Center = (f64, f64);
pub(super) const MIDDLE: Center = (0.5, 0.5);
const MAX_TEXTURE: i32 = 8192;

fn scaled((w, h): (u32, u32), zoom: f32) -> Pos {
    let scale = |n| (n as f32 * zoom).round().max(1.) as i32;
    (scale(w), scale(h))
}

pub(super) fn dimensions(src: (u32, u32), zoom: f32, (sw, sh): Pos, scale: f32) -> (f32, u32, u32) {
    // Keep the initial fit available even on very long strips.
    let minimum = 0.01f32
        .min(0.85 * sw as f32 / src.0 as f32)
        .min(0.85 * sh as f32 / src.1 as f32);
    let zoom = zoom.clamp(minimum, 8.);
    let (w, h) = scaled(src, zoom);
    // Only the toolbar clearance is in logical pixels. A 24 px icon
    // still occupies 24 physical pixels at 100% on a 2× display.
    let cap = |n: i32, side: i32, minimum: f32| {
        n.max((minimum * scale).round() as i32)
            .min((side * 9 / 10).max(1)) as u32
    };
    (zoom, cap(w, sw, 144.), cap(h, sh, 96.))
}

pub(super) fn native(at: Point<Pixels>, win: &Window) -> Pos {
    let value = |v| (f32::from(v) * win.scale_factor()).floor() as i32;
    (value(at.x), value(at.y))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct View {
    pub window: Rect,
    pub image: Rect,
    source: Pos,
}

impl View {
    pub fn new(src: (u32, u32), zoom: f32, (w, h): Pos, center: Center) -> Self {
        let (iw, ih) = scaled(src, zoom);
        let offset = |size: i32, frame: i32, focal: f64| {
            if size <= frame {
                (frame - size) / 2
            } else {
                ((frame as f64 * 0.5 - focal * size as f64).round() as i32).clamp(frame - size, 0)
            }
        };
        Self {
            window: Rect::new(0, 0, w, h),
            image: Rect::new(offset(iw, w, center.0), offset(ih, h, center.1), iw, ih),
            source: (src.0 as i32, src.1 as i32),
        }
    }

    pub fn pannable(self) -> bool {
        self.image.w > self.window.w || self.image.h > self.window.h
    }

    pub fn visible(self) -> Rect {
        self.image.intersect(self.window).unwrap_or(self.window)
    }

    // Sample at the middle of the destination pixel. Outside-image values
    // are retained so dragging off a line can still snap to its nearest end.
    pub fn pixel(self, p: Pos) -> Pos {
        let src = |d: i32, n: i32, scaled: i32| {
            ((2 * i64::from(d) + 1) * i64::from(n)).div_euclid(2 * i64::from(scaled)) as i32
        };
        (
            src(p.0 - self.image.x, self.source.0, self.image.w),
            src(p.1 - self.image.y, self.source.1, self.image.h),
        )
    }

    pub fn project(self, r: Rect) -> Rect {
        let edge = |p: i32, n: i32, drawn: i32| (p as f64 * drawn as f64 / n as f64).round() as i32;
        let x = |v| self.image.x + edge(v, self.source.0, self.image.w);
        let y = |v| self.image.y + edge(v, self.source.1, self.image.h);
        Rect::from_points((x(r.x), y(r.y)), (x(r.x + r.w), y(r.y + r.h)))
    }

    pub fn shifted(self, delta: Pos) -> Center {
        let focus = |size: i32, frame: i32, offset: i32, by: i32| {
            if size <= frame {
                return 0.5;
            }
            let pan = (-offset - by).clamp(0, size - frame);
            (pan as f64 + frame as f64 / 2.) / size as f64
        };
        (
            focus(self.image.w, self.window.w, self.image.x, delta.0),
            focus(self.image.h, self.window.h, self.image.y, delta.1),
        )
    }

    /// Move a free window or scroll a clipped image so the same source
    /// point remains under the physical pointer after the zoom.
    pub fn anchor(self, next: Self, local: Pos, global: Pos, screen: Pos) -> (Pos, Center) {
        let axis = |old: (i32, i32, i32), new: (i32, i32, i32), at: i32, pointer: i32, max: i32| {
            let (start, size, frame) = old;
            let (dest, scaled, window) = new;
            let d = at - start;
            let p = d.clamp(0, size - 1);
            let target =
                ((p as f64 + 0.5) * scaled as f64 / size as f64 - 0.5).round() as i32 + d - p;
            let next_cursor = if scaled > window {
                // At a pan limit, a small window move may keep the pointer
                // anchored even though scrolling alone can no longer do it.
                let desired = (at as f64 * window as f64 / frame.max(1) as f64).round() as i32;
                desired.clamp(target - (scaled - window), target)
            } else {
                dest + target
            };
            let position = (pointer - next_cursor).clamp(0, (max - window).max(0));
            let pan = (target - (pointer - position)).clamp(0, (scaled - window).max(0));
            let focal = if scaled <= window {
                0.5
            } else {
                (pan as f64 + window as f64 / 2.) / scaled as f64
            };
            (position, focal)
        };
        let (x, cx) = axis(
            (self.image.x, self.image.w, self.window.w),
            (next.image.x, next.image.w, next.window.w),
            local.0,
            global.0,
            screen.0,
        );
        let (y, cy) = axis(
            (self.image.y, self.image.h, self.window.h),
            (next.image.y, next.image.h, next.window.h),
            local.1,
            global.1,
            screen.1,
        );
        ((x, y), (cx, cy))
    }

    fn source_area(self) -> Rect {
        let visible = self.visible();
        let scale = |len, image| len as f64 / image as f64;
        let x = scale(self.source.0, self.image.w);
        let y = scale(self.source.1, self.image.h);
        let left = visible.x - self.image.x;
        let top = visible.y - self.image.y;
        Rect::from_points(
            (
                (left as f64 * x).floor() as i32,
                (top as f64 * y).floor() as i32,
            ),
            (
                ((left + visible.w) as f64 * x).ceil() as i32,
                ((top + visible.h) as f64 * y).ceil() as i32,
            ),
        )
    }
}

pub(super) struct Tile {
    area: Rect,
    // Reuse the composited document when panning past the overscan.
    // For unannotated images this only clones the original Arc.
    pixels: Arc<image::RgbaImage>,
    pub texture: Arc<RenderImage>,
}
impl Pin {
    pub(super) fn viewport(&self, w: &Window) -> View {
        let view = self.content_size(w);
        let px = |n| (f32::from(n) * w.scale_factor()).round().max(1.) as i32;
        View::new(
            self.doc.base.dimensions(),
            self.zoom,
            (px(view.width), px(view.height)),
            self.center,
        )
    }
    pub(super) fn clear_tile(&mut self, win: &mut Window) {
        if let Some(tile) = self.tile.take() {
            let _ = win.drop_image(tile.texture);
        }
    }
    pub(super) fn pixels_for(&mut self, view: View, win: &mut Window) -> (Arc<RenderImage>, Rect) {
        // The full preview is capped at 8192 px. At close range supply a
        // native-resolution tile with overscan so normal pans reuse it.
        let area = view.source_area();
        if self.hidden
            || view.source.0.max(view.source.1) <= MAX_TEXTURE
            || view.image.w.max(view.image.h) <= MAX_TEXTURE
            || area.w.max(area.h) > MAX_TEXTURE
        {
            self.clear_tile(win);
            return (self.preview.clone(), view.image);
        }
        if let Some(tile) = &self.tile
            && tile.area.intersect(area) == Some(area)
        {
            return (tile.texture.clone(), view.project(tile.area));
        }
        let pixels = match self.tile.take() {
            Some(tile) => {
                let _ = win.drop_image(tile.texture);
                tile.pixels
            }
            None => self.doc.flat(),
        };
        let pad = ((MAX_TEXTURE - area.w.max(area.h)) / 2).min(256);
        let extended = Rect::new(
            area.x - pad,
            area.y - pad,
            area.w + 2 * pad,
            area.h + 2 * pad,
        );
        let Some(area) = extended.intersect(Rect::of(&self.doc.base)) else {
            return (self.preview.clone(), view.image);
        };
        let texture = crate::ui::texture(area.crop(&pixels));
        self.tile = Some(Tile {
            area,
            pixels,
            texture: texture.clone(),
        });
        (texture, view.project(area))
    }
}

#[cfg(test)]
mod tests {
    use super::{MIDDLE, Rect, View, dimensions};

    #[test]
    fn tiny_sources_are_centered_at_true_size_with_outside_pixels_excluded() {
        let (zoom, w, h) = dimensions((23, 17), 1., (1280, 800), 1.);
        let v = View::new((23, 17), zoom, (w as i32, h as i32), MIDDLE);
        assert_eq!(v.visible(), Rect::new(60, 39, 23, 17));
        assert_eq!(v.pixel((59, 38)), (-1, -1));
        assert_eq!(v.pixel((60, 39)), (0, 0));
        assert_eq!(v.pixel((82, 55)), (22, 16));
        assert_eq!(v.source_area(), Rect::new(0, 0, 23, 17));
        assert!(!v.pannable());
        assert_eq!(dimensions((23, 17), 1., (2560, 1440), 2.), (1., 288, 192));
    }

    #[test]
    fn long_native_view_scrolls_between_exact_edges_and_matches_text_projection() {
        let src = (498, 96_000);
        let screen = (1280, 800);
        assert_eq!(dimensions(src, 1., screen, 1.), (1., 498, 720));
        assert_eq!(dimensions(src, 12., screen, 1.), (8., 1152, 720));
        let fit = 680. / 96_000.;
        assert_eq!(dimensions(src, fit, screen, 1.), (fit, 144, 680));
        let view = |center| View::new(src, 1., (498, 720), center);
        let v = view(MIDDLE);
        assert!(v.pannable());
        for (dy, first) in [(200_000, 0), (-133, 47_773), (-200_000, 95_280)] {
            let moved = view(v.shifted((50, dy)));
            assert_eq!(moved.pixel((0, 0)), (0, first));
            assert_eq!(moved.pixel((497, 719)), (497, first + 719));
            assert_eq!(moved.source_area(), Rect::new(0, first, 498, 720));
            let word = Rect::new(10, first + 90, 29, 15);
            assert_eq!(moved.project(word), Rect::new(10, 90, 29, 15));
        }
    }

    #[test]
    fn cursor_anchor_survives_padding_clipping_and_a_pan_limit() {
        let screen = (1280, 800);
        for (src, before, after, old, origin, pointer) in [
            ((24, 24), 1., 1.6, MIDDLE, (310, 140), (387, 194)),
            ((930, 220), 1., 1.4, MIDDLE, (145, 210), (667, 358)),
            ((498, 9500), 1., 2., MIDDLE, (350, 50), (538, 589)),
            ((1800, 1700), 1., 0.9, (0., 0.), (0, 0), (830, 552)),
            ((1800, 1700), 1., 0.9, (1., 1.), (128, 80), (712, 243)),
        ] {
            let view = |zoom, center| {
                let (_, w, h) = dimensions(src, zoom, screen, 1.);
                View::new(src, zoom, (w as i32, h as i32), center)
            };
            let v = view(before, old);
            let at = (pointer.0 - origin.0, pointer.1 - origin.1);
            let p = v.pixel(at);
            let (position, center) = v.anchor(view(after, MIDDLE), at, pointer, screen);
            let q = view(after, center).pixel((pointer.0 - position.0, pointer.1 - position.1));
            assert!(
                (p.0 - q.0).abs() <= 1 && (p.1 - q.1).abs() <= 1,
                "{src:?}: {p:?} -> {q:?}"
            );
        }
    }
}
