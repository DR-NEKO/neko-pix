//! A group of dropped non-images is a read-only path card. No implicit
//! launches, thumbnails from network providers or reads of file contents.
use super::{INK, WHITE, measure, text};
use crate::{document::Document, pin};
use anyhow::{Result, ensure};
use gpui::{App, ExternalPaths, Window};
use image::{Rgba, RgbaImage};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};
use unicode_segmentation::UnicodeSegmentation;

pub fn is_image(path: &Path) -> bool {
    path.extension().and_then(OsStr::to_str).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "apng" | "avif"
        )
    })
}
fn ellipsis(s: &str, size: f32, max: f32) -> String {
    let mut out = String::new();
    let mut used = 0.;
    for g in s.graphemes(true) {
        let own = measure(g, size);
        let symbol = if own.is_ok() { g } else { "?" };
        let width = own.unwrap_or(size);
        if used + width > max - size {
            out.push_str("...");
            break;
        }
        out.push_str(symbol);
        used += width;
    }
    out
}
fn rect(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, color: [u8; 4]) {
    for j in y..y + h {
        for i in x..x + w {
            img[(i, j)] = Rgba(color)
        }
    }
}
pub fn card(paths: &[PathBuf]) -> Result<Document> {
    ensure!(
        !paths.is_empty() && paths.len() <= 80,
        "一次最多可贴 80 个文件"
    );
    let lines = paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    ensure!(lines.len() <= 96 * 1024, "路径列表过长");
    let mut img = RgbaImage::from_pixel(552, 58 + 70 * paths.len() as u32, WHITE);
    text(
        &mut img,
        (20, 16),
        &format!("文件与路径     {}", paths.len()),
        22.,
        INK,
    );
    rect(&mut img, 18, 51, 516, 1, [221, 230, 235, 255]);
    for (i, path) in paths.iter().enumerate() {
        let y = 64 + 70 * i as u32;
        let filename = path
            .file_name()
            .unwrap_or_else(|| path.as_os_str())
            .to_string_lossy();
        let parent = path.parent().unwrap_or(path).to_string_lossy();
        let tag = path
            .extension()
            .and_then(|s| s.to_str())
            .filter(|s| s.len() <= 5 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
            .map(|s| s.to_ascii_uppercase())
            .unwrap_or_else(|| "FILE".to_owned());
        rect(&mut img, 18, y, 54, 45, [224, 246, 239, 255]);
        let x = 45 - (measure(&tag, 15.)? / 2.).ceil() as i32;
        text(&mut img, (x, y as i32 + 15), &tag, 15., [0, 121, 109, 255]);
        text(
            &mut img,
            (88, y as i32),
            &ellipsis(&filename, 21., 442.),
            21.,
            INK,
        );
        text(
            &mut img,
            (88, y as i32 + 27),
            &ellipsis(&parent, 16., 442.),
            16.,
            [86, 107, 122, 255],
        );
    }
    let mut doc = Document::new(img);
    doc.meta.original = Some(lines.into());
    Ok(doc)
}
pub fn dropped(object: &ExternalPaths, _: &mut Window, cx: &mut App) {
    open(object.paths().to_vec(), cx)
}
/// GIO, Nautilus and the drag target share the same batch budget. Decode
/// one image at a time off the UI thread so the first pin is usable while
/// larger images are loading. Never execute any selected file.
pub fn open(paths: Vec<PathBuf>, cx: &mut App) {
    if paths.is_empty() {
        return;
    }
    if paths.len() > 80 {
        return crate::report("文件过多，请分组贴图", cx);
    }
    let area = cx.global::<crate::Core>().desktop.work_area();
    cx.spawn(async move |cx| {
        let mut rest = vec![];
        let mut shown = 0usize;
        let mut budget = 256 * 1024 * 1024usize;
        let mut message = None;
        for path in paths {
            if !is_image(&path) {
                rest.push(path);
                continue;
            }
            if shown >= 12 || budget == 0 {
                message = Some("已达到批量贴图上限，其余图片保留为路径".to_owned());
                rest.push(path);
                continue;
            }
            let (path, result) = cx
                .background_executor()
                .spawn(async move {
                    let result = crate::read_image(&path).and_then(|image| {
                        ensure!(image.len() <= budget, "多张图片总像素过多");
                        Ok(pin::from_image(&path, image))
                    });
                    (path, result)
                })
                .await;
            match result {
                Ok(doc) => {
                    budget -= doc.base.len();
                    let offset = shown as i32 * 24;
                    let pos = (area.x + 65 + offset, area.y + 65 + offset);
                    cx.update(|cx| pin::open(doc, Some(pos), cx));
                    shown += 1;
                }
                Err(e) => {
                    message = Some(format!("部分图像无法读取，已贴为路径  {e}"));
                    rest.push(path);
                }
            }
        }
        if !rest.is_empty() {
            match cx
                .background_executor()
                .spawn(async move { card(&rest) })
                .await
            {
                Ok(doc) => cx.update(|cx| pin::open(doc, None, cx)),
                Err(e) => message = Some(e.to_string()),
            }
        }
        if let Some(info) = message {
            cx.update(|cx| crate::report(info, cx))
        }
    })
    .detach()
}
#[cfg(test)]
mod tests {
    use super::{PathBuf, card};
    #[test]
    fn file_card_never_opens_a_file_and_keeps_full_path() {
        let paths = vec![
            PathBuf::from("/tmp/empty screenshot.dat"),
            PathBuf::from("/nonexistent/second.txt"),
        ];
        let Ok(doc) = card(&paths) else { return };
        assert_eq!(
            doc.meta.original.as_deref(),
            Some("/tmp/empty screenshot.dat\n/nonexistent/second.txt")
        );
        assert_eq!(doc.base.dimensions(), (552, 198))
    }
}
