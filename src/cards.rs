//! Local clipboard cards. Measure with the same font fallback as annotations.
pub mod files;
pub mod rich;
use crate::annotations::{font, text};
use ab_glyph::{Font, ScaleFont};
use anyhow::{Result, bail, ensure};
use image::{Pixel, Rgba, RgbaImage};
use unicode_segmentation::UnicodeSegmentation;

const WHITE: Rgba<u8> = Rgba([255; 4]);
const INK: [u8; 4] = [29, 45, 55, 255];
const SIZE: f32 = 24.;
const WIDTH: f32 = 700.;
const PADDING: u32 = 20;
const MAX_LINES: usize = 96;
const TOO_LONG: &str = "剪贴板文字过长，请分段复制后再贴图";

pub fn render(input: &str) -> Result<RgbaImage> {
    ensure!(
        input.len() <= 32_768 && input.chars().count() <= 8192,
        TOO_LONG
    );
    ensure!(!input.trim().is_empty(), "剪贴板中没有可显示的文字");
    if let Some(rgb) = hex(input.trim()) {
        return color_card(rgb);
    }

    let normalized = input
        .replace("\r\n", "\n")
        .replace(['\r', '\u{2028}', '\u{2029}'], "\n");
    let mut rows = Vec::new();
    let mut widest = 0.0_f32;
    for line in normalized.split('\n') {
        rows.push(String::new());
        let mut width = 0.;
        let mut push = |part: &str, advance: f32| -> Result<()> {
            ensure!(advance <= WIDTH, TOO_LONG);
            if width + advance > WIDTH {
                rows.push(String::new());
                width = 0.;
            }
            rows.last_mut().unwrap().push_str(part);
            width += advance;
            widest = widest.max(width);
            Ok(())
        };
        // Keep words together when possible. Long paths and identifiers can
        // still wrap, but never split a UTF-8 grapheme across two lines.
        for word in line.split_word_bounds() {
            let advance = measure(word, SIZE)?;
            if advance <= WIDTH {
                push(word, advance)?;
            } else {
                for cluster in word.graphemes(true) {
                    push(cluster, measure(cluster, SIZE)?)?;
                }
            }
        }
        ensure!(rows.len() <= MAX_LINES, TOO_LONG);
    }

    let width = (widest.ceil() as u32 + 2 * PADDING).max(84);
    let height = 2 * PADDING + SIZE as u32 + 32 * (rows.len() as u32 - 1);
    let mut card = RgbaImage::from_pixel(width, height, WHITE);
    for (i, row) in rows.iter().enumerate() {
        text(
            &mut card,
            (PADDING as i32, PADDING as i32 + 32 * i as i32),
            row,
            SIZE,
            INK,
        );
    }
    Ok(card)
}

fn measure(label: &str, size: f32) -> Result<f32> {
    let latin = font(false);
    let mut width = 0.;
    for ch in label.chars() {
        if ch == '\t' {
            width += size * 2.;
            continue;
        }
        ensure!(!ch.is_control(), "剪贴板含有无法显示的控制字符");
        let Some(face) = latin
            .filter(|f| f.glyph_id(ch).0 != 0)
            .or_else(|| font(true).filter(|f| f.glyph_id(ch).0 != 0))
        else {
            bail!(
                "系统字体缺少字形 U+{:04X}，请安装对应字体后重启 NekoPix。中文可安装 fonts-noto-cjk",
                ch as u32
            );
        };
        let scaled = face.as_scaled(size);
        if !ch.is_whitespace() {
            ensure!(
                face.outline_glyph(scaled.scaled_glyph(ch)).is_some(),
                "无法绘制字符 U+{:04X}，请检查系统字体",
                ch as u32
            );
        }
        width += scaled.h_advance(face.glyph_id(ch));
    }
    Ok(width)
}

fn hex(value: &str) -> Option<[u8; 3]> {
    let digits = value.strip_prefix('#')?;
    if !matches!(digits.len(), 3 | 6) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0; 3];
    let step = digits.len() / 3;
    for (i, byte) in out.iter_mut().enumerate() {
        let start = i * step;
        let value = u8::from_str_radix(&digits[start..start + step], 16).ok()?;
        *byte = if step == 1 { value * 17 } else { value };
    }
    Some(out)
}

fn color_card([r, g, b]: [u8; 3]) -> Result<RgbaImage> {
    let hex_label = format!("#{r:02X}{g:02X}{b:02X}");
    let rgb_label = format!("RGB({r}, {g}, {b})");
    let widest = measure(&hex_label, 28.)?.max(measure(&rgb_label, 19.)?);
    let mut card = RgbaImage::from_pixel((136 + widest.ceil() as u32).max(290), 116, WHITE);
    // A subtle outline keeps even a white swatch visible on the white card.
    for y in 0..80 {
        for x in 0..80 {
            let dx = ((x as f32 - 39.5).abs() - 29.).max(0.);
            let dy = ((y as f32 - 39.5).abs() - 29.).max(0.);
            let distance = dx.hypot(dy);
            let pixel = card.get_pixel_mut(18 + x, 18 + y);
            let edge = ((11.5 - distance).clamp(0., 1.) * 255.) as u8;
            let fill = ((10.5 - distance).clamp(0., 1.) * 255.) as u8;
            pixel.blend(&Rgba([216, 224, 228, edge]));
            pixel.blend(&Rgba([r, g, b, fill]));
        }
    }
    text(&mut card, (116, 26), &hex_label, 28., INK);
    text(&mut card, (116, 66), &rgb_label, 19., [82, 103, 114, 255]);
    Ok(card)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_syntax_is_exact() {
        assert_eq!(hex("#0Ab"), Some([0, 170, 187]));
        assert_eq!(hex("#1020Ff"), Some([16, 32, 255]));
        for ordinary in ["123", "#1234", "#12345678", "#测试", "#fff text", "#ggg"] {
            assert!(hex(ordinary).is_none());
        }
    }

    #[test]
    fn reject_unprintable_or_excessive_input() {
        assert!(render(" \n\t").is_err());
        assert!(render(&"x".repeat(8193)).is_err());
        assert!(render(&format!("{}A", "\n".repeat(MAX_LINES))).is_err());
        assert!(render("a\0b").is_err());
    }

    #[test]
    fn swatch_and_both_labels_are_visible() {
        if font(false).is_none() {
            return;
        }
        let card = render(" #09F\n").unwrap();
        assert_eq!(card[(58, 58)], Rgba([0, 153, 255, 255]));
        assert_eq!(card[(0, 0)], WHITE);
        for band in [20..57, 60..95] {
            assert!(
                band.into_iter()
                    .any(|y| (116..card.width()).any(|x| card[(x, y)] != WHITE))
            );
        }
    }

    #[test]
    fn line_breaks_and_wrapping_keep_margins() {
        if font(false).is_none() {
            return;
        }
        assert_eq!(render("one\r\ntwo").unwrap(), render("one\ntwo").unwrap());
        let card = render(&"W".repeat(110)).unwrap();
        assert!(card.height() > render("W").unwrap().height());
        assert!(card.width() <= WIDTH as u32 + 2 * PADDING);
        assert!(card.enumerate_pixels().all(|(x, y, p)| {
            (x > 0 && x + 1 < card.width() && y > 0 && y + 1 < card.height()) || *p == WHITE
        }));
        if font(true).is_some() {
            assert_ne!(render("中文").unwrap(), render("文字").unwrap());
        } else {
            assert!(render("中文").is_err());
        }
    }
}
