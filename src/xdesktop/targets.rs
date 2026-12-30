//! Snapshot hit testing before the fullscreen capture window is mapped.
//! A mapped InputOutput window can be screen-sized yet have an empty input
//! region, or paint only a couple of small islands. Its geometry alone must
//! not hide every application underneath it.
use super::*;
use crate::document::{Pos, Rect};

#[derive(Clone, Default)]
pub(crate) struct HitRegions(Vec<(Window, Vec<Rect>)>);

impl HitRegions {
    pub(crate) fn contains(&self, id: Window, p: Pos) -> bool {
        self.0
            .iter()
            .all(|(owner, parts)| *owner != id || parts.iter().any(|part| part.contains(p)))
    }

    // A single rectangular shape needs no per-motion work. Keep complex
    // masks separate: an X11 hit must belong to BOTH bounding and input.
    fn constrain(
        &mut self,
        id: Window,
        frame: Rect,
        bounds: Rect,
        shape: &[Rectangle],
    ) -> Option<Rect> {
        let mut parts = shape.iter().filter_map(|r| {
            Rect::new(
                frame.x + i32::from(r.x),
                frame.y + i32::from(r.y),
                r.width.into(),
                r.height.into(),
            )
            .intersect(bounds)
        });
        let first = parts.next()?;
        let Some(second) = parts.next() else {
            return Some(first);
        };
        let mut pieces = vec![first, second];
        pieces.extend(parts);
        let extent = pieces.iter().fold(first, |a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Rect::new(
                x,
                y,
                (a.x + a.w).max(b.x + b.w) - x,
                (a.y + a.h).max(b.y + b.h) - y,
            )
        });
        self.0.push((id, pieces));
        Some(extent)
    }
}
// GTK client-side decorations include the compositor shadow and invisible
// resize margin. Keep the header and the entire client, excluding only the
// extents explicitly reported by GTK. A malformed hint must be harmless.
fn client_rect(frame: Rect, edges: [u32; 4]) -> Option<Rect> {
    let [left, right, top, bottom] = edges.map(i64::from);
    let w = i64::from(frame.w) - left - right;
    let h = i64::from(frame.h) - top - bottom;
    (w > 1 && h > 1).then(|| {
        Rect::new(
            frame.x + left as i32,
            frame.y + top as i32,
            w as i32,
            h as i32,
        )
    })
}

impl Desktop {
    pub(crate) fn capture_windows(&self, monitors: &[Rect]) -> (Vec<WindowRect>, HitRegions) {
        let mut windows = self.visible_windows();
        // Query large surfaces in one batch. Leave small popups, real
        // maximized applications and WM frame decorations in stacking order.
        let pending: Vec<_> = windows
            .iter_mut()
            .map(|&mut (id, ref mut r)| {
                let large = monitors
                    .iter()
                    .any(|m| r.w >= m.w * 3 / 4 && r.h >= m.h * 3 / 4 && r.intersect(*m).is_some());
                let extents = self
                    .conn
                    .get_property(
                        false,
                        id,
                        self.atoms._GTK_FRAME_EXTENTS,
                        AtomEnum::CARDINAL,
                        0,
                        4,
                    )
                    .ok();
                let shape = |kind| {
                    large
                        .then(|| self.conn.shape_get_rectangles(id, kind).ok())
                        .flatten()
                };
                (id, r, extents, shape(SK::INPUT), shape(SK::BOUNDING))
            })
            .collect();
        let mut regions = HitRegions::default();
        for (id, r, extents, input, bounding) in pending {
            let frame = *r;
            if let Some(reply) = extents.and_then(|c| c.reply().ok())
                && reply.bytes_after == 0
                && reply.value_len == 4
                && let Some(mut values) = reply.value32()
                && let Some(client) = client_rect(
                    frame,
                    std::array::from_fn(|_| values.next().unwrap_or_default()),
                )
            {
                *r = client;
            }
            for cookie in [input, bounding].into_iter().flatten() {
                // Old X servers without input shapes retain geometry fallback.
                let Ok(reply) = cookie.reply() else { continue };
                match regions.constrain(id, frame, *r, &reply.rectangles) {
                    Some(bounds) => *r = bounds,
                    None => {
                        r.w = 0;
                        break;
                    }
                }
            }
        }
        windows.retain(|(_, r)| r.w > 1 && r.h > 1);
        (windows, regions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gtk_margins_are_not_part_of_the_window() {
        let outer = Rect::new(24, 59, 760, 430);
        assert_eq!(
            client_rect(outer, [26, 26, 23, 29]),
            Some(Rect::new(50, 82, 708, 378))
        );
        assert_eq!(client_rect(outer, [0; 4]), Some(outer));
        assert_eq!(client_rect(outer, [u32::MAX; 4]), None);
    }

    #[test]
    fn fullscreen_helpers_do_not_steal_the_desktop() {
        let mut hits = HitRegions::default();
        let screen = Rect::new(1280, 0, 1280, 800);
        let rect = |x, y, width, height| Rectangle {
            x,
            y,
            width,
            height,
        };
        assert_eq!(hits.constrain(1, screen, screen, &[]), None);
        assert_eq!(
            hits.constrain(2, screen, screen, &[rect(0, 0, 1280, 800)]),
            Some(screen)
        );
        assert_eq!(
            hits.constrain(3, screen, screen, &[rect(0, 0, 1280, 24)]),
            Some(Rect::new(1280, 0, 1280, 24))
        );
        assert_eq!(
            hits.constrain(
                4,
                screen,
                screen,
                &[rect(0, 0, 1280, 24), rect(0, 770, 1280, 30)]
            ),
            Some(screen)
        );
        assert!(!hits.contains(4, (1400, 360)));
        assert!(hits.contains(4, (1400, 12)));
        assert!(hits.contains(2, (1400, 360)));
    }
}
