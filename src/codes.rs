//! Offline readers. Only flattened pixels enter the decoder. Decoded strings
//! are data. We never interpret a URI, Wi-Fi credential, or shell fragment.
use crate::document::Rect;
use image::{GrayImage, Luma, RgbaImage};
use rxing::{BarcodeFormat as Format, DecodeHints, RXingResult, helpers};
use std::{collections::HashSet, panic::catch_unwind};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Code {
    pub kind: &'static str,
    pub value: String,
    pub bounds: Rect,
}
fn unpack(raw: RXingResult, area: Rect, sx: f32, sy: f32) -> Option<Code> {
    let mut value = raw.getText().to_string();
    if value.is_empty() || value.len() > 65536 {
        return None;
    }
    let kind = match raw.getBarcodeFormat() {
        Format::QR_CODE => "二维码",
        Format::DATA_MATRIX => "Data Matrix",
        Format::CODE_128 => "Code 128",
        Format::EAN_13 if value.len() == 13 && value.starts_with('0') => {
            value.remove(0);
            "UPC-A"
        }
        Format::EAN_13 => "EAN-13",
        Format::EAN_8 => "EAN-8",
        Format::UPC_A => "UPC-A",
        Format::UPC_E => "UPC-E",
        Format::CODE_39 => "Code 39",
        Format::CODE_93 => "Code 93",
        _ => return None,
    };
    // QR points are finder centers and 1D points can be just one scanline.
    // The padded box is a suggestion for user review, not a privacy guarantee.
    let (mut left, mut top, mut right, mut bottom) = (area.w, area.h, 0, 0);
    for p in raw.getPoints() {
        let x = (p.x * sx).round().clamp(0., area.w as f32) as i32;
        let y = (p.y * sy).round().clamp(0., area.h as f32) as i32;
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }
    let pad = ((right - left).max(bottom - top).max(0) * 3 / 10 + 5).max(10);
    let bounds = if left <= right && top <= bottom {
        Rect::new(
            left - pad,
            top - pad,
            right - left + 2 * pad,
            bottom - top + 2 * pad,
        )
        .intersect(area)
        .unwrap_or(area)
    } else {
        area
    };
    Some(Code {
        kind,
        value,
        bounds,
    })
}

/// A compact probe for idle time. Full scans additionally try industrial
/// codes, inversion and more scanlines. Both share the same work budget.
pub fn scan(image: &RgbaImage, full: bool) -> Vec<Code> {
    let area = Rect::of(image);
    if area.w.min(area.h) < 12 {
        return vec![];
    }
    let max_side = if full { 4096.0 } else { 1600.0 };
    let scale = (max_side / area.w.max(area.h) as f32).min(1.0);
    let (w, h) = (
        (area.w as f32 * scale).round() as u32,
        (area.h as f32 * scale).round() as u32,
    );
    if w.min(h) < 10 {
        return vec![];
    }
    let sx = area.w as f32 / w as f32;
    let sy = area.h as f32 / h as f32;
    let mut dark = 0u32;
    let gray = GrayImage::from_fn(w, h, |x, y| {
        let x = (((x as f32 + 0.5) * sx) as u32).min(image.width() - 1);
        let y = (((y as f32 + 0.5) * sy) as u32).min(image.height() - 1);
        let [r, g, b, a] = image[(x, y)].0.map(u32::from);
        let shade = 255 - ((255 - ((77 * r + 150 * g + 29 * b + 128) >> 8)) * a + 127) / 255;
        if shade < 125 {
            dark += 1
        }
        Luma([shade as u8])
    });
    if dark < 36 || w * h - dark < 36 {
        return vec![];
    }
    let mut formats = HashSet::from([Format::QR_CODE]);
    if full {
        formats.extend([
            Format::DATA_MATRIX,
            Format::CODE_128,
            Format::EAN_8,
            Format::EAN_13,
            Format::UPC_A,
            Format::UPC_E,
            Format::CODE_39,
            Format::CODE_93,
        ]);
    }
    let raw = catch_unwind(move || {
        let mut hints = DecodeHints {
            PossibleFormats: Some(formats),
            TryHarder: Some(full),
            AlsoInverted: Some(full),
            ..Default::default()
        };

        helpers::detect_multiple_in_luma_with_hints(gray.into_raw(), w, h, &mut hints)
    });
    let Ok(Ok(raw)) = raw else { return vec![] };
    let mut codes = Vec::new();
    for item in raw.into_iter().take(48) {
        let Some(code) = unpack(item, area, sx, sy) else {
            continue;
        };
        if !codes.contains(&code) {
            codes.push(code)
        }
    }
    codes.sort_by_key(|item| (item.bounds.y, item.bounds.x));
    codes
}

/// User-initiated generation from clipboard text. Keep the quiet zone
/// intact and reserve a white strip for the pin's hover affordances.
pub fn card(text: &str) -> anyhow::Result<RgbaImage> {
    use rxing::{MultiFormatWriter, Writer};
    anyhow::ensure!(
        !text.trim().is_empty() && text.len() <= 1800,
        "请复制 1 至 1800 字节的文字"
    );
    let matrix = MultiFormatWriter
        .encode(text, &Format::QR_CODE, 300, 300)
        .map_err(|_| anyhow::anyhow!("无法生成二维码，请缩短文字"))?;
    let mut image = RgbaImage::from_pixel(
        matrix.width() + 24,
        matrix.height() + 64,
        image::Rgba([255; 4]),
    );
    for y in 0..matrix.height() {
        for x in 0..matrix.width() {
            if matrix.get(x, y) {
                image[(x + 12, y + 32)] = image::Rgba([0, 0, 0, 255])
            }
        }
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rxing::{MultiFormatWriter, Writer};
    fn make(text: &str, mode: Format) -> RgbaImage {
        let (w, h) = if mode == Format::QR_CODE {
            (230, 230)
        } else {
            (498, 110)
        };
        let bits = MultiFormatWriter.encode(text, &mode, w, h).unwrap();
        RgbaImage::from_fn(bits.width(), bits.height(), |x, y| {
            if bits.get(x, y) {
                image::Rgba([0, 0, 0, 255])
            } else {
                image::Rgba([255; 4])
            }
        })
    }
    #[test]
    fn qr_utf8_automatic_manual_and_transparent() {
        let text = "https://example.invalid/设备?id=2048";
        let mut image = make(text, Format::QR_CODE);
        for full in [false, true] {
            let codes = scan(&image, full);
            assert_eq!(codes.len(), 1);
            assert_eq!(codes[0].value, text);
            assert_eq!(codes[0].kind, "二维码");
            assert!(codes[0].bounds.contains((115, 115)));
        }
        for p in image.pixels_mut() {
            p[3] = 0
        }
        assert!(scan(&image, true).is_empty());
        assert!(scan(&RgbaImage::new(1, 1), false).is_empty())
    }
    #[test]
    fn manual_industrial_readers() {
        for (value, format, label) in [
            ("NX-2048-Z", Format::CODE_128, "Code 128"),
            ("4006381333931", Format::EAN_13, "EAN-13"),
            ("036000291452", Format::UPC_A, "UPC-A"),
        ] {
            let found = scan(&make(value, format), true);
            assert!(
                found.iter().any(|c| c.kind == label && c.value == value),
                "{format:?}: {found:?}"
            );
        }
    }
}
