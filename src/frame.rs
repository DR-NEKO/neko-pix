//! Output decoration. All measurements use the original image's pixels.
//! The same rendered bitmap backs the preview, pin, clipboard and saved file.
use anyhow::{Result, ensure};
use image::{GrayImage, Pixel, Rgba, RgbaImage, imageops};
use serde::{Deserialize, Serialize};
pub const INKS: [u32; 7] = [
    0xffffff, 0xe0e9f0, 0x182531, 0x13a98e, 0x4079ed, 0x906bd7, 0xff8a62,
];
pub const PAPERS: [(&str, u32, u32); 8] = [
    ("透明", 0, 0),
    ("白色", 0xffffff, 0xffffff),
    ("雾灰", 0xe5eaf2, 0xe5eaf2),
    ("墨色", 0x222e3d, 0x222e3d),
    ("薄荷", 0xb2dfd5, 0xd8edf8),
    ("晴空", 0xb6dcf9, 0xc6c4f6),
    ("晚霞", 0xffdbb6, 0xe9b3cf),
    ("夜幕", 0x1f4e55, 0x283255),
];
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Style {
    pub radius: u16,
    pub border: u16,
    pub margin: u16,
    pub shadow: u16,
    pub ink: u32,
    pub paper: u8,
}
pub const PRESETS: [(&str, Style); 4] = [
    (
        "原图",
        Style {
            radius: 0,
            border: 0,
            margin: 0,
            shadow: 0,
            ink: 0xffffff,
            paper: 0,
        },
    ),
    (
        "简洁",
        Style {
            radius: 14,
            border: 1,
            margin: 28,
            shadow: 18,
            ink: 0xe0e9f0,
            paper: 1,
        },
    ),
    (
        "柔光",
        Style {
            radius: 18,
            border: 2,
            margin: 48,
            shadow: 32,
            ink: 0xffffff,
            paper: 4,
        },
    ),
    (
        "暗色",
        Style {
            radius: 20,
            border: 2,
            margin: 44,
            shadow: 56,
            ink: 0x182531,
            paper: 7,
        },
    ),
];

impl Default for Style {
    fn default() -> Self {
        PRESETS[2].1
    }
}
fn color(c: u32, a: u8) -> Rgba<u8> {
    Rgba([(c >> 16) as u8, (c >> 8) as u8, c as u8, a])
}
fn cover(x: u32, y: u32, w: u32, h: u32, r: u32) -> u8 {
    if r == 0 {
        return 255;
    }
    let a = x.min(w - x - 1);
    let b = y.min(h - y - 1);
    if a >= r || b >= r {
        return 255;
    }
    let d = (r - a) as f32 - 0.5;
    let e = (r - b) as f32 - 0.5;
    let alpha = r as f32 + 0.5 - (d * d + e * e).sqrt();
    (alpha.clamp(0., 1.) * 255.).round() as u8
}
fn mix(a: u8, b: u8) -> u8 {
    ((u16::from(a) * u16::from(b) + 127) / 255) as u8
}
impl Style {
    pub fn validate(self) -> Result<()> {
        ensure!(
            self.radius <= 160
                && self.border <= 24
                && self.margin <= 256
                && self.shadow <= 100
                && self.ink <= 0xffffff
                && (self.paper as usize) < PAPERS.len(),
            "美化参数超出范围"
        );
        Ok(())
    }
    pub fn size(self, (w, h): (u32, u32)) -> Result<(u32, u32)> {
        self.validate()?;
        crate::export::check_size(w, h)?;
        let extra = 2 * (u32::from(self.border) + u32::from(self.margin));
        crate::export::check_size(w + extra, h + extra)?;
        Ok((w + extra, h + extra))
    }
    pub fn render(self, src: &RgbaImage) -> Result<RgbaImage> {
        let (w, h) = src.dimensions();
        let (ow, oh) = self.size((w, h))?;
        let rad = u32::from(self.radius).min(w.min(h) / 2);
        let b = u32::from(self.border);
        let m = u32::from(self.margin);
        let p = b + m;
        let (fw, fh) = (w + 2 * b, h + 2 * b);
        let mut out = RgbaImage::new(ow, oh);
        // Keep edge pixels in straight alpha. A transparent hole must not
        // become a solid patch of the border color.
        for y in 0..fh {
            for x in 0..fw {
                let outer = cover(x, y, fw, fh, if rad == 0 { 0 } else { rad + b });
                if outer == 0 {
                    continue;
                }
                let mut pixel = if x < b || x >= b + w || y < b || y >= b + h {
                    color(self.ink, outer)
                } else {
                    let inside = cover(x - b, y - b, w, h, rad).min(outer);
                    let mut c = src[(x - b, y - b)];
                    c[3] = mix(c[3], inside);
                    if b > 0 && inside < outer {
                        // Border and content cover disjoint sub-pixel areas.
                        let extra = outer - inside;
                        let edge = color(self.ink, extra);
                        let alpha = u16::from(c[3]) + u16::from(extra);
                        for i in 0..3 {
                            c[i] = ((u16::from(c[i]) * u16::from(c[3])
                                + u16::from(edge[i]) * u16::from(extra)
                                + alpha / 2)
                                / alpha) as u8
                        }
                        c[3] = alpha as u8;
                    }
                    c
                };
                if pixel[3] == 0 {
                    pixel = Rgba([0; 4])
                }
                out[(m + x, m + y)] = pixel
            }
        }
        let shadow = if self.shadow > 0 && p > 0 {
            // Blur just the image's alpha. A single channel is much cheaper
            // than blurring RGBA and avoids dark fringes on colored artwork.
            let mut mask = GrayImage::new(ow, oh);
            for (a, c) in mask.as_mut().iter_mut().zip(out.pixels()) {
                *a = c[3]
            }
            let sigma = (p as f32 / 4.).clamp(0.6, 18.);
            Some((
                imageops::fast_blur(&mask, sigma),
                sigma.round().max(1.) as u32,
            ))
        } else {
            None
        };
        if self.paper == 0 && shadow.is_none() {
            return Ok(out);
        }
        let (_, first, last) = PAPERS[self.paper as usize];
        let (a, z) = (color(first, 255), color(last, 255));
        let opacity = (u32::from(self.shadow) * 255 / 100) as u8;
        for (x, y, pixel) in out.enumerate_pixels_mut() {
            if pixel[3] == 255 {
                continue;
            }
            let mut bg = if self.paper == 0 {
                Rgba([0; 4])
            } else if first == last {
                a
            } else {
                // Fixed-point diagonal gradient, including both endpoints.
                let t = ((2 * x * 4096 / (ow - 1).max(1)) + (y * 4096 / (oh - 1).max(1))) / 3;
                let mut rgb = a;
                for i in 0..3 {
                    rgb[i] =
                        ((u32::from(a[i]) * (4096 - t) + u32::from(z[i]) * t + 2048) / 4096) as u8
                }
                rgb
            };
            if let Some((mask, dy)) = &shadow
                && y >= *dy
            {
                let alpha = mix(mask[(x, y - *dy)][0], opacity);
                if alpha > 0 {
                    bg.blend(&color(0x0b1c35, alpha))
                }
            }
            if pixel[3] > 0 {
                bg.blend(pixel)
            }
            *pixel = bg;
        }
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_keeps_ink_and_open_holes_separate() {
        let mut src = RgbaImage::from_pixel(65, 48, Rgba([49, 76, 110, 255]));
        src[(32, 24)] = Rgba([230, 180, 100, 0]);
        let style = Style {
            radius: 13,
            border: 3,
            margin: 18,
            shadow: 0,
            ink: 0xffffff,
            paper: 0,
        };
        let out = style.render(&src).unwrap();
        assert_eq!(out.dimensions(), (107, 90));
        assert_eq!(out[(18, 18)], Rgba([0; 4]));
        assert_eq!(out[(53, 18)], Rgba([255; 4]));
        assert_eq!(out[(53, 21)], src[(32, 0)]);
        assert_eq!(out[(53, 45)], Rgba([0; 4]));
    }
    #[test]
    fn physical_pixels_do_not_depend_on_display_zoom() {
        let src = RgbaImage::from_pixel(171, 108, Rgba([25, 190, 127, 255]));
        let x = Style {
            paper: 0,
            ..Style::default()
        };
        let out = x.render(&src).unwrap();
        assert!(out[(120, 172)][3] > 0);
        assert_eq!(out[(100, 100)], src[(50, 50)]);
        assert_eq!(PRESETS[0].1.render(&src).unwrap(), src);
        assert_eq!(
            PRESETS[3].1.render(&src).unwrap()[(0, 0)],
            color(PAPERS[7].1, 255)
        );
        assert!(x.size((u32::MAX, 100)).is_err());
        assert!(Style { paper: 255, ..x }.render(&src).is_err());
    }
    #[test]
    fn tiny_source_and_large_radius_do_not_overflow() {
        for size in [(1, 1), (1, 3), (5, 1), (3, 4)] {
            let x = Style {
                shadow: 100,
                margin: 1,
                border: 1,
                radius: 160,
                paper: 0,
                ..Style::default()
            };
            let img = RgbaImage::from_pixel(size.0, size.1, Rgba([255; 4]));
            let f = x.render(&img).unwrap();
            assert_eq!(f[(2, 2)], Rgba([255; 4]));
        }
    }
}
