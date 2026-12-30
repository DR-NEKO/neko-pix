//! Selection arithmetic is shared by click, drag, replay and numeric input.
use crate::document::{Pos, Rect};
use image::RgbaImage;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    Window,
    Content,
    Monitor,
    Desktop,
}
impl Scope {
    pub fn next(self) -> Self {
        match self {
            Self::Window => Self::Content,
            Self::Content => Self::Monitor,
            Self::Monitor => Self::Desktop,
            Self::Desktop => Self::Window,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Window => "窗口",
            Self::Content => "控件",
            Self::Monitor => "当前屏",
            Self::Desktop => "桌面",
        }
    }
}

#[derive(Clone, Default)]
pub struct Targets {
    pub paste: Option<crate::xdesktop::paste::Target>,
    pub windows: Vec<(u32, Rect)>,
    regions: crate::xdesktop::HitRegions,
    pub screens: Vec<Rect>,
    pub scope: Scope,
    pub cycle: Vec<Rect>,
    pub index: usize,
    pub last: Option<Pos>,
}
impl Targets {
    pub fn new(d: &crate::xdesktop::Desktop) -> Self {
        let screens = d.monitors();
        let (windows, regions) = d.capture_windows(&screens);
        Self {
            paste: d.return_target(),
            windows,
            regions,
            screens,
            ..Default::default()
        }
    }
    pub fn monitor(&self, point: Pos, area: Rect) -> Rect {
        self.screens
            .iter()
            .find(|r| r.contains(point))
            .and_then(|r| r.intersect(area))
            .unwrap_or(area)
    }
    fn window_at(&self, p: Pos) -> Option<&(u32, Rect)> {
        self.windows
            .iter()
            .find(|(id, r)| r.contains(p) && self.regions.contains(*id, p))
    }
    pub fn top(&self, p: Pos, area: Rect) -> Rect {
        self.window_at(p)
            .and_then(|(_, r)| r.intersect(area))
            .unwrap_or_else(|| self.monitor(p, area))
    }
    pub fn current(&self, p: Pos, area: Rect) -> Rect {
        if let Some(r) = self.cycle.get(self.index).filter(|r| r.contains(p)) {
            return *r;
        }
        match self.scope {
            Scope::Window | Scope::Content => self.top(p, area),
            Scope::Monitor => self.monitor(p, area),
            Scope::Desktop => area,
        }
    }
    pub fn moved(&mut self, p: Pos) {
        if self
            .last
            .is_some_and(|(x, y)| (p.0 - x).abs() + (p.1 - y).abs() > 4)
        {
            self.cycle.clear();
            self.last = None;
            self.index = 0;
        }
    }
    pub fn inspect(&mut self, p: Pos, image: &RgbaImage, d: &crate::xdesktop::Desktop, step: i32) {
        let area = Rect::of(image);
        self.moved(p);
        if self.cycle.is_empty() {
            self.last = Some(p);
            let top = self.top(p, area);
            let mut choices = Vec::new();
            if let Some((id, _)) = self.window_at(p) {
                choices.extend(
                    d.child_bounds(*id, p)
                        .into_iter()
                        .filter_map(|r| r.intersect(top)),
                );
            }
            if let Some(r) = flat_region(image, top, p) {
                choices.push(r)
            }
            choices.extend([top, self.monitor(p, area), area]);
            choices.retain(|r| r.contains(p));
            choices.sort_by_key(|r| i64::from(r.w) * i64::from(r.h));
            choices.dedup();
            self.index = if self.scope == Scope::Content {
                0
            } else {
                let current = self.current(p, area);
                choices.iter().position(|r| r == &current).unwrap_or(0)
            };
            self.cycle = choices;
        }
        let count = self.cycle.len();
        if count > 0 {
            self.index = (self.index as i32 + step).rem_euclid(count as i32) as usize;
        }
    }
}

/// Suggest a uniformly colored control under the pointer, tolerating text
/// inside it. This is only a suggestion and never affects free-hand dragging.
fn flat_region(img: &RgbaImage, area: Rect, p: Pos) -> Option<Rect> {
    if !area.contains(p) {
        return None;
    }
    let color = |(x, y): Pos| img[(x as u32, y as u32)].0;
    let mut samples = Vec::with_capacity(49);
    for y in -3..=3 {
        for x in -3..=3 {
            let at = (p.0 + x * 4, p.1 + y * 4);
            if area.contains(at) {
                samples.push(color(at))
            }
        }
    }
    samples.sort_unstable();
    let bg = samples[samples.len() / 2];
    let similar = |at| {
        area.contains(at)
            && color(at)[..3]
                .iter()
                .zip(bg)
                .all(|(v, b)| v.abs_diff(b) <= 6)
    };
    let sweep = |axis: usize, dir: i32| {
        let mut coord = [p.0, p.1][axis];
        let mut edge = coord;
        let mut gaps = 0;
        while gaps <= 3 {
            coord += dir;
            let mut hits = 0;
            for i in [-10, -6, -3, 0, 3, 6, 10] {
                let at = if axis == 0 {
                    (coord, p.1 + i)
                } else {
                    (p.0 + i, coord)
                };
                hits += i32::from(similar(at));
            }
            if hits >= 3 {
                edge = coord;
                gaps = 0
            } else {
                gaps += 1
            }
        }
        edge
    };
    let x = sweep(0, -1);
    let y = sweep(1, -1);
    let r = Rect::new(x, y, sweep(0, 1) - x + 1, sweep(1, 1) - y + 1);
    (r.w >= 14 && r.h >= 12 && r != area).then_some(r)
}

/// Dragging away from an anchor uses exclusive bottom/right edges.
pub fn constrained(start: Pos, p: Pos, area: Rect, ratio: Option<(i32, i32)>) -> Rect {
    let p = area.restrict(p);
    let Some((w, h)) = ratio else {
        return Rect::from_points(start, p);
    };
    let (dx, dy) = (p.0 - start.0, p.1 - start.1);
    let ax = if dx < 0 {
        start.0 - area.x
    } else {
        area.x + area.w - start.0
    };
    let ay = if dy < 0 {
        start.1 - area.y
    } else {
        area.y + area.h - start.1
    };
    let scale = (dx.abs() as f64 / w as f64)
        .max(dy.abs() as f64 / h as f64)
        .min(ax as f64 / w as f64)
        .min(ay as f64 / h as f64);
    let dim =
        |v: i32, d: i32| (v as f64 * scale).round().max(1.) as i32 * if d < 0 { -1 } else { 1 };
    Rect::from_points(start, (start.0 + dim(w, dx), start.1 + dim(h, dy)))
}
pub fn resize(r: Rect, i: usize, p: Pos, area: Rect, ratio: Option<(i32, i32)>) -> Rect {
    let Some((w, h)) = ratio else {
        return r.resize(i, p);
    };
    let anchor = r.anchors()[(i + 4) % 8];
    if i % 2 == 0 {
        return constrained(anchor, p, area, ratio);
    }
    let mut target = r.resize(i, p);
    if i == 1 || i == 5 {
        let width = 2 * (anchor.0 - area.x).min(area.x + area.w - anchor.0);
        target.h = target
            .h
            .min((width as f64 * h as f64 / w as f64).round() as i32)
            .max(1);
        target.w = (target.h as f64 * w as f64 / h as f64).round().max(1.) as i32;
        target.x = anchor.0 - target.w / 2;
        target.y = if p.1 < anchor.1 {
            anchor.1 - target.h
        } else {
            anchor.1
        };
    } else {
        let height = 2 * (anchor.1 - area.y).min(area.y + area.h - anchor.1);
        target.w = target
            .w
            .min((height as f64 * w as f64 / h as f64).round() as i32)
            .max(1);
        target.h = (target.w as f64 * h as f64 / w as f64).round().max(1.) as i32;
        target.y = anchor.1 - target.h / 2;
        target.x = if p.0 < anchor.0 {
            anchor.0 - target.w
        } else {
            anchor.0
        };
    }
    target
}
pub fn align(start: Pos, p: Pos) -> Pos {
    let (dx, dy) = ((p.0 - start.0) as f32, (p.1 - start.1) as f32);
    let unit = std::f32::consts::FRAC_PI_4;
    let a = (dy.atan2(dx) / unit).round() * unit;
    let len = dx * a.cos() + dy * a.sin();
    (
        start.0 + (len * a.cos()).round() as i32,
        start.1 + (len * a.sin()).round() as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reverse_lock_clamped_to_screen() {
        let a = Rect::new(0, 0, 800, 600);
        assert_eq!(
            constrained((400, 225), (20, 10), a, Some((16, 9))),
            Rect::new(18, 10, 382, 215)
        );
        assert_eq!(
            constrained((100, 200), (42, 480), a, Some((1, 1))),
            Rect::new(0, 200, 100, 100)
        );
        let r = Rect::new(100, 100, 100, 50);
        assert_eq!(
            resize(r, 3, (230, 130), a, Some((2, 1))),
            Rect::new(100, 93, 130, 65)
        );
        assert_eq!(align((5, 6), (41, 7)), (41, 6));
    }
    #[test]
    fn hover_detects_card_around_text() {
        let mut img = RgbaImage::new(260, 200);
        for y in 22..122 {
            for x in 8..244 {
                img[(x, y)] = image::Rgba([255; 4])
            }
        }
        for x in 30..177 {
            img[(x, 58)] = image::Rgba([12, 24, 33, 255])
        }
        let r = Rect::new(8, 22, 236, 100);
        assert_eq!(flat_region(&img, Rect::of(&img), (140, 58)), Some(r));
    }
}

/// Starting in the extreme corner of the whole desktop is a common
/// way to start a fresh capture. All actual window corners stay resizable.
pub fn candidate_edge(r: Rect, p: Pos, area: Rect, gap: i32) -> Option<usize> {
    if r == area
        && (p.0 == area.x || p.0 == area.x + area.w - 1)
        && (p.1 == area.y || p.1 == area.y + area.h - 1)
    {
        return None;
    }
    handle(r, p, gap)
}

/// Hit-test an entire edge. Use the nearest side on narrow selections, so
/// crossing through the opposite edge doesn't leave a dead resize handle.
pub fn handle(r: Rect, p: Pos, gap: i32) -> Option<usize> {
    let (l, t) = (p.0 - r.x, p.1 - r.y);
    let (u, v) = (r.w - l, r.h - t);
    if [l, t, u, v].iter().any(|&d| d < -gap) {
        return None;
    }
    let closest = |a: i32, b: i32| {
        if a.abs().min(b.abs()) > gap {
            0
        } else if a.abs() <= b.abs() {
            -1
        } else {
            1
        }
    };
    match (closest(l, u), closest(t, v)) {
        (-1, -1) => Some(0),
        (0, -1) => Some(1),
        (1, -1) => Some(2),
        (1, 0) => Some(3),
        (1, 1) => Some(4),
        (0, 1) => Some(5),
        (-1, 1) => Some(6),
        (-1, 0) => Some(7),
        _ => None,
    }
}

/// A physical pointer never reaches the exclusive right or bottom boundary.
/// Snap only the outermost pixel and only for rectangular selection geometry.
pub fn boundary(p: Pos, area: Rect) -> Pos {
    let (x, y) = area.restrict(p);
    let edge = |at: i32, end: i32| if at == end - 1 { end } else { at };
    (edge(x, area.x + area.w), edge(y, area.y + area.h))
}

pub fn offset(start: Pos, p: Pos, axis: bool) -> Pos {
    let (x, y) = (p.0 - start.0, p.1 - start.1);
    if !axis {
        (x, y)
    } else if x.abs() >= y.abs() {
        (x, 0)
    } else {
        (0, y)
    }
}

/// Preserve the doubled centre (including half pixels) while resizing.
/// Enforce bounds on both sides instead of clipping the moving side alone.
pub fn centered(r: Rect, index: usize, p: Pos, area: Rect, ratio: Option<Pos>) -> Rect {
    let (x, y) = (2 * r.x + r.w, 2 * r.y + r.h);
    let max_w = (x - 2 * area.x).min(2 * (area.x + area.w) - x);
    let max_h = (y - 2 * area.y).min(2 * (area.y + area.h) - y);
    let vertical = matches!(index, 1 | 5);
    let horizontal = matches!(index, 3 | 7);
    let mut w = if vertical { r.w } else { (2 * p.0 - x).abs() };
    let mut h = if horizontal { r.h } else { (2 * p.1 - y).abs() };
    if let Some((a, b)) = ratio {
        let sw = if vertical {
            0.
        } else {
            f64::from(w) / f64::from(a)
        };
        let sh = if horizontal {
            0.
        } else {
            f64::from(h) / f64::from(b)
        };
        let s = sw
            .max(sh)
            .min(f64::from(max_w) / f64::from(a))
            .min(f64::from(max_h) / f64::from(b));
        w = (s * f64::from(a)).round() as i32;
        h = (s * f64::from(b)).round() as i32;
    }
    let size = |v: i32, limit: i32| {
        let n = v.clamp(1, limit);
        (n + ((limit - n) & 1)).min(limit)
    };
    let (w, h) = (size(w, max_w), size(h, max_h));
    Rect::new((x - w) / 2, (y - h) / 2, w, h)
}

pub fn adjust_edge(r: Rect, direction: Pos, expand: bool, area: Rect) -> Rect {
    let mut out = r;
    let m = if expand { 1 } else { -1 };
    if direction.0 != 0 {
        if direction.0 < 0 {
            out.x -= m;
        }
        out.w += m;
    } else {
        if direction.1 < 0 {
            out.y -= m;
        }
        out.h += m;
    }
    if out.intersect(area) == Some(out) {
        out
    } else {
        r
    }
}

pub fn wheel(r: Rect, more: bool, area: Rect, lock: Option<Pos>) -> Rect {
    let step = if more { 1 } else { -1 };
    let dw = if lock.is_some() {
        ((r.w as f32 * 0.025).round() as i32).max(1)
    } else {
        1
    };
    let dh = if lock.is_some() {
        ((r.h as f32 * 0.025).round() as i32).max(1)
    } else {
        1
    };
    centered(
        r,
        4,
        (
            r.x + r.w + step * dw.min((r.w - 1) / 2).max(i32::from(more)),
            r.y + r.h + step * dh.min((r.h - 1) / 2).max(i32::from(more)),
        ),
        area,
        lock,
    )
}

#[cfg(test)]
mod precision {
    use super::*;
    const SCREEN: Rect = Rect {
        x: 0,
        y: 0,
        w: 1280,
        h: 800,
    };
    #[test]
    fn unconfirmed_candidate_edges_have_no_gaps() {
        let r = Rect::new(80, 70, 200, 100);
        for x in 80..=280 {
            assert!(candidate_edge(r, (x, 70), SCREEN, 6).is_some());
            assert!(candidate_edge(r, (x, 170), SCREEN, 6).is_some());
        }
        for y in 70..=170 {
            assert!(candidate_edge(r, (80, y), SCREEN, 6).is_some());
            assert!(candidate_edge(r, (280, y), SCREEN, 6).is_some());
        }
        assert_eq!(candidate_edge(r, (280, 170), SCREEN, 6), Some(4));
        assert_eq!(candidate_edge(r, (284, 111), SCREEN, 6), Some(3));
        assert_eq!(candidate_edge(r, (286, 125), SCREEN, 6), Some(3));
        assert_eq!(candidate_edge(r, (287, 124), SCREEN, 6), None);
        assert_eq!(candidate_edge(r, (107, 80), SCREEN, 6), None);
        assert_eq!(candidate_edge(SCREEN, (0, 0), SCREEN, 6), None);
        assert_eq!(candidate_edge(SCREEN, (85, 0), SCREEN, 6), Some(1));
    }
    #[test]
    fn hits_between_handles_without_stealing_interior() {
        let r = Rect::new(31, 47, 600, 200);
        assert_eq!(handle(r, (159, 45), 5), Some(1));
        assert_eq!(handle(r, (630, 233), 5), Some(3));
        assert_eq!(handle(r, (632, 243), 5), Some(4));
        assert_eq!(handle(r, (624, 171), 5), None);
        assert_eq!(handle(r, (640, 245), 5), None);
        assert_eq!(boundary((1279, 799), SCREEN), (1280, 800));
        assert_eq!(boundary((535, 700), SCREEN), (535, 700));
        assert_eq!(offset((240, 280), (200, 350), true), (0, 70));
    }
    #[test]
    fn symmetry_square_and_bounds() {
        let r = Rect::new(200, 150, 401, 201);
        let check = |out: Rect| {
            assert_eq!(out.intersect(SCREEN), Some(out));
            assert_eq!(out.x * 2 + out.w, 801);
            assert_eq!(out.y * 2 + out.h, 501);
        };
        for i in 0..8 {
            for p in [(0, 0), (1200, 780), (400, 250), (902, 14)] {
                check(centered(r, i, p, SCREEN, None));
                let square = centered(r, i, p, SCREEN, Some((1, 1)));
                check(square);
                assert_eq!(square.w, square.h);
            }
        }
        assert_eq!(
            centered(r, 3, (681, 177), SCREEN, None),
            Rect::new(120, 150, 561, 201)
        );
        assert_eq!(wheel(wheel(r, true, SCREEN, None), false, SCREEN, None), r);
        assert_eq!(
            adjust_edge(r, (-1, 0), true, SCREEN),
            Rect::new(199, 150, 402, 201)
        );
        assert_eq!(
            adjust_edge(r, (0, -1), false, SCREEN),
            Rect::new(200, 151, 401, 200)
        );
        assert_eq!(adjust_edge(SCREEN, (1, 0), true, SCREEN), SCREEN);
    }
}
