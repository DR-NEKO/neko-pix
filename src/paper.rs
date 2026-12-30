//! Lossless PDF output from the final visible pixels. A printed long image
//! references one RGB stream on every page, with adjacent clipping regions.
use anyhow::{Context, Result};
use flate2::{Compression, write::ZlibEncoder};
use gpui::App;
use image::RgbaImage;
use std::{
    io::{Seek, Write},
    process::{Child, Command, Stdio},
    sync::Arc,
    time::Duration,
};

#[derive(Debug, PartialEq)]
struct Sheet {
    width: f64,
    height: f64,
    margin: f64,
    image_w: f64,
    image_h: f64,
    cols: usize,
    rows: usize,
}
impl Sheet {
    fn layout(w: u32, h: u32, print: bool) -> Self {
        let (w, h) = (w as f64, h as f64);
        if !print {
            let scale = (14400. / w.max(h)).min(0.75);
            let width = (w * scale).max(1.);
            let height = (h * scale).max(1.);
            return Self {
                width,
                height,
                margin: 0.,
                image_w: width,
                image_h: height,
                cols: 1,
                rows: 1,
            };
        }
        // A4, 24 pt margins. Keep a normal screenshot on a single page.
        // Very wide tables read left to right and long notes top to bottom.
        let (width, height) = if w > h {
            (841.89, 595.28)
        } else {
            (595.28, 841.89)
        };
        let margin = 24.;
        let (sx, sy) = ((width - 2. * margin) / w, (height - 2. * margin) / h);
        let fit = sx.min(sy);
        let scale = if sx.max(sy) > fit * 1.8 {
            sx.max(sy).min(fit * 48.)
        } else {
            fit
        };
        let scale = scale.min(1.5);
        let count = |n: f64| ((scale / n - 1e-9_f64).ceil() as usize).max(1);
        Self {
            width,
            height,
            margin,
            image_w: w * scale,
            image_h: h * scale,
            cols: count(sx),
            rows: count(sy),
        }
    }
    fn commands(&self, page: usize) -> String {
        let m = self.margin;
        let (w, h) = (self.width - 2. * m, self.height - 2. * m);
        let (iw, ih) = (self.image_w, self.image_h);
        let x = m + ((w - iw) / 2.).max(0.) - w * (page % self.cols) as f64;
        let y = m + (h - ih).min((h - ih) / 2.) + h * (page / self.cols) as f64;
        format!(
            "q\n{m:.4} {m:.4} {w:.4} {h:.4} re W n\n{iw:.4} 0 0 {ih:.4} {x:.4} {y:.4} cm\n/Im0 Do\nQ\n"
        )
    }
}

pub fn encode(image: &RgbaImage, print: bool) -> Result<Vec<u8>> {
    let (w, h) = image.dimensions();
    crate::export::check_size(w, h)?;
    let sheet = Sheet::layout(w, h, print);
    let count = sheet.cols * sheet.rows;
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    // Composite against paper row by row. Neither hidden RGB nor metadata
    // from the original file is ever passed on to the document viewer.
    let mut line = Vec::with_capacity(w as usize * 3);
    for row in image.rows() {
        line.clear();
        for p in row {
            let a = u32::from(p[3]);
            for &c in &p.0[..3] {
                line.push(((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8);
            }
        }
        z.write_all(&line)?;
    }
    let packed = z.finish()?;
    let mut file = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    macro_rules! object {($($arg:tt)*)=>{{
        offsets.push(file.len());
        writeln!(file,"{} 0 obj",offsets.len())?;
        writeln!(file,$($arg)*)?;
    }}}
    object!("<< /Type /Catalog /Pages 2 0 R >>\nendobj");
    let kids = (0..count)
        .map(|i| format!("{} 0 R", 4 + 2 * i))
        .collect::<Vec<_>>()
        .join(" ");
    object!("<< /Type /Pages /Count {count} /Kids [{kids}] >>\nendobj");
    object!(
        "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream",
        packed.len()
    );
    file.extend_from_slice(&packed);
    drop(packed);
    writeln!(file, "\nendstream\nendobj")?;
    for i in 0..count {
        object!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] /Resources << /XObject << /Im0 3 0 R >> >> /Contents {} 0 R >>\nendobj",
            sheet.width,
            sheet.height,
            5 + 2 * i
        );
        let commands = sheet.commands(i);
        object!(
            "<< /Length {} >>\nstream\n{commands}endstream\nendobj",
            commands.len()
        );
    }
    let xref = file.len();
    let size = offsets.len() + 1;
    writeln!(file, "xref\n0 {size}\n0000000000 65535 f ")?;
    for at in offsets {
        writeln!(file, "{at:010} 00000 n ")?;
    }
    writeln!(
        file,
        "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )?;
    Ok(file)
}

fn launch(image: &RgbaImage) -> Result<Child> {
    let mut file = tempfile::tempfile().context("无法创建临时预览文件")?;
    file.write_all(&encode(image, true)?)?;
    file.rewind()?;
    Command::new("evince-previewer")
        .args(["--fd=0", "--mime-type=application/pdf"])
        .stdin(Stdio::from(file))
        .stdout(Stdio::null())
        .spawn()
        .context("无法启动打印预览，请安装 evince")
}
pub fn preview(image: Arc<RgbaImage>, cx: &mut App) -> gpui::Task<()> {
    cx.spawn(async move |cx| {
        let source = image.clone();
        let mut child = match cx
            .background_executor()
            .spawn(async move { launch(&source) })
            .await
        {
            Ok(child) => child,
            Err(e) => {
                cx.update(|cx| crate::save_as::pdf(image, e.to_string(), cx));
                return;
            }
        };
        // Never park a GPUI worker while the user decides whether to print.
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            match child.try_wait() {
                Ok(None) => continue,
                Ok(Some(status)) if status.success() => return,
                _ => {
                    cx.update(|cx| {
                        crate::save_as::pdf(image, "预览器未能打开文档，可另存为 PDF".into(), cx)
                    });
                    return;
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a4_portrait_landscape_and_long_images() {
        let normal = Sheet::layout(1920, 1080, true);
        assert!(normal.width > normal.height);
        assert_eq!(normal.cols * normal.rows, 1);
        assert_eq!(Sheet::layout(926, 2898, true).rows, 3);
        assert_eq!(Sheet::layout(2898, 926, true).cols, 3);
        assert_eq!(Sheet::layout(1, 120000, true).rows, 48);
        assert_eq!(Sheet::layout(1, 120000, false).rows, 1);
        assert_eq!(Sheet::layout(120000, 1, true).cols, 48);
        let mut img = RgbaImage::new(540, 3000);
        let pdf = encode(&img, true).unwrap();
        img[(24, 328)] = image::Rgba([100, 221, 228, 0]);
        assert_eq!(pdf, encode(&img, true).unwrap());
        let t = String::from_utf8_lossy(&pdf);
        assert_eq!(t.matches("/Subtype /Image").count(), 1);
        assert_eq!(t.matches("/Im0 Do").count(), 4);
        let xref = t.split("xref\n0 ").nth(1).unwrap();
        for (i, entry) in xref
            .lines()
            .skip(2)
            .take_while(|l| l.ends_with("n "))
            .enumerate()
        {
            let at = entry[..10].parse::<usize>().unwrap();
            assert!(pdf[at..].starts_with(format!("{} 0 obj\n", i + 1).as_bytes()));
        }
    }
}
