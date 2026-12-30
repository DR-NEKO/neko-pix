//! Anti-aliased source-coordinate paths. Allocate a one-byte coverage plane
//! for the visible shape, never a second full-size RGBA canvas.
use super::{Color, Geometry, LineStyle, Mark, Pos, Style, Tool};
use image::{Rgba, RgbaImage};
use tiny_skia::{
    FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, Rect, Stroke, StrokeDash, Transform,
};

fn blend(image: &mut RgbaImage, path: &Path, ink: Color) {
    let bounds = path.bounds();
    let x = (bounds.left().floor() as i32).max(0);
    let y = (bounds.top().floor() as i32).max(0);
    let right = (bounds.right().ceil() as i32).min(image.width() as i32);
    let bottom = (bounds.bottom().ceil() as i32).min(image.height() as i32);
    if x >= right || y >= bottom || ink[3] == 0 {
        return;
    }
    let (w, h) = ((right - x) as u32, (bottom - y) as u32);
    let Some(mut mask) = Mask::new(w, h) else {
        return;
    };
    mask.fill_path(
        path,
        FillRule::Winding,
        true,
        Transform::from_translate(-x as f32, -y as f32),
    );
    for (row, coverage) in mask.data().chunks_exact(w as usize).enumerate() {
        for (col, &alpha) in coverage.iter().enumerate() {
            if alpha != 0 {
                let mut v = ink;
                v[3] = ((u16::from(ink[3]) * u16::from(alpha) + 127) / 255) as u8;
                super::composite(
                    image.get_pixel_mut(x as u32 + col as u32, y as u32 + row as u32),
                    Rgba(v),
                );
            }
        }
    }
}

fn outline(image: &mut RgbaImage, path: Path, style: Style) {
    let width = style.width as f32;
    let unit = width.max(2.);
    let pattern = match style.line {
        LineStyle::Solid => None,
        LineStyle::Dashed => StrokeDash::new(vec![3.5 * unit, 2.3 * unit], 0.),
        LineStyle::Dotted => StrokeDash::new(vec![0.1, 2.45 * unit], 0.),
    };
    let path = pattern.and_then(|p| path.dash(&p, 1.)).unwrap_or(path);
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    if let Some(ink) = path.stroke(&stroke, 1.) {
        blend(image, &ink, style.color)
    }
}

pub(super) fn line(image: &mut RgbaImage, points: &[Pos], style: Style) {
    let Some((&start, rest)) = points.split_first() else {
        return;
    };
    let mut p = PathBuilder::new();
    p.move_to(start.0 as f32 + 0.5, start.1 as f32 + 0.5);
    for &(x, y) in rest {
        p.line_to(x as f32 + 0.5, y as f32 + 0.5)
    }
    if let Some(path) = p.finish() {
        outline(image, path, style)
    }
}

pub(super) fn arrow_tip(image: &mut RgbaImage, points: [Pos; 4], color: Color) {
    let mut path = PathBuilder::new();
    path.move_to(points[0].0 as f32 + 0.5, points[0].1 as f32 + 0.5);
    for (x, y) in &points[1..] {
        path.line_to(*x as f32 + 0.5, *y as f32 + 0.5);
    }
    path.close();
    if let Some(path) = path.finish() {
        blend(image, &path, color)
    }
}

pub(super) fn shape(image: &mut RgbaImage, mark: &Mark) {
    let style = mark.style;
    let b = mark.bounds();
    let (l, t) = (b.x as f32 + 0.5, b.y as f32 + 0.5);
    let (r, v) = (l + b.w as f32, t + b.h as f32);
    let Some(bounds) = Rect::from_ltrb(l, t, r, v) else {
        return;
    };
    let path = if mark.tool == Tool::Ellipse {
        PathBuilder::from_oval(bounds)
    } else {
        let mut path = PathBuilder::new();
        match style.geometry {
            Geometry::Rect => return render(image, PathBuilder::from_rect(bounds), style),
            Geometry::Round => {
                let d = (style.radius as f32).min(bounds.width().min(bounds.height()) * 0.5);
                // Standard quarter-circle cubic approximation.
                let k = d * 0.5522848;
                path.move_to(l + d, t);
                path.line_to(r - d, t);
                path.cubic_to(r - d + k, t, r, t + d - k, r, t + d);
                path.line_to(r, v - d);
                path.cubic_to(r, v - d + k, r - d + k, v, r - d, v);
                path.line_to(l + d, v);
                path.cubic_to(l + d - k, v, l, v - d + k, l, v - d);
                path.line_to(l, t + d);
                path.cubic_to(l, t + d - k, l + d - k, t, l + d, t);
            }
            Geometry::Triangle => {
                path.move_to((l + r) / 2., t);
                path.line_to(r, v);
                path.line_to(l, v);
            }
            Geometry::Diamond => {
                path.move_to((l + r) / 2., t);
                path.line_to(r, (t + v) / 2.);
                path.line_to((l + r) / 2., v);
                path.line_to(l, (t + v) / 2.);
            }
        };
        path.close();
        path.finish()
    };
    if let Some(path) = path {
        render(image, path, style)
    }
}

fn render(image: &mut RgbaImage, path: Path, style: Style) {
    if style.filled {
        blend(image, &path, style.fill_ink.unwrap_or(style.color));
    }
    if !style.filled || style.fill_ink.is_some() {
        outline(image, path, style)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotations::Annotations;
    fn figure(style: Style, tool: Tool) -> (Annotations, RgbaImage) {
        let mut a = Annotations::default();
        let src = RgbaImage::new(164, 112);
        a.start(tool, (150, 100), style);
        a.update((10, 10));
        let live = a.render(&src);
        a.finish((10, 10));
        assert_eq!(live, a.render(&src));
        (a, live)
    }
    #[test]
    fn dashed_fill_and_distinct_hit_shapes() {
        for geometry in [
            Geometry::Rect,
            Geometry::Triangle,
            Geometry::Round,
            Geometry::Diamond,
        ] {
            let style = Style {
                geometry,
                filled: true,
                fill_ink: Some([12, 80, 66, 101]),
                line: LineStyle::Dashed,
                ..Default::default()
            };
            let (marks, raw) = figure(style, Tool::Rect);
            assert_eq!(raw[(80, 55)], Rgba([12, 80, 66, 101]));
            assert_eq!(marks.hit((80, 55), 1), Some(0));
            if geometry != Geometry::Rect {
                assert_eq!(marks.hit((11, 11), 0), None);
                assert_eq!(raw[(11, 11)][3], 0);
            }
        }
        for tool in [Tool::Rect, Tool::Ellipse] {
            let (_, a) = figure(
                Style {
                    filled: true,
                    ..Default::default()
                },
                tool,
            );
            assert_eq!(a[(80, 55)], Rgba(Style::default().color));
            let (_, b) = figure(Style::default(), tool);
            assert_eq!(b[(80, 55)][3], 0);
        }
    }
    #[test]
    fn antialias_preserves_opaque_background() {
        for tool in [
            Tool::Rect,
            Tool::Ellipse,
            Tool::Arrow,
            Tool::Line,
            Tool::Pen,
        ] {
            let (a, _) = figure(Style::default(), tool);
            let frame = a.render(&RgbaImage::from_pixel(164, 112, Rgba([255; 4])));
            assert!(frame.pixels().all(|v| v[3] == 255), "{tool:?}");
        }
    }
    #[test]
    fn patterned_strokes_leave_gaps() {
        for line in [LineStyle::Dashed, LineStyle::Dotted] {
            let mut img = RgbaImage::new(160, 22);
            super::line(
                &mut img,
                &[(5, 10), (75, 10), (153, 10)],
                Style {
                    line,
                    ..Default::default()
                },
            );
            let count = (5..149).filter(|&x| img[(x, 10)][3] > 0).count();
            assert!((35..130).contains(&count), "{line:?}: {count}");
        }
    }
}
