//! A document stores geometry in source pixels. The renderer uses the same
//! layers for live preview, pin re-editing, OCR, copy and file output.
mod fonts;
mod geometry;
mod model;
mod raster;
mod vector;
use crate::document::Pos;
use ab_glyph::{Font, ScaleFont, point};
pub(crate) use fonts::font;
pub use fonts::font_families;
use image::{Rgba, RgbaImage};
use imageproc::drawing::draw_filled_circle_mut;
pub use model::Annotations;

pub type Color = [u8; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    Move,
    Rect,
    Ellipse,
    Arrow,
    Pen,
    Highlight,
    Text,
    Number,
    Mask,
    Pixelate,
    Line,
    Polyline,
    Blur,
    Eraser,
    Spot,
    Loupe,
    Stamp,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Typeface {
    #[default]
    Sans,
    Mono,
    Serif,
    Custom(usize),
}
impl Typeface {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sans => "黑体",
            Self::Mono => "等宽",
            Self::Serif => "衬线",
            Self::Custom(index) => font_families().get(index).map_or("黑体", String::as_str),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Geometry {
    #[default]
    Rect,
    Round,
    Triangle,
    Diamond,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub color: Color,
    pub width: u32,
    pub filled: bool,
    pub line: LineStyle,
    pub geometry: Geometry,
    pub radius: u32,
    /// When filled, None uses the primary ink alone. A second ink preserves the stroke.
    pub fill_ink: Option<Color>,
    pub size: u32,
    pub family: Typeface,
    pub bold: bool,
    pub outline: u32,
    pub outline_color: Color,
}
impl Style {
    pub fn new(color: Color, width: u32) -> Self {
        let width = width.clamp(1, 128);
        Self {
            color,
            width,
            filled: false,
            line: LineStyle::Solid,
            geometry: Geometry::Rect,
            radius: 16,
            fill_ink: None,
            size: (14 + width * 3).min(160),
            family: Typeface::Sans,
            bold: false,
            outline: 0,
            outline_color: [255; 4],
        }
    }
}
impl Default for Style {
    fn default() -> Self {
        Self::new([255, 85, 79, 255], 3)
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub tool: Tool,
    points: Vec<Pos>,
    pub style: Style,
    pub text: String,
    raster: Option<std::sync::Arc<RgbaImage>>,
}

pub(crate) fn text(img: &mut RgbaImage, pos: Pos, label: &str, size: f32, color: Color) {
    draw_text(
        img,
        pos,
        label,
        Style {
            size: size as u32,
            color,
            ..Style::default()
        },
    );
}

pub fn measure_label(label: &str, px: f32) -> (u32, u32) {
    let (w, h) = text_size(
        label,
        Style {
            size: px as u32,
            ..Style::default()
        },
    );
    (w as u32, h as u32)
}

// The anchor is the outer corner, including any negative side bearings,
// outline and background. Opening an existing label for editing uses this
// same corner, so repeated edits do not shift the text.
struct TextBox {
    size: Pos,
    origin: Pos,
}

fn layout_text(
    label: &str,
    style: Style,
    run: &fonts::Run,
    mut visit: impl FnMut(ab_glyph::OutlinedGlyph, u32),
) -> TextBox {
    let size = style.size.clamp(1, 512) as f32;
    let mut left = 0;
    let mut top = 0;
    let mut right = 1;
    let mut bottom = 1;
    for (row, line) in label.split('\n').enumerate() {
        let y = row as f32 * size * 1.2;
        let mut x = 0.;
        for ch in line.chars() {
            match ch {
                '\t' => {
                    x += size * 2.;
                    continue;
                }
                '\r' => continue,
                _ => {}
            }
            let Some((font, extra)) = run.glyph(ch) else {
                continue;
            };
            let scaled = font.as_scaled(size);
            let mut glyph = scaled.scaled_glyph(ch);
            glyph.position = point(x, y + scaled.ascent());
            x += scaled.h_advance(glyph.id);
            if let Some(outline) = font.outline_glyph(glyph) {
                let px = outline.px_bounds();
                left = left.min(px.min.x as i32);
                top = top.min(px.min.y as i32);
                right = right.max((px.max.x as i32).saturating_add(extra as i32));
                bottom = bottom.max(px.max.y as i32);
                visit(outline, extra);
            }
        }
        right = right.max(x.ceil() as i32);
        bottom = bottom.max((y + size).ceil() as i32);
    }
    let radius = style.outline.min(8) as i32;
    let (pad_x, pad_y) = if style.filled {
        (radius + 5, radius + 3)
    } else {
        (radius, radius)
    };
    TextBox {
        size: (
            right.saturating_sub(left).saturating_add(2 * pad_x),
            bottom.saturating_sub(top).saturating_add(2 * pad_y),
        ),
        origin: (pad_x - left, pad_y - top),
    }
}

fn text_size(label: &str, style: Style) -> Pos {
    layout_text(label, style, &fonts::Run::new(style), |_, _| {}).size
}

// A maximum filter preserves anti-aliased edges. Alternate square and
// diamond steps to round off the corners without blending overlapping ink.
fn dilate(mask: &[u8], w: usize, radius: u32) -> Vec<u8> {
    let mut src = mask.to_vec();
    let mut dst = vec![0; src.len()];
    for step in 0..radius {
        for (i, px) in dst.iter_mut().enumerate() {
            let x = i % w;
            let lo = i - usize::from(x > 0);
            let hi = i + usize::from(x + 1 < w);
            let mut a = src[lo].max(src[i]).max(src[hi]);
            let mut include = |j: usize| {
                a = a.max(src[j]);
                if step % 2 == 1 {
                    a = a.max(src[j - (i - lo)]).max(src[j + (hi - i)]);
                }
            };
            if i >= w {
                include(i - w);
            }
            if i + w < src.len() {
                include(i + w);
            }
            *px = a;
        }
        std::mem::swap(&mut src, &mut dst);
    }
    src
}

fn draw_text(img: &mut RgbaImage, pos: Pos, label: &str, style: Style) {
    let run = fonts::Run::new(style);
    let layout = layout_text(label, style, &run, |_, _| {});
    let radius = style.outline.min(8) as i32;
    // Only allocate pixels that could reach the canvas. Keep a narrow halo
    // for strokes of glyphs just outside an edge after a crop.
    let left = pos.0.max(-radius);
    let top = pos.1.max(-radius);
    let right = pos
        .0
        .saturating_add(layout.size.0)
        .min(img.width() as i32 + radius);
    let bottom = pos
        .1
        .saturating_add(layout.size.1)
        .min(img.height() as i32 + radius);
    if right <= left || bottom <= top {
        return;
    }
    let w = (right - left) as usize;
    let h = (bottom - top) as usize;
    if style.filled {
        let [r, g, b, _] = style.color;
        let dark = 3 * u32::from(r) + 6 * u32::from(g) + u32::from(b) > 1560;
        let paper = if dark { [25, 34, 45, 255] } else { [255; 4] };
        imageproc::drawing::draw_filled_rect_mut(
            img,
            imageproc::rect::Rect::at(left, top).of_size(w as u32, h as u32),
            Rgba(paper),
        );
    }
    let mut mask = vec![0u8; w * h];
    layout_text(label, style, &run, |glyph, extra| {
        let px = glyph.px_bounds();
        let x0 = pos.0 - left + layout.origin.0 + px.min.x as i32;
        let y0 = pos.1 - top + layout.origin.1 + px.min.y as i32;
        if x0 >= w as i32
            || y0 >= h as i32
            || x0 + px.width() as i32 + extra as i32 <= 0
            || y0 + px.height() as i32 <= 0
        {
            return;
        }
        glyph.draw(|dx, dy, alpha| {
            let y = (y0 + dy as i32) as usize;
            if y >= h {
                return;
            }
            let a = (alpha * 255.).round() as u8;
            let x = x0 + dx as i32;
            for i in x..=x + extra as i32 {
                if (i as usize) < w {
                    let byte = &mut mask[y * w + i as usize];
                    *byte = (*byte).max(a);
                }
            }
        });
    });
    let edge = (radius > 0 && style.outline_color[3] > 0).then(|| dilate(&mask, w, radius as u32));
    let fill = style.color;
    let stroke = style.outline_color;
    for (i, &a) in mask.iter().enumerate() {
        let x = (left + (i % w) as i32) as u32;
        let y = (top + (i / w) as i32) as u32;
        // Separate fill and stroke coverage before blending. Otherwise an
        // opaque outline beneath translucent letters changes their color.
        let body = u32::from(a) * u32::from(fill[3]);
        let border = edge
            .as_ref()
            .map_or(0, |e| u32::from(e[i] - a) * u32::from(stroke[3]));
        let alpha = body + border;
        if alpha == 0 {
            continue;
        }
        if let Some(dst) = img.get_pixel_mut_checked(x, y) {
            let mut ink = Rgba(fill);
            if border != 0 {
                for c in 0..3 {
                    ink[c] =
                        ((body * u32::from(fill[c]) + border * u32::from(stroke[c]) + alpha / 2)
                            / alpha) as u8;
                }
            }
            ink[3] = ((alpha + 127) / 255) as u8;
            composite(dst, ink);
        }
    }
}

/// Integer source-over preserves opaque screenshot alpha, including at
/// partially covered edges. Retain straight alpha for transparent pins too.
fn composite(dst: &mut Rgba<u8>, src: Rgba<u8>) {
    let a = u32::from(src[3]);
    if a == 0 {
        return;
    }
    if a == 255 || dst[3] == 0 {
        *dst = src;
        return;
    }
    let front = 255 * a;
    let back = u32::from(dst[3]) * (255 - a);
    let total = front + back;
    for c in 0..3 {
        dst[c] = ((u32::from(src[c]) * front + u32::from(dst[c]) * back + total / 2) / total) as u8;
    }
    dst[3] = ((total + 127) / 255) as u8;
}

fn badge(img: &mut RgbaImage, pos: Pos, label: &str, width: f32, color: Color) {
    let size = 14.0 + width * 2.0;
    let advance = font(false).map_or(size, |f| {
        let scaled = f.as_scaled(size);
        label
            .chars()
            .map(|ch| scaled.h_advance(f.glyph_id(ch)))
            .sum::<f32>()
    });
    let radius = (advance.max(size) / 2.0).ceil() as i32 + 3;
    draw_filled_circle_mut(img, pos, radius + 2, Rgba([255; 4]));
    draw_filled_circle_mut(img, pos, radius, Rgba(color));
    let light = u32::from(color[0]) * 3 + u32::from(color[1]) * 6 + u32::from(color[2]) > 1500;
    let ink = if light { [0, 0, 0, 255] } else { [255; 4] };
    text(
        img,
        (
            pos.0 - (advance / 2.0).round() as i32,
            pos.1 - size as i32 / 2,
        ),
        label,
        size,
        ink,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = [230, 40, 30, 255];
    const WHITE: Color = [255; 4];

    fn sample(secret: Color) -> RgbaImage {
        RgbaImage::from_fn(64, 48, |x, y| {
            if (10..20).contains(&x) && (10..20).contains(&y) {
                Rgba(secret)
            } else if (x + y) % 2 == 0 {
                Rgba(WHITE)
            } else {
                Rgba([100, 100, 100, 255])
            }
        })
    }

    #[test]
    fn opaque_masks_protect_mosaic_samples_in_both_orders() {
        let a = sample(RED);
        let b = sample([0, 255, 0, 128]);
        for order in [[Tool::Mask, Tool::Pixelate], [Tool::Pixelate, Tool::Mask]] {
            let mut marks = Annotations::default();
            for tool in order {
                if tool == Tool::Pixelate {
                    marks.begin(tool, (-4, -2), RED, 4);
                    marks.finish((40, 40));
                } else {
                    marks.begin(tool, (19, 19), [1, 2, 3, 0], 1);
                    marks.update((10, 10));
                    assert_eq!(marks.render(&a), marks.render(&b), "preview");
                    marks.finish((10, 10));
                }
            }
            let output = marks.render(&a);
            assert_eq!(
                output,
                marks.render(&b),
                "masked pixels affected nearby blocks"
            );
            assert_eq!(output[(0, 0)], output[(1, 0)]);
            assert_eq!(output[(60, 40)], a[(60, 40)]);
            marks.begin(Tool::Pen, (0, 15), WHITE, 20);
            marks.finish((40, 15));
            let result = marks.render(&a);
            for y in 10..20 {
                for x in 10..20 {
                    assert_eq!(result[(x, y)], Rgba([1, 2, 3, 255]));
                }
            }
        }
    }

    #[test]
    fn history_survives_recropping_cancellation_and_pin_cloning() {
        let src = sample(WHITE);
        let mut marks = Annotations::default();
        marks.begin(Tool::Mask, (2, 2), RED, 2);
        marks.finish((1, 1));
        let pin = marks.clone();
        marks.undo();
        assert!(marks.is_empty() && marks.can_redo());
        marks.begin(Tool::Pen, (2, 0), RED, 2);
        marks.cancel();
        marks.translate((30, 12));
        marks.redo();
        assert_eq!(marks.render(&src)[(31, 13)], Rgba(RED));
        assert_eq!(pin.render(&src)[(1, 1)], Rgba(RED));
        marks.undo();
        marks.add_text((0, 0), "x".into(), RED, 1);
        assert!(marks.can_undo() && !marks.can_redo());
        marks.clear();
        assert!(marks.is_empty() && !marks.can_undo() && !marks.can_redo());
    }

    #[test]
    fn highlighter_blends_only_once_per_stroke() {
        let src = RgbaImage::from_pixel(64, 48, Rgba(WHITE));
        let mut marks = Annotations::default();
        marks.begin(Tool::Highlight, (10, 10), RED, 3);
        marks.update((40, 10));
        let once = marks.render(&src);
        assert_ne!(once[(20, 10)], Rgba(WHITE));
        assert_ne!(once[(20, 10)], Rgba(RED));
        marks.finish((10, 10));
        assert_eq!(once, marks.render(&src));
    }

    #[test]
    fn local_drafts_and_completed_masks_match_full_render() {
        let base = RgbaImage::from_pixel(800, 600, Rgba(WHITE));
        let area = crate::document::Rect::of(&base);
        for tool in [
            Tool::Arrow,
            Tool::Rect,
            Tool::Pen,
            Tool::Line,
            Tool::Highlight,
            Tool::Mask,
        ] {
            let mut a = Annotations::default();
            a.begin(Tool::Mask, (310, 220), [7, 11, 19, 255], 3);
            a.finish((425, 263));
            a.translate((13, -17));
            let mut visible = a.render(&base);
            a.begin(tool, (283, 160), RED, 6);
            a.update((458, 274));
            let part = a.preview_region(area).unwrap();
            assert!(part.w * part.h < area.w * area.h / 4);
            let mut local = a.snapshot();
            local.translate((-part.x, -part.y));
            let patch = local.render(&part.crop(&base));
            image::imageops::replace(&mut visible, &patch, i64::from(part.x), i64::from(part.y));
            assert!(visible == a.render(&base), "{tool:?}");
        }
    }

    #[test]
    fn previews_match_final_pixels_and_undo_returns_to_source() {
        let src = sample(WHITE);
        for tool in [
            Tool::Rect,
            Tool::Ellipse,
            Tool::Arrow,
            Tool::Pen,
            Tool::Number,
        ] {
            let mut marks = Annotations::default();
            marks.begin(tool, (-3, 8), RED, 3);
            marks.update((38, 34));
            let preview = marks.render(&src);
            assert_ne!(preview, src, "{tool:?}");
            marks.finish((38, 34));
            assert_eq!(marks.render(&src), preview);
            marks.undo();
            assert_eq!(marks.render(&src), src);
        }
    }

    #[test]
    fn local_fonts_render_distinct_glyphs_when_available() {
        let src = RgbaImage::from_pixel(96, 48, Rgba(WHITE));
        let render = |s: &str| {
            let mut marks = Annotations::default();
            marks.add_text((0, 0), s.into(), RED, 2);
            marks.render(&src)
        };
        if font(false).is_some() {
            assert_ne!(render("A"), render("B"));
        }
        if font(true).is_some() {
            assert_ne!(render("中"), render("文"));
        }
    }

    #[test]
    fn outlined_translucent_text_stays_within_bounds_after_crop_and_reedit() {
        if font(false).is_none() {
            return;
        }
        let style = Style {
            size: 40,
            family: Typeface::Mono,
            color: [255, 0, 0, 112],
            outline_color: [0, 0, 255, 112],
            bold: true,
            outline: 5,
            ..Style::default()
        };
        let label = "A中\nB\tC";
        let mut marks = Annotations::default();
        marks.set_text(None, (5, 4), label.into(), style);
        let bounds = marks.bounds(0).unwrap();
        let (w, h) = text_size(
            label,
            Style {
                outline: 0,
                ..style
            },
        );
        assert_eq!((bounds.w, bounds.h), (w + 10, h + 10));
        let base = RgbaImage::new(bounds.w as u32 + 12, bounds.h as u32 + 12);
        let full = marks.render(&base);
        for (x, y, px) in full.enumerate_pixels() {
            assert!(px[3] <= 112);
            if px[3] > 0 {
                assert!(bounds.contains((x as i32, y as i32)));
            }
        }
        assert!(full.pixels().any(|px| px.0 == style.color));
        assert!(full.pixels().any(|px| px.0 == style.outline_color));
        let mut cropped = marks.clone();
        cropped.translate((-20, -17));
        let crop = image::imageops::crop_imm(&full, 20, 17, 42, 64).to_image();
        assert_eq!(cropped.render(&RgbaImage::new(42, 64)), crop);
        marks.set_text(Some(0), (bounds.x, bounds.y), label.into(), style);
        assert_eq!(marks.render(&base), full);
        marks.restyle(
            0,
            Style {
                filled: true,
                ..style
            },
        );
        let filled = marks.bounds(0).unwrap();
        assert_eq!((filled.w, filled.h), (bounds.w + 10, bounds.h + 6));
        let bg = marks.render(&base);
        assert_eq!(bg[(5, 4)][3], 255);
        assert_eq!(bg[(4, 4)][3], 0);
        marks.undo();
        assert_eq!(marks.render(&base), full);
    }

    #[test]
    fn stroke_does_not_tint_the_inside_of_semitransparent_glyphs() {
        if font(false).is_none() {
            return;
        }
        let fill = Style {
            size: 60,
            color: [255, 0, 0, 80],
            ..Style::default()
        };
        let mut plain = RgbaImage::new(96, 96);
        draw_text(&mut plain, (10, 10), "B", fill);
        let mut outlined = RgbaImage::new(96, 96);
        let style = Style { outline: 8, ..fill };
        draw_text(&mut outlined, (2, 2), "B", style);
        assert_ne!(plain, outlined);
        // Coverage 254 and 255 both round to alpha 80 at this opacity.
        // Identify *fully* covered pixels with an opaque reference.
        let mut coverage = RgbaImage::new(96, 96);
        draw_text(
            &mut coverage,
            (10, 10),
            "B",
            Style {
                color: WHITE,
                ..fill
            },
        );
        assert!(coverage.pixels().any(|px| px[3] == 255));
        for (x, y, px) in coverage.enumerate_pixels() {
            if px[3] == 255 {
                assert_eq!(outlined[(x, y)], Rgba(fill.color));
            }
        }
        let mut capped = RgbaImage::new(96, 96);
        draw_text(
            &mut capped,
            (2, 2),
            "B",
            Style {
                outline: u32::MAX,
                ..style
            },
        );
        assert_eq!(outlined, capped);
        let clear = Style {
            outline: 8,
            outline_color: [0; 4],
            ..fill
        };
        let mut no_stroke = RgbaImage::new(96, 96);
        draw_text(&mut no_stroke, (2, 2), "B", clear);
        assert_eq!(plain, no_stroke);
    }
}

#[cfg(test)]
mod editing_tests {
    use super::*;
    use crate::document::Rect;

    const RED: Color = [250, 10, 30, 255];
    fn line(m: &mut Annotations, t: Tool, a: Pos, b: Pos) {
        m.begin(t, a, RED, 3);
        m.finish(b)
    }
    #[test]
    fn moves_resize_cancellation_and_crop_preserve_the_undo_stack() {
        let mut m = Annotations::default();
        let area = Rect::new(0, 0, 500, 500);
        line(&mut m, Tool::Arrow, (10, 20), (50, 60));
        let original = m.handles(0);
        let pin = m.clone();
        m.edit();
        for x in 0..10 {
            m.transform(0, (10, 10), (x + 10, 6), None, area)
        }
        m.commit();
        assert_eq!(m.handles(0), [(19, 16), (59, 56)]);
        m.edit();
        m.transform(0, (19, 16), (2, 4), Some(0), area);
        m.cancel();
        assert_eq!(m.handles(0), [(19, 16), (59, 56)]);
        m.edit();
        m.transform(0, (19, 16), (2, 4), Some(0), area);
        m.commit();
        assert_eq!(m.handles(0), [(2, 4), (59, 56)]);
        m.undo();
        m.translate((5, 8));
        assert_eq!(m.handles(0), [(24, 24), (64, 64)]);
        m.undo();
        assert_eq!(m.handles(0), [(15, 28), (55, 68)]);
        m.redo();
        m.redo();
        assert_eq!(m.handles(0), [(7, 12), (64, 64)]);
        assert_eq!(pin.handles(0), original);
    }

    #[test]
    fn hit_top_visible_object_style_and_atomic_eraser() {
        let mut m = Annotations::default();
        let area = Rect::new(0, 0, 100, 100);
        line(&mut m, Tool::Rect, (10, 10), (40, 40));
        assert_eq!(m.hit((25, 20), 1), None);
        assert_eq!(m.hit((15, 10), 1), Some(0));
        let mut style = m.get(0).unwrap().style;
        style.filled = true;
        style.color = [0, 0, 0, 96];
        m.restyle(0, style);
        assert_eq!(m.hit((25, 20), 1), Some(0));
        let base = RgbaImage::from_pixel(100, 100, Rgba([255; 4]));
        let shade = m.render(&base)[(25, 20)];
        assert!(shade[0] < 180 && shade[0] > 140 && shade[3] == 255);
        assert_eq!(m.duplicate(0, area), Some(1));
        assert_eq!(m.hit((30, 30), 1), Some(1));
        m.erase((30, 30), 1);
        m.erase((12, 12), 1);
        m.commit();
        assert!(m.is_empty());
        m.undo();
        assert_eq!(m.len(), 2);
        m.delete(0);
        assert_eq!(m.len(), 1);
        m.undo();
        m.undo();
        m.undo();
        assert_eq!(m.hit((25, 20), 1), None);
    }

    #[test]
    fn polyline_commits_only_accepted_vertices() {
        let mut m = Annotations::default();
        m.start(Tool::Polyline, (5, 5), Style::default());
        m.vertex((15, 5));
        m.vertex((15, 22));
        m.previous_vertex();
        m.vertex((15, 48));
        m.update((32, 12));
        m.finish_polyline();
        assert_eq!(m.handles(0), [(5, 5), (15, 5), (15, 48)]);
        assert_eq!(m.hit((10, 5), 1), Some(0));
        assert_eq!(m.hit((5, 40), 1), None);
        m.undo();
        assert!(m.is_empty());
    }

    #[test]
    fn all_sampling_tools_are_independent_of_covered_pixels() {
        let white = RgbaImage::from_pixel(80, 74, Rgba([255; 4]));
        let mut secret = white.clone();
        for y in 20..=40 {
            for x in 20..=40 {
                secret[(x, y)] = Rgba(RED);
            }
        }
        for effect in [Tool::Pixelate, Tool::Blur, Tool::Loupe, Tool::Spot] {
            let mut m = Annotations::default();
            line(&mut m, effect, (0, 0), (60, 60));
            line(&mut m, Tool::Mask, (20, 20), (40, 40));
            line(&mut m, Tool::Pen, (23, 35), (59, 70));
            assert_eq!(m.render(&white), m.render(&secret), "{effect:?}");
            m.translate((-8, -11));
            let r = Rect::new(8, 11, 32, 33);
            assert_eq!(
                m.render(&r.crop(&white)),
                m.render(&r.crop(&secret)),
                "cropped {effect:?}"
            );
        }
    }
    #[test]
    fn tiny_and_clipped_objects_are_safe() {
        for tool in [
            Tool::Line,
            Tool::Arrow,
            Tool::Ellipse,
            Tool::Rect,
            Tool::Loupe,
            Tool::Spot,
            Tool::Pixelate,
            Tool::Blur,
            Tool::Number,
            Tool::Mask,
        ] {
            let mut m = Annotations::default();
            line(&mut m, tool, (-3, -3), (0, 0));
            m.translate((0, 0));
            m.render(&RgbaImage::new(1, 1));
            m.translate((-10, -10));
            m.render(&RgbaImage::new(1, 1));
        }
    }
}
