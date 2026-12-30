//! A pin and its shadow share a single ARGB window, so stacking, lifetime
//! and opacity cannot diverge. Geometry stored by the app is always the
//! content rectangle in native pixels. Only X11 sees the outer margin.
use super::*;
use crate::xdesktop::Desktop;

pub(super) fn margin(prefs: &Prefs, composited: bool, scale: f32) -> i32 {
    if composited && prefs.pin_shadow {
        (prefs.pin_shadow_size.clamp(4, 32) as f32 * scale).round() as i32
    } else {
        0
    }
}

pub(super) fn expand(r: Rect, by: i32) -> Rect {
    Rect::new(
        r.x - by,
        r.y - by,
        (r.w + 2 * by).max(1),
        (r.h + 2 * by).max(1),
    )
}

// Paint exactly the outer ring. Drop shadows normally also fill the inside,
// which would tint transparent PNGs or show through an erased region.
fn ring(image: Rect, radius: i32) -> [Rect; 4] {
    let outer = expand(image, radius);
    [
        Rect::new(outer.x, outer.y, outer.w, radius),
        Rect::new(outer.x, image.y + image.h, outer.w, radius),
        Rect::new(outer.x, image.y, radius, image.h),
        Rect::new(image.x + image.w, image.y, radius, image.h),
    ]
}

impl Pin {
    pub(crate) fn content_bounds(&self, desktop: &Desktop) -> Option<Rect> {
        desktop.bounds(self.id).map(|r| expand(r, -self.margin))
    }

    pub(super) fn place_content(&self, desk: &Desktop, rect: Rect) {
        let r = expand(rect, self.margin);
        desk.position(self.id, r.x, r.y, r.w as u32, r.h as u32);
    }

    pub(super) fn content_size(&self, win: &Window) -> Size<Pixels> {
        let size = win.viewport_size();
        if self.margin == 0 {
            return size;
        }
        let total = px((self.margin * 2) as f32 / win.scale_factor());
        gpui::size(
            (size.width - total).max(px(1.)),
            (size.height - total).max(px(1.)),
        )
    }

    pub(super) fn local_pixel(&self, at: Point<Pixels>, win: &Window) -> Pos {
        let (x, y) = viewport::native(at, win);
        (x - self.margin, y - self.margin)
    }

    pub(super) fn on_edge(&self, at: Point<Pixels>, win: &Window) -> bool {
        let m = px(self.margin as f32 / win.scale_factor());
        Self::edge(at - point(m, m), self.content_size(win))
    }

    pub(super) fn pass_input(&self, desk: &Desktop, scale: f32) -> anyhow::Result<()> {
        let (width, height) = ((40. * scale).round() as u16, (32. * scale).round() as u16);
        if self.margin == 0 {
            return desk.pass_except_handle(self.id, width, height);
        }
        let handle = x11rb::protocol::xproto::Rectangle {
            x: self.margin as i16,
            y: self.margin as i16,
            width,
            height,
        };
        desk.pin_shape(self.id, Some(&[handle]), true)
    }

    pub(super) fn sync_shadow(&mut self, win: &Window, cx: &App) {
        let margin = margin(cx.global::<Prefs>(), self.composited, win.scale_factor());
        if self.margin == margin {
            return;
        }
        let desk = &cx.global::<Core>().desktop;
        let previous = self.content_bounds(desk);
        self.margin = margin;
        if let Some(r) = previous {
            self.place_content(desk, r);
        }
        if self.pass
            && let Err(e) = self.pass_input(desk, win.scale_factor())
        {
            log::warn!("贴图穿透恢复按钮更新失败 {e}");
        }
    }

    pub(super) fn framed(
        &self,
        root: Stateful<Div>,
        view: View,
        scale: f32,
        cx: &App,
    ) -> AnyElement {
        let margin = self.margin;
        if margin == 0 {
            return root.into_any_element();
        }
        let inset = px(margin as f32 / scale);
        let mut frame = div().relative().size_full();
        if !cx.global::<Core>().screenshot_pending {
            let prefs = cx.global::<Prefs>();
            let alpha = (prefs.pin_shadow_opacity.clamp(10, 100) * 255 + 50) / 100;
            let color = rgba((prefs.pin_shadow_color << 8) | alpha);
            let mut image = view.visible();
            image.x += margin;
            image.y += margin;
            frame = frame.child(
                canvas(
                    |_, _, _| (),
                    move |_, _, win, _| {
                        let logical = |r: Rect| {
                            at(
                                r.x as f32 / scale,
                                r.y as f32 / scale,
                                r.w as f32 / scale,
                                r.h as f32 / scale,
                            )
                        };
                        let shadows = [
                            BoxShadow::new(px(0.), px(0.), color.into()).blur_radius(inset / 3.)
                        ];
                        for clip in ring(image, margin) {
                            win.with_content_mask(
                                Some(ContentMask {
                                    bounds: logical(clip),
                                }),
                                |win| {
                                    win.paint_drop_shadows(
                                        logical(image),
                                        Corners::default(),
                                        &shadows,
                                    );
                                },
                            );
                        }
                    },
                )
                .absolute()
                .inset_0(),
            );
        }
        frame
            .child(
                root.absolute()
                    .left(inset)
                    .top(inset)
                    .w(px(view.window.w as f32 / scale))
                    .h(px(view.window.h as f32 / scale)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Prefs, Rect, expand, margin, ring};

    #[test]
    fn shadow_keeps_origin_and_is_optional() {
        let image = Rect::new(0, 23, 397, 157);
        let mut prefs = Prefs::default();
        assert_eq!(margin(&prefs, true, 1.), 16);
        prefs.pin_shadow = false;
        assert_eq!(margin(&prefs, true, 1.), 0);
        prefs.pin_shadow = true;
        prefs.pin_shadow_size = 11;
        assert_eq!(margin(&prefs, false, 2.), 0);
        for scale in [1., 1.5, 2.] {
            let m = margin(&prefs, true, scale);
            assert_eq!(expand(expand(image, m), -m), image);
            assert_eq!(m, (11. * scale).round() as i32);
        }
    }

    #[test]
    fn clips_cover_the_outer_ring_once_and_leave_alpha_holes_untouched() {
        let image = Rect::new(64, 79, 181, 103);
        for m in [4, 15, 64] {
            let clips = ring(image, m);
            let outer = expand(image, m);
            let mut area = 0;
            for (i, clip) in clips.iter().enumerate() {
                assert_eq!(clip.intersect(image), None);
                assert_eq!(outer.intersect(*clip), Some(*clip));
                assert!(
                    clips[..i]
                        .iter()
                        .all(|other| other.intersect(*clip).is_none())
                );
                area += clip.w * clip.h;
            }
            assert_eq!(area + image.w * image.h, outer.w * outer.h);
        }
    }
}
