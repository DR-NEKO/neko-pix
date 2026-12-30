//! RandR monitors can contain multiple mirrored outputs, and the bounding
//! root rectangle may also contain holes. A single GetImage on the common
//! root gives a cross-monitor frame with one server-side capture instant.
use super::*;
use crate::document::Rect;
use x11rb::protocol::randr::ConnectionExt as _;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    outputs: Vec<(Rect, Atom, Vec<u32>)>,
}
impl Desktop {
    pub fn layout(&self) -> Layout {
        let mut outputs: Vec<_> = self
            .conn
            .randr_get_monitors(self.root(), true)
            .ok()
            .and_then(|c| c.reply().ok())
            .into_iter()
            .flat_map(|v| v.monitors)
            .filter(|m| m.width > 0 && m.height > 0)
            .map(|m| {
                (
                    Rect::new(m.x.into(), m.y.into(), m.width.into(), m.height.into()),
                    m.name,
                    m.outputs,
                )
            })
            .collect();
        if outputs.is_empty() {
            let (w, h) = self.size();
            outputs.push((Rect::new(0, 0, w, h), 0, vec![]));
        }
        Layout { outputs }
    }
}
impl Layout {
    #[cfg(test)]
    pub fn single(w: i32, h: i32) -> Self {
        Self {
            outputs: vec![(Rect::new(0, 0, w, h), 0, vec![])],
        }
    }
    pub fn rectangles(&self) -> impl Iterator<Item = Rect> + '_ {
        self.outputs.iter().map(|v| v.0)
    }
    pub fn covers(&self, area: Rect) -> bool {
        if !area.valid() {
            return false;
        }
        let tiles: Vec<_> = self
            .rectangles()
            .filter_map(|m| m.intersect(area))
            .collect();
        if tiles.contains(&area) {
            return true;
        }
        let mut edges = vec![area.x, area.x + area.w];
        for r in &tiles {
            edges.extend([r.x, r.x + r.w]);
        }
        edges.sort_unstable();
        edges.dedup();
        // For every vertical strip, merge the Y intervals. Cloned monitors
        // must never count twice and conceal the presence of an uncovered gap.
        edges.windows(2).all(|xs| {
            let mut intervals: Vec<_> = tiles
                .iter()
                .filter(|r| r.x <= xs[0] && r.x + r.w >= xs[1])
                .map(|r| (r.y, r.y + r.h))
                .collect();
            intervals.sort_unstable();
            let mut end = area.y;
            for (a, b) in intervals {
                if a > end {
                    return false;
                }
                end = end.max(b);
            }
            end == area.y + area.h
        })
    }
    pub fn controls(&self, area: Rect, scale: f32, widths: &[f32], height: f32) -> Option<Rect> {
        let mut monitors: Vec<_> = self.rectangles().collect();
        // Start on the monitor with the largest overlap. Keep controls
        // wholly on one output, even with negative offsets or a gap.
        monitors.sort_by_key(|r| {
            std::cmp::Reverse(
                r.intersect(area)
                    .map_or(0, |part| i64::from(part.w) * i64::from(part.h)),
            )
        });
        for &width in widths {
            let w = (width * scale).ceil() as i32;
            let h = (height * scale).ceil() as i32;
            let gap = (8. * scale).ceil() as i32;
            for &m in &monitors {
                if m.w < w || m.h < h {
                    continue;
                }
                let x = (area.x + area.w - w).clamp(m.x, m.x + m.w - w);
                let y = area.y.clamp(m.y, m.y + m.h - h);
                for (x, y) in [
                    (x, area.y + area.h + gap),
                    (x, area.y - h - gap),
                    (area.x + area.w + gap, y),
                    (area.x - w - gap, y),
                ] {
                    let proposed = Rect::new(
                        x.clamp(m.x, m.x + m.w - w),
                        y.clamp(m.y, m.y + m.h - h),
                        w,
                        h,
                    );
                    if proposed.intersect(area).is_none() {
                        return Some(proposed);
                    }
                }
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn layout(items: &[Rect]) -> Layout {
        Layout {
            outputs: items.iter().copied().map(|r| (r, 0, vec![])).collect(),
        }
    }
    #[test]
    fn aligned_seams_are_covered_but_gaps_and_clones_are_not() {
        let a = Rect::new(0, 0, 640, 800);
        let b = Rect::new(640, 0, 640, 800);
        let part = Rect::new(265, 409, 926, 322);
        assert!(layout(&[a, b]).covers(part));
        assert!(!layout(&[a, a]).covers(part));
        assert!(!layout(&[a, Rect::new(641, 0, 640, 800)]).covers(part));
        assert!(!layout(&[a, Rect::new(640, 410, 640, 800)]).covers(part));
        assert!(
            layout(&[
                a,
                Rect::new(640, 0, 640, 601),
                Rect::new(640, 590, 640, 300)
            ])
            .covers(part)
        );
        let tool = layout(&[a, b])
            .controls(part, 1., &[724., 620., 420.], 56.)
            .unwrap();
        assert_eq!(tool.w, 620);
        assert_eq!(tool.intersect(b), Some(tool));
        assert_eq!(tool.intersect(part), None);
    }
    #[test]
    fn vertical_layout_and_an_empty_second_monitor() {
        let a = Rect::new(0, 0, 1920, 1080);
        let b = Rect::new(0, 1080, 1440, 900);
        let list = layout(&[a, b]);
        assert!(list.covers(Rect::new(150, 960, 400, 370)));
        assert!(!list.covers(Rect::new(1450, 960, 400, 370)));
        let bar = list.controls(a, 1.5, &[724., 620., 420.], 56.).unwrap();
        assert_eq!(b.intersect(bar), Some(bar));
        assert!(bar.intersect(a).is_none());
    }
}
