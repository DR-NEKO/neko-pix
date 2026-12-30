//! A passive, separate popup. Its pixels always come from the stitcher and
//! its native bounds never overlap either the capture or the controls.
use super::*;
use crate::stitch::Stitcher;
use crate::xdesktop::layout::Layout;

pub(super) fn placement(layout: &Layout, area: Rect, bar: Rect, scale: f32) -> Option<Rect> {
    let scaled = |n: f32| (n * scale).ceil() as i32;
    let gap = scaled(12.);
    let mut best = None;
    for screen in layout.rectangles() {
        if screen.intersect(area).is_none() {
            continue;
        }
        let top = screen.y + scaled(34.);
        let bottom = screen.y + screen.h - gap;
        for right in [true, false] {
            let (left, end) = if right {
                (area.x + area.w + gap, screen.x + screen.w - gap)
            } else {
                (screen.x + gap, area.x - gap)
            };
            let width = (end - left).min(scaled(224.));
            if width < scaled(108.) {
                continue;
            }
            let x = if right { left } else { end - width };
            // A tall selection may force the original toolbar onto a side.
            // Consider both remaining vertical slots on that side.
            let overlap = x < bar.x + bar.w + gap && x + width + gap > bar.x;
            let slots = if overlap {
                [
                    (top, bottom.min(bar.y - gap)),
                    (top.max(bar.y + bar.h + gap), bottom),
                ]
            } else {
                [(top, bottom), (0, 0)]
            };
            for (a, b) in slots {
                let h = (b - a).min(area.h.clamp(scaled(300.), scaled(540.)));
                if h < scaled(148.) {
                    continue;
                }
                let r = Rect::new(x, area.y.clamp(a, b - h), width, h);
                if screen.intersect(r) != Some(r)
                    || area.intersect(r).is_some()
                    || bar.intersect(r).is_some()
                {
                    continue;
                }
                let score = (i64::from(width) * i64::from(h), right);
                if best.is_none_or(|(key, _)| key < score) {
                    best = Some((score, r));
                }
            }
        }
    }
    best.map(|(_, r)| r)
}

pub(super) struct Frame {
    pixels: image::RgbaImage,
    dims: (u32, u32),
}
impl Frame {
    pub fn new(strip: &Stitcher, bounds: Rect) -> Self {
        let length = strip.cuts.len();
        let dims = strip.dimensions(length);
        // One bounded resampling pass over retained rows, never a copy of
        // the stitched bitmap. Keep software-rendered HiDPI sessions cheap.
        let scale = (bounds.w.min(300) as f32 / dims.0 as f32)
            .min(bounds.h.min(600) as f32 / dims.1 as f32)
            .min(1.);
        Self {
            pixels: strip.preview(0..length, scale),
            dims,
        }
    }
}

pub(super) struct Side {
    pub bounds: Rect,
    pub window: WindowHandle<Preview>,
}

impl Side {
    pub fn close(self, cx: &mut App) {
        let _ = self.window.update(cx, |_, w, _| w.remove_window());
    }
    pub fn hide(&self, cx: &mut App) {
        let _ = self.window.update(cx, |s, w, cx| {
            let _ = cx.global::<Core>().desktop.visible(native_id(w), false);
            s.hidden = true;
            if let Some(old) = s.image.take() {
                let _ = w.drop_image(old);
            }
        });
    }
    pub fn show(&self, frame: Frame, cx: &mut App) {
        let _ = self.window.update(cx, |s, w, cx| {
            s.dims = Some(frame.dims);
            if let Some(old) = s.image.replace(texture(frame.pixels)) {
                let _ = w.drop_image(old);
            }
            if s.hidden {
                position(self.bounds, native_id(w), cx);
                let _ = cx.global::<Core>().desktop.visible(native_id(w), true);
                s.hidden = false;
            }
            cx.notify();
        });
    }
}
pub(super) struct Preview {
    image: Option<Arc<RenderImage>>,
    dims: Option<(u32, u32)>,
    hidden: bool,
    horizontal: bool,
}
pub(super) fn open(
    bounds: Rect,
    scale: f32,
    horizontal: bool,
    cx: &mut App,
) -> Task<Result<WindowHandle<Preview>>> {
    let mut opts = options(
        at(
            bounds.x as f32 / scale,
            bounds.y as f32 / scale,
            bounds.w as f32 / scale,
            bounds.h as f32 / scale,
        ),
        true,
    );
    opts.focus = false;
    cx.open_window(opts, move |w, cx| {
        w.set_window_title("长图预览 · NekoPix");
        let id = native_id(w);
        position(bounds, id, cx);
        let desk = &cx.global::<Core>().desktop;
        let _ = desk.outline(id, Some(&crate::launcher::shape(bounds.w, bounds.h)), 0);
        let _ = desk.passthrough(id, true);
        w.on_next_frame(move |_, cx| position(bounds, id, cx));
        cx.new(|cx: &mut Context<Preview>| {
            cx.on_release(|s, cx| {
                if let Some(old) = s.image.take() {
                    cx.drop_image(old, None);
                }
            })
            .detach();
            Preview {
                image: None,
                dims: None,
                hidden: false,
                horizontal,
            }
        })
    })
}
impl Render for Preview {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wide = f32::from(w.viewport_size().width) > 140.;
        let mut sheet = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .rounded(px(6.))
            .overflow_hidden()
            .bg(tone(0xf4f7f9))
            .flex()
            .items_center()
            .justify_center();
        if let Some(pixels) = &self.image {
            sheet = sheet.child(
                img(pixels.clone())
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            );
        }
        let size = self
            .dims
            .map_or_else(|| "准备中…".into(), |(x, y)| format!("{x} × {y}"));
        div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(7.))
            .gap(px(6.))
            .bg(tone(WHITE))
            .border_1()
            .border_color(tone(HAIR))
            .rounded(px(8.))
            .font_family(crate::ui::font(cx))
            .text_color(tone(INK))
            .text_size(px(12.))
            .child(
                row()
                    .h(px(20.))
                    .gap(px(5.))
                    .child(icon(
                        if self.horizontal {
                            "horizontal-scroll"
                        } else {
                            "scroll"
                        },
                        TEAL,
                        15.,
                    ))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("拼接预览"))
                    .child(spacer())
                    .child(div().size(px(6.)).rounded_full().bg(tone(TEAL))),
            )
            .child(sheet)
            .child(
                row()
                    .justify_center()
                    .text_size(px(if wide { 12. } else { 11. }))
                    .text_color(tone(MUTED))
                    .child(size),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Frame, Layout, Rect, Stitcher, placement};
    #[test]
    fn panel_uses_a_clear_side_or_disappears() {
        let screen = Layout::single(1280, 800);
        let bar = Rect::new(675, 345, 516, 56);
        let region = Rect::new(265, 409, 926, 322);
        let p = placement(&screen, region, bar, 1.).unwrap();
        assert!(p.x + p.w < region.x && screen.covers(p));
        let right = placement(
            &screen,
            Rect::new(80, 200, 724, 408),
            Rect::new(818, 200, 424, 56),
            1.5,
        )
        .unwrap();
        assert!(right.x > 804 && right.y > 256 && screen.covers(right));
        assert!(placement(&screen, Rect::new(50, 200, 1180, 300), bar, 1.).is_none());
    }
    #[test]
    fn overview_is_bounded_in_both_directions() {
        let bounds = Rect::new(0, 0, 400, 1080);
        for s in [
            Stitcher::new(image::RgbaImage::new(100, 3200)),
            Stitcher::horizontal(image::RgbaImage::new(3200, 100)),
        ] {
            let f = Frame::new(&s, bounds);
            assert!(f.pixels.width() <= 300 && f.pixels.height() <= 600);
            assert_eq!(f.dims, s.dimensions(s.cuts.len()));
        }
    }
}
