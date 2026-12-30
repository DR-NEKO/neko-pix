use super::{Annotations, Color, LineStyle, Mark, Pos, Style, Tool, badge, draw_text, vector};
use image::{GrayImage, Rgba, RgbaImage, imageops};
use imageproc::drawing::draw_filled_rect_mut;
use imageproc::rect::Rect;
use std::borrow::Cow;

impl Annotations {
    pub fn render(&self, base: &RgbaImage) -> RgbaImage {
        let mut img = base.clone();
        self.paint(&mut img);
        img
    }
    /// Protect masked pixels *before* any sampling effect (including blur,
    /// magnification or mosaic) and reapply masks over the final painting.
    pub fn paint(&self, out: &mut RgbaImage) {
        if out.width() == 0 || out.height() == 0 || self.is_empty() {
            return;
        }
        let marks: Vec<Cow<'_, Mark>> = self
            .marks
            .iter()
            .map(AsRef::as_ref)
            .chain(&self.draft)
            .map(|m| {
                if self.offset == (0, 0) {
                    Cow::Borrowed(m)
                } else {
                    let mut copy = m.clone();
                    copy.translate(self.offset);
                    Cow::Owned(copy)
                }
            })
            .collect();
        let cover = |img: &mut RgbaImage| {
            for m in marks.iter().filter(|m| m.tool == Tool::Mask) {
                if let Some(r) = m.clipped(img) {
                    let [red, g, b, _] = m.style.color;
                    draw_filled_rect_mut(img, r, Rgba([red, g, b, 255]));
                }
            }
        };
        cover(out);
        let spots: Vec<_> = marks
            .iter()
            .filter(|m| m.tool == Tool::Spot)
            .filter_map(|m| m.clipped(out))
            .collect();
        if !spots.is_empty() {
            for (x, y, p) in out.enumerate_pixels_mut() {
                if !spots.iter().any(|r| {
                    (r.left()..=r.right()).contains(&(x as i32))
                        && (r.top()..=r.bottom()).contains(&(y as i32))
                }) {
                    super::composite(p, Rgba([7, 15, 28, 163]));
                }
            }
        }
        let mut number = 0;
        for mark in &marks {
            let a = mark.points[0];
            let b = *mark.points.last().unwrap();
            let style = mark.style;
            let width = style.width as f32;
            let mut color = style.color;
            match mark.tool {
                Tool::Mask | Tool::Move | Tool::Eraser => {}
                Tool::Stamp => watermark(out, mark),
                Tool::Pixelate | Tool::Blur | Tool::Loupe => {
                    if let Some(rect) = mark.clipped(out) {
                        match mark.tool {
                            Tool::Pixelate => mosaic(out, rect, (style.width * 4).max(6)),
                            Tool::Blur => {
                                let patch = imageops::crop_imm(
                                    out,
                                    rect.left() as u32,
                                    rect.top() as u32,
                                    rect.width(),
                                    rect.height(),
                                )
                                .to_image();
                                let blurred = imageops::fast_blur(&patch, width * 1.7);
                                imageops::replace(
                                    out,
                                    &blurred,
                                    rect.left() as i64,
                                    rect.top() as i64,
                                );
                            }
                            _ => {
                                magnify(out, rect);
                                stroke(out, &[a, (a.0, b.1), b, (b.0, a.1), a], width, color)
                            }
                        }
                    }
                }
                Tool::Rect | Tool::Ellipse => vector::shape(out, mark),
                Tool::Spot => stroke(out, &[a, (a.0, b.1), b, (b.0, a.1), a], width, color),
                Tool::Arrow => arrow(out, a, b, style),
                Tool::Pen | Tool::Line | Tool::Polyline
                    if style.line != LineStyle::Solid && mark.points.len() > 1 =>
                {
                    vector::line(out, &mark.points, style)
                }
                Tool::Pen | Tool::Line | Tool::Polyline => stroke(out, &mark.points, width, color),
                Tool::Highlight => {
                    color[3] = ((u16::from(color[3]) * 96) / 255) as u8;
                    stroke(out, &mark.points, width * 5., color)
                }
                Tool::Number => {
                    number += 1;
                    badge(out, b, &number.to_string(), width, color)
                }
                Tool::Text => draw_text(out, a, &mark.text, style),
            }
        }
        cover(out);
    }
}

fn magnify(img: &mut RgbaImage, r: Rect) {
    let (w, h) = (r.width().div_ceil(2), r.height().div_ceil(2));
    let (x, y) = (
        r.left() as u32 + (r.width() - w) / 2,
        r.top() as u32 + (r.height() - h) / 2,
    );
    let region = imageops::crop_imm(img, x, y, w, h).to_image();
    let zoom = imageops::resize(
        &region,
        r.width(),
        r.height(),
        imageops::FilterType::Triangle,
    );
    imageops::replace(img, &zoom, r.left() as i64, r.top() as i64);
}
impl Mark {
    /// Drag endpoints are inclusive, including a drag from right to left.
    fn clipped(&self, img: &RgbaImage) -> Option<Rect> {
        let a = self.points[0];
        let b = *self.points.last()?;
        let x = a.0.min(b.0).max(0);
        let y = a.1.min(b.1).max(0);
        let right = a.0.max(b.0).min(img.width() as i32 - 1);
        let bottom = a.1.max(b.1).min(img.height() as i32 - 1);
        (right >= x && bottom >= y)
            .then(|| Rect::at(x, y).of_size((right - x + 1) as u32, (bottom - y + 1) as u32))
    }
}

fn mosaic(img: &mut RgbaImage, rect: Rect, block: u32) {
    for y in (rect.top()..=rect.bottom()).step_by(block as usize) {
        for x in (rect.left()..=rect.right()).step_by(block as usize) {
            let w = block.min((rect.right() - x + 1) as u32);
            let h = block.min((rect.bottom() - y + 1) as u32);
            let mut sums = [0u64; 4];
            for j in y as u32..y as u32 + h {
                for i in x as u32..x as u32 + w {
                    let p = img.get_pixel(i, j);
                    let alpha = u64::from(p[3]);
                    for k in 0..3 {
                        sums[k] += u64::from(p[k]) * alpha;
                    }
                    sums[3] += alpha;
                }
            }
            let mut avg = [0; 4];
            if let Some(total) = std::num::NonZeroU64::new(sums[3]) {
                for k in 0..3 {
                    avg[k] = (sums[k] / total) as u8;
                }
                avg[3] = (sums[3] / u64::from(w * h)) as u8;
            }
            draw_filled_rect_mut(img, Rect::at(x, y).of_size(w, h), Rgba(avg));
        }
    }
}

// Accumulate coverage before blending so a translucent highlighter never
// darkens at joins or where a single stroke doubles back over itself.
fn stroke(img: &mut RgbaImage, pts: &[Pos], width: f32, color: Color) {
    let radius = width / 2.0;
    let pad = radius.ceil() as i32 + 1;
    let x0 = (pts.iter().map(|p| p.0).min().unwrap() - pad).max(0);
    let y0 = (pts.iter().map(|p| p.1).min().unwrap() - pad).max(0);
    let x1 = (pts.iter().map(|p| p.0).max().unwrap() + pad).min(img.width() as i32 - 1);
    let y1 = (pts.iter().map(|p| p.1).max().unwrap() + pad).min(img.height() as i32 - 1);
    if x1 < x0 || y1 < y0 {
        return;
    }
    let mut coverage = GrayImage::new((x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32);
    let mut touched = Vec::new();
    let mut a = pts[0];
    for &b in pts {
        let (dx, dy) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
        let length2 = (dx * dx + dy * dy).max(1.0);
        for y in y0.max(a.1.min(b.1) - pad)..=y1.min(a.1.max(b.1) + pad) {
            // Restrict the scanline to the stroke. A long diagonal arrow should
            // not require a distance calculation for every pixel on screen.
            let (x_start, x_end) = if dy == 0.0 {
                (a.0, b.0)
            } else {
                let project = |row: i32| {
                    a.0 + (dx * ((row - a.1) as f32 / dy).clamp(0.0, 1.0)).round() as i32
                };
                (project(y - pad), project(y + pad))
            };
            for x in x0.max(x_start.min(x_end) - pad)..=x1.min(x_start.max(x_end) + pad) {
                let (u, v) = ((x - a.0) as f32, (y - a.1) as f32);
                let t = ((u * dx + v * dy) / length2).clamp(0.0, 1.0);
                let distance = ((u - t * dx).powi(2) + (v - t * dy).powi(2)).sqrt();
                let alpha = (radius + 0.5 - distance).clamp(0.0, 1.0) * f32::from(color[3]);
                let px = coverage.get_pixel_mut((x - x0) as u32, (y - y0) as u32);
                if px[0] == 0 && alpha >= 1.0 {
                    touched.push((x as u32, y as u32));
                }
                px[0] = px[0].max(alpha as u8);
            }
        }
        a = b;
    }
    let mut ink = Rgba(color);
    for (x, y) in touched {
        ink[3] = coverage[(x - x0 as u32, y - y0 as u32)][0];
        super::composite(img.get_pixel_mut(x, y), ink);
    }
}

fn arrow(img: &mut RgbaImage, a: Pos, b: Pos, style: Style) {
    let (width, color) = (style.width as f32, style.color);
    let (dx, dy) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
    let len = dx.hypot(dy);
    if len < 3.0 {
        stroke(img, &[a, b], width, color);
        return;
    }
    let head = (6.0 + width * 3.4).min(len) / len;
    let offset = |along: f32, side: f32| {
        (
            b.0 - ((dx * along - dy * side) * head).round() as i32,
            b.1 - ((dy * along + dx * side) * head).round() as i32,
        )
    };
    let neck = offset(0.8, 0.0);
    let shaft = [a, neck];
    if style.line == LineStyle::Solid {
        stroke(img, &shaft, width, color)
    } else {
        vector::line(img, &shaft, style)
    }
    vector::arrow_tip(img, [b, offset(1.0, 0.43), neck, offset(1., -0.43)], color);
}

fn watermark(out: &mut RgbaImage, mark: &Mark) {
    let Some(raster) = &mark.raster else { return };
    let rect = mark.bounds();
    let mut stamp = if raster.dimensions() == (rect.w as u32, rect.h as u32) {
        raster.as_ref().clone()
    } else {
        imageops::resize(
            raster.as_ref(),
            rect.w.max(1) as u32,
            rect.h.max(1) as u32,
            imageops::FilterType::Triangle,
        )
    };
    if mark.style.color[3] < 255 {
        for p in stamp.pixels_mut() {
            p[3] = ((u16::from(p[3]) * u16::from(mark.style.color[3]) + 127) / 255) as u8
        }
    }
    if mark.style.filled {
        let (dx, dy) = (rect.w + 60, rect.h + 54);
        let mut y = rect.y.rem_euclid(dy) - dy;
        while y < out.height() as i32 {
            let mut x = rect.x.rem_euclid(dx) - dx;
            while x < out.width() as i32 {
                imageops::overlay(out, &stamp, x as i64, y as i64);
                x += dx
            }
            y += dy
        }
    } else {
        imageops::overlay(out, &stamp, rect.x as i64, rect.y as i64)
    }
}
