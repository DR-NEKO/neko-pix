//! Clip input to non-empty pixels. On non-composited desktops X11 also
//! needs a bounding shape to show the holes in a transparent pin. The
//! complete window is temporarily available while the user operates the tools.
use super::viewport::View;
use crate::xdesktop::Desktop;
use image::RgbaImage;
use std::sync::Arc;
use x11rb::protocol::xproto::Rectangle;
#[derive(Default)]
pub(super) struct Outline {
    mask: Option<Alpha>,
    last: Option<(View, i32)>,
    inset: Option<(i32, i32, i32)>,
    drawn: Option<Option<(View, u16)>>,
    strips: Vec<Rectangle>,
}
enum Alpha {
    // Reuse the image already held by an unmarked pin. A rendered annotation
    // instead goes into the display texture, so retain only its alpha plane.
    Original(Arc<RgbaImage>),
    Packed { w: u32, h: u32, data: Vec<u8> },
}
impl Alpha {
    fn strips(&self, view: View, threshold: u8) -> Vec<Rectangle> {
        let visible = view.visible();
        if view.window.w.max(view.window.h) > i16::MAX as i32 || visible.w.min(visible.h) <= 0 {
            return vec![];
        }
        let (w, h) = (visible.w, visible.h);
        let (left, top) = (visible.x, visible.y);
        let (iw, ih, data, stride): (_, _, &[u8], usize) = match self {
            Self::Original(image) => (image.width(), image.height(), &image.as_raw()[3..], 4),
            Self::Packed { w, h, data } => (*w, *h, data, 1),
        };
        let mut out: Vec<Rectangle> = vec![];
        let col: Vec<_> = (0..w)
            .map(|x| view.pixel((left + x, top)).0.clamp(0, iw as i32 - 1) as usize * stride)
            .collect();
        let mut previous = 0..0;
        for y in 0..h {
            let row = view.pixel((left, top + y)).1.clamp(0, ih as i32 - 1) as usize
                * iw as usize
                * stride;
            let start = out.len();
            let mut x = 0;
            let on = |x: i32| data[row + col[x as usize]] >= threshold;
            while x < w {
                if !on(x) {
                    x += 1;
                    continue;
                }
                let from = x;
                while x < w && on(x) {
                    x += 1
                }
                out.push(Rectangle {
                    x: (left + from) as i16,
                    y: (top + y) as i16,
                    width: (x - from) as u16,
                    height: 1,
                });
                // Leave high-frequency alpha to the compositor instead of
                // submitting unbounded requests or making the window invisible.
                if out.len() > 24_000 {
                    return Vec::new();
                }
            }
            if previous.len() == out.len() - start
                && out[previous.clone()]
                    .iter()
                    .zip(&out[start..])
                    .all(|(a, b)| a.x == b.x && a.width == b.width)
            {
                for r in &mut out[previous.clone()] {
                    r.height += 1
                }
                out.truncate(start);
            } else {
                previous = start..out.len()
            }
        }
        out
    }
}
impl Outline {
    pub fn update(&mut self, pixels: &Arc<RgbaImage>, original: bool) {
        let buf = pixels.as_chunks::<4>().0;
        let mask = buf.iter().any(|p| p[3] < 255).then(|| {
            if original {
                Alpha::Original(pixels.clone())
            } else {
                Alpha::Packed {
                    w: pixels.width(),
                    h: pixels.height(),
                    data: buf.iter().map(|p| p[3]).collect(),
                }
            }
        });
        // Ordinary live frames do not require an extra XShape round trip.
        if self.mask.is_none() && mask.is_none() {
            return;
        }
        self.mask = mask;
        self.last = None;
        self.drawn = None;
        self.strips.clear();
    }
    pub fn alpha(&self) -> bool {
        self.mask.is_some()
    }
    pub fn apply(
        &mut self,
        desk: &Desktop,
        id: u32,
        view: View,
        full: bool,
        handle: u16,
        (composited, margin): (bool, i32),
    ) {
        // Pass-through owns the input shape until release. Restoring the
        // normal shape here would make the whole pin intercept clicks.
        if composited && handle > 0 {
            self.drawn = None;
            self.inset = None;
            return;
        }
        let visible = view.visible();
        let desired = ((self.alpha() || visible != view.window) && !full).then_some((view, handle));
        // A padded pin must never consume input in its decorative margin,
        // even when controls expand a tiny PNG to its full content area.
        let inset = (margin > 0).then_some((margin, view.window.w, view.window.h));
        if self.drawn == Some(desired) && self.inset == inset {
            return;
        }
        if desired.is_some() && self.last != Some((view, margin)) {
            self.strips = if let Some(alpha) = &self.mask {
                alpha.strips(view, if composited { 1 } else { 96 })
            } else {
                vec![Rectangle {
                    x: visible.x as i16,
                    y: visible.y as i16,
                    width: visible.w as u16,
                    height: visible.h as u16,
                }]
            };
            if margin > 0 {
                for strip in &mut self.strips {
                    strip.x = strip.x.saturating_add(margin as i16);
                    strip.y = strip.y.saturating_add(margin as i16);
                }
            }
            self.last = Some((view, margin));
        }
        // Always leave the recovery button clickable even when a transparent
        // pin's visible pixels don't include its top-left corner.
        let add_handle = desired.is_some() && handle > 0 && !self.strips.is_empty();
        if add_handle {
            self.strips.push(Rectangle {
                x: 0,
                y: 0,
                width: handle,
                height: (handle as u32 * 32).div_ceil(40) as u16,
            });
        }
        let content = [Rectangle {
            x: margin as i16,
            y: margin as i16,
            width: view.window.w as u16,
            height: view.window.h as u16,
        }];
        let shape = desired
            .filter(|_| !self.strips.is_empty())
            .map(|_| self.strips.as_slice())
            .or_else(|| inset.map(|_| content.as_slice()));
        if let Err(e) = desk.pin_shape(id, shape, composited) {
            log::debug!("贴图边缘回退到矩形  {e}");
            let _ = desk.pin_shape(id, None, composited);
        }
        if add_handle {
            self.strips.pop();
        }
        self.drawn = Some(desired);
        self.inset = inset;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_and_annotated_masks_have_the_same_edges() {
        let image = Arc::new(RgbaImage::from_fn(5, 3, |x, y| {
            image::Rgba([24, 79, 89, ((x + y) % 3 * 120) as u8])
        }));
        let view = View::new(image.dimensions(), 2., (8, 9), (0.5, 0.5));
        let mut outline = Outline::default();
        outline.update(&image, true);
        assert_eq!(Arc::strong_count(&image), 2);
        let spans = |o: &Outline| {
            o.mask
                .as_ref()
                .unwrap()
                .strips(view, 96)
                .into_iter()
                .map(|r| (r.x, r.y, r.width, r.height))
                .collect::<Vec<_>>()
        };
        let expected = spans(&outline);
        outline.update(&image, false);
        assert_eq!(Arc::strong_count(&image), 1);
        assert_eq!(spans(&outline), expected);
    }
    #[test]
    fn holes_and_padding_preserved_when_scaled() {
        let a = Alpha::Packed {
            w: 3,
            h: 2,
            data: vec![255, 0, 245, 255, 0, 180],
        };
        let spans = a.strips(View::new((3, 2), 2., (6, 10), (0.5, 0.5)), 100);
        assert_eq!(
            spans
                .iter()
                .map(|r| (r.x, r.y, r.width, r.height))
                .collect::<Vec<_>>(),
            [(0, 3, 2, 4), (4, 3, 2, 4)]
        );
        assert_eq!(
            a.strips(View::new((3, 2), 1., (3, 2), (0.5, 0.5)), 200)
                .len(),
            3
        );
        assert!(
            a.strips(View::new((3, 2), 1., (0, 0), (0.5, 0.5)), 100)
                .is_empty()
        );
    }
    #[test]
    fn blank_pin_and_complex_patterns_keep_accessible_rectangle() {
        let a = Alpha::Packed {
            w: 2,
            h: 2,
            data: vec![0, 0, 0, 0],
        };
        assert!(
            a.strips(View::new((2, 2), 1., (80, 45), (0.5, 0.5)), 1)
                .is_empty()
        );
        let a = Alpha::Packed {
            w: 801,
            h: 240,
            data: (0..801 * 240)
                .map(|i| if i % 2 == 0 { 255 } else { 0 })
                .collect(),
        };
        assert!(
            a.strips(View::new((801, 240), 1., (801, 240), (0.5, 0.5)), 1)
                .is_empty()
        );
    }
}
