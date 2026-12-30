//! Pixel-space model. Preview and export share the same placements. Stepping
//! into free mode freezes the linear layout. Negative moves grow the canvas.
use crate::{
    document::{Pos, Rect, unique_id},
    export,
};
use anyhow::{Result, ensure};
use image::{Rgba, RgbaImage, imageops};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, sync::Arc};
pub type Guides = (Option<i32>, Option<i32>);
pub const MAX: usize = 32;
pub const BUDGET: usize = 160 * 1024 * 1024;
pub const COLORS: [(&str, u32); 9] = [
    ("透明", 0),
    ("白色", 0xffffff),
    ("雾灰", 0xe5ecf2),
    ("石墨", 0x243044),
    ("薄荷", 0xd0f1e8),
    ("晴空", 0xd3e9ff),
    ("紫藤", 0xe5dcfa),
    ("奶油", 0xffebca),
    ("蜜桃", 0xffd8d4),
];
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Row,
    Column,
    Free,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Align {
    Start,
    Center,
    End,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Style {
    pub mode: Mode,
    pub align: Align,
    pub gap: u16,
    pub pad: u16,
    pub bg: u8,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            mode: Mode::Column,
            align: Align::Center,
            gap: 12,
            pad: 16,
            bg: 1,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub label: String,
    pub x: i32,
    pub y: i32,
    pub zoom: u16,
    pub turn: u8,
}
#[derive(Clone)]
pub struct Piece {
    pub id: u64,
    pub src: Arc<RgbaImage>,
    pub item: Item,
    pub private: bool,
}
impl Piece {
    pub fn new(label: impl Into<String>, src: Arc<RgbaImage>, private: bool) -> Self {
        let label = label
            .into()
            .chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect();
        Self {
            id: unique_id(),
            src,
            item: Item {
                label,
                x: 0,
                y: 0,
                zoom: 100,
                turn: 0,
            },
            private,
        }
    }
    fn size(&self) -> Result<Pos> {
        let i = &self.item;
        ensure!(
            (5..=400).contains(&i.zoom)
                && i.turn < 4
                && i.x.unsigned_abs() <= 1_000_000
                && i.y.unsigned_abs() <= 1_000_000,
            "单图位置或缩放超出限制"
        );
        let (w, h) = self.src.dimensions();
        export::check_size(w, h)?;
        let scale = |n: u32| ((n * u32::from(i.zoom) + 50) / 100).max(1);
        let (w, h) = (scale(w), scale(h));
        export::check_size(w, h)?;
        Ok(if i.turn % 2 == 0 {
            (w as i32, h as i32)
        } else {
            (h as i32, w as i32)
        })
    }
    pub fn oriented(&self) -> Cow<'_, RgbaImage> {
        match self.item.turn {
            1 => Cow::Owned(imageops::rotate90(self.src.as_ref())),
            2 => Cow::Owned(imageops::rotate180(self.src.as_ref())),
            3 => Cow::Owned(imageops::rotate270(self.src.as_ref())),
            _ => Cow::Borrowed(self.src.as_ref()),
        }
    }
    pub fn scale_by(&mut self, delta: i32) {
        self.item.zoom = (i32::from(self.item.zoom) + delta).clamp(5, 400) as u16
    }
}
#[derive(Default, Clone)]
pub struct Board {
    pub style: Style,
    pub pieces: Vec<Piece>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub boxes: Vec<Rect>,
}
impl Board {
    pub fn private(&self) -> bool {
        self.pieces.iter().any(|p| p.private)
    }
    pub fn bytes(&self) -> usize {
        self.pieces.iter().map(|p| p.src.len()).sum()
    }
    pub fn append(&mut self, mut extra: Vec<Piece>) -> Result<()> {
        ensure!(!extra.is_empty(), "请选择要加入的图片");
        ensure!(self.pieces.len() + extra.len() <= MAX, "最多可放 32 张图");
        if self.style.mode == Mode::Free {
            let mut right = self
                .pieces
                .iter()
                .map(|p| p.item.x + p.size().unwrap_or_default().0)
                .max();
            for pic in &mut extra {
                pic.item.x = right.map_or(0, |n| n + i32::from(self.style.gap));
                pic.item.y = 0;
                right = Some(pic.item.x + pic.size()?.0)
            }
        }
        let count = self.pieces.len();
        self.pieces.extend(extra);
        if let Err(e) = self.layout() {
            self.pieces.truncate(count);
            return Err(e);
        }
        Ok(())
    }
    pub fn layout(&self) -> Result<Layout> {
        ensure!(!self.pieces.is_empty(), "先加入图片");
        ensure!(
            self.pieces.len() <= MAX && self.bytes() <= BUDGET,
            "素材超过 32 张或解码后超过 160 MiB"
        );
        let s = self.style;
        ensure!(
            s.gap <= 256 && s.pad <= 256 && (s.bg as usize) < COLORS.len(),
            "画布参数超出范围"
        );
        let sizes = self
            .pieces
            .iter()
            .map(Piece::size)
            .collect::<Result<Vec<_>>>()?;
        let width = sizes.iter().map(|p| p.0).max().unwrap();
        let height = sizes.iter().map(|p| p.1).max().unwrap();
        let adjust = |len: i32| match s.align {
            Align::Start => 0,
            Align::Center => len / 2,
            Align::End => len,
        };
        let mut cursor = 0;
        let mut boxes = vec![];
        for (pic, (w, h)) in self.pieces.iter().zip(sizes) {
            let (x, y) = match s.mode {
                Mode::Free => (pic.item.x, pic.item.y),
                Mode::Row => {
                    let p = (cursor, adjust(height - h));
                    cursor += w + i32::from(s.gap);
                    p
                }
                Mode::Column => {
                    let p = (adjust(width - w), cursor);
                    cursor += h + i32::from(s.gap);
                    p
                }
            };
            boxes.push(Rect { x, y, w, h })
        }
        let pad = i32::from(s.pad);
        let x0 = boxes.iter().map(|r| r.x).min().unwrap() - pad;
        let y0 = boxes.iter().map(|r| r.y).min().unwrap() - pad;
        for r in &mut boxes {
            r.x -= x0;
            r.y -= y0;
        }
        let width = (boxes.iter().map(|r| r.x + r.w).max().unwrap() + pad) as u32;
        let height = (boxes.iter().map(|r| r.y + r.h).max().unwrap() + pad) as u32;
        export::check_size(width, height)?;
        Ok(Layout {
            width,
            height,
            boxes,
        })
    }
    pub fn set_mode(&mut self, mode: Mode) {
        if self.style.mode != Mode::Free
            && mode == Mode::Free
            && let Ok(plan) = self.layout()
        {
            for (p, r) in self.pieces.iter_mut().zip(plan.boxes) {
                p.item.x = r.x - i32::from(self.style.pad);
                p.item.y = r.y - i32::from(self.style.pad)
            }
        }
        self.style.mode = mode
    }
    pub fn move_near(&mut self, index: usize, p: Pos, threshold: i32) -> Result<Guides> {
        ensure!(
            self.style.mode == Mode::Free && index < self.pieces.len(),
            "请先选中自由布局的图片"
        );
        let (w, h) = self.pieces[index].size()?;
        let best = |(delta, edge): (i32, i32), d: &mut Option<(i32, i32)>| {
            if threshold > 0
                && delta.abs() <= threshold
                && d.is_none_or(|(v, _)| delta.abs() < v.abs())
            {
                *d = Some((delta, edge))
            }
        };
        let (mut dx, mut dy) = (None, None);
        let gap = i32::from(self.style.gap);
        for (i, other) in self.pieces.iter().enumerate() {
            if i == index {
                continue;
            }
            let (ow, oh) = other.size()?;
            let x = other.item.x - p.0;
            let y = other.item.y - p.1;
            for d in [
                (x, 0),
                (x + ow - w, w),
                (x + ow / 2 - w / 2, w / 2),
                (x + ow + gap, 0),
                (x - w - gap, w),
            ] {
                best(d, &mut dx)
            }
            for d in [
                (y, 0),
                (y + oh - h, h),
                (y + oh / 2 - h / 2, h / 2),
                (y + oh + gap, 0),
                (y - h - gap, h),
            ] {
                best(d, &mut dy)
            }
        }
        let pic = &mut self.pieces[index].item;
        pic.x = p.0 + dx.unwrap_or_default().0;
        pic.y = p.1 + dy.unwrap_or_default().0;
        Ok((dx.map(|v| v.1), dy.map(|v| v.1)))
    }
    pub fn bake(&self) -> Result<RgbaImage> {
        let l = self.layout()?;
        let c = COLORS[self.style.bg as usize].1;
        let bg = Rgba([
            (c >> 16) as u8,
            (c >> 8) as u8,
            c as u8,
            if c == 0 { 0 } else { 255 },
        ]);
        let mut out = RgbaImage::from_pixel(l.width, l.height, bg);
        for (pic, r) in self.pieces.iter().zip(l.boxes) {
            let mut layer = pic.oriented();
            if pic.item.zoom != 100 {
                layer = Cow::Owned(export::resize_alpha(&layer, r.w as u32, r.h as u32));
            }
            imageops::overlay(&mut out, layer.as_ref(), i64::from(r.x), i64::from(r.y))
        }
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn data() -> Board {
        let mut board = Board::default();
        board.style.bg = 0;
        board.style.pad = 4;
        board.style.gap = 3;
        board
            .append(vec![
                Piece::new(
                    "a",
                    Arc::new(RgbaImage::from_pixel(22, 16, Rgba([222, 0, 0, 255]))),
                    false,
                ),
                Piece::new(
                    "b",
                    Arc::new(RgbaImage::from_pixel(9, 8, Rgba([0, 110, 0, 255]))),
                    false,
                ),
            ])
            .unwrap();
        board
    }
    #[test]
    fn order_alignment_rotation_transparency_and_scale() {
        let mut b = data();
        let out = b.bake().unwrap();
        assert_eq!(out.dimensions(), (30, 35));
        assert_eq!(out[(4, 4)][0], 222);
        assert_eq!(out[(9, 23)][3], 0);
        assert_eq!(out[(10, 23)][1], 110);
        b.style.align = Align::End;
        b.set_mode(Mode::Row);
        b.pieces[1].scale_by(50);
        b.pieces[1].item.turn = 1;
        let plan = b.layout().unwrap();
        assert_eq!(plan.boxes[1], Rect::new(29, 6, 12, 14));
        assert_eq!(b.bake().unwrap().dimensions(), (45, 24));
        b.set_mode(Mode::Free);
        assert_eq!(plan, b.layout().unwrap())
    }
    #[test]
    fn negative_free_positions_snap_toggle_and_occlusion() {
        let mut b = data();
        b.set_mode(Mode::Free);
        assert_eq!(b.move_near(1, (-11, 1), 2).unwrap(), (Some(9), Some(0)));
        assert_eq!(b.pieces[1].item.x, -12);
        let out = b.bake().unwrap();
        assert_eq!(out.dimensions(), (42, 24));
        assert_eq!(out[(4, 4)][1], 110);
        assert_eq!(out[(16, 4)][0], 222);
        assert_eq!(b.move_near(1, (6, 4), 2).unwrap(), (Some(4), Some(4)));
        assert_eq!(b.move_near(1, (14, 7), 2).unwrap(), (Some(9), Some(8)));
        assert_eq!(b.move_near(1, (1, 1), 0).unwrap(), (None, None));
        assert_eq!(b.bake().unwrap()[(5, 5)][1], 110);
        b.pieces.swap(0, 1);
        assert_eq!(b.bake().unwrap()[(5, 5)][0], 222);
    }
    #[test]
    fn invalid_insert_does_not_partially_replace_the_scene() {
        let mut b = data();
        let p = b.pieces[0].clone();
        assert!(b.append(vec![p; MAX]).is_err());
        assert_eq!(b.pieces.len(), 2);
        b.set_mode(Mode::Free);
        b.pieces[1].item.x = 120000;
        assert!(b.layout().is_err());
    }
}
