//! Flattened file output. Only final RGBA pixels cross this boundary.
//! Every format uses the same no-clobber commit, even for automatic saves.
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, RgbaImage, imageops};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Cursor, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    #[default]
    Png,
    Jpeg,
    Webp,
    Bmp,
    Tiff,
    Avif,
    Pdf,
}
impl Format {
    pub const ALL: [Self; 7] = [
        Self::Png,
        Self::Jpeg,
        Self::Webp,
        Self::Bmp,
        Self::Tiff,
        Self::Avif,
        Self::Pdf,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
            Self::Bmp => "BMP",
            Self::Tiff => "TIFF",
            Self::Avif => "AVIF",
            Self::Pdf => "PDF",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            Self::Avif => "avif",
            Self::Pdf => "pdf",
        }
    }
    pub fn alpha(self) -> bool {
        matches!(self, Self::Png | Self::Webp | Self::Tiff | Self::Avif)
    }
    pub fn lossy(self) -> bool {
        matches!(self, Self::Jpeg | Self::Avif)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Options {
    pub dir: String,
    pub template: String,
    pub format: Format,
    pub quality: u8,
    pub transparent: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            dir: String::new(),
            template: "NekoPix-{date}-{time}-{ms}".to_owned(),
            format: Format::Png,
            quality: 92,
            transparent: true,
        }
    }
}
pub fn directory(input: &str) -> Result<PathBuf> {
    let path = if input.is_empty() {
        crate::pictures_dir()
    } else if input == "~" || input.starts_with("~/") {
        directories::BaseDirs::new()
            .context("未找到主目录")?
            .home_dir()
            .join(input.get(2..).unwrap_or_default().trim_start_matches('/'))
    } else {
        PathBuf::from(input)
    };
    ensure!(
        path.is_absolute() && !input.chars().any(char::is_control),
        "目录请用绝对路径或 ~/ 开头"
    );
    Ok(path)
}

#[derive(Clone, Copy)]
pub struct Stamp {
    pub date: u32,
    pub time: u32,
    pub millis: u32,
}
impl Stamp {
    pub fn now() -> Self {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Self::at(elapsed)
    }
    pub fn at(elapsed: std::time::Duration) -> Self {
        let secs = elapsed.as_secs() as libc::time_t;
        let mut fields = std::mem::MaybeUninit::<libc::tm>::uninit();
        // SAFETY: localtime_r writes the complete struct on success and does
        // not keep either pointer. Both are valid for the entire call.
        let tm = unsafe {
            if libc::localtime_r(&secs, fields.as_mut_ptr()).is_null() {
                return Self {
                    date: 19700101,
                    time: 0,
                    millis: 0,
                };
            }
            fields.assume_init()
        };
        Self {
            date: ((tm.tm_year + 1900) * 10000 + (tm.tm_mon + 1) * 100 + tm.tm_mday) as u32,
            time: (tm.tm_hour * 10000 + tm.tm_min * 100 + tm.tm_sec) as u32,
            millis: elapsed.subsec_millis(),
        }
    }
    pub fn expand(self, raw: &str, dims: (u32, u32)) -> String {
        raw.replace("{date}", &format!("{:08}", self.date))
            .replace("{month}", &format!("{:06}", self.date / 100))
            .replace(
                "{orientation}",
                match dims.0.cmp(&dims.1) {
                    std::cmp::Ordering::Equal => "方形",
                    std::cmp::Ordering::Less => "竖版",
                    std::cmp::Ordering::Greater => "横版",
                },
            )
            .replace("{time}", &format!("{:06}", self.time))
            .replace("{ms}", &format!("{:03}", self.millis))
            .replace("{w}", &dims.0.to_string())
            .replace("{h}", &dims.1.to_string())
    }
}
impl Options {
    pub fn validate(&self) -> Result<()> {
        ensure!((1..=100).contains(&self.quality), "质量须为 1 到 100");
        ensure!(self.dir.len() <= 3500, "目录太长");
        self.target((100000, 100000), Stamp::now()).map(|_| ())
    }
    pub fn target(&self, dims: (u32, u32), when: Stamp) -> Result<(PathBuf, String)> {
        self.target_ext(dims, when, self.format.ext())
    }
    pub fn target_ext(
        &self,
        dims: (u32, u32),
        when: Stamp,
        extension: &str,
    ) -> Result<(PathBuf, String)> {
        ensure!(
            !extension.is_empty() && extension.bytes().all(|b| b.is_ascii_alphanumeric()),
            "无效文件后缀"
        );
        let dir = when
            .expand(self.dir.trim(), dims)
            .replace("{ext}", extension);
        ensure!(!dir.contains(['{', '}']), "目录中有未知占位符");
        let mut name = when
            .expand(self.template.trim(), dims)
            .replace("{ext}", extension);
        if let Some((stem, ext)) = name.rsplit_once('.')
            && (extension.eq_ignore_ascii_case(ext)
                || Format::ALL.iter().any(|f| {
                    f.ext().eq_ignore_ascii_case(ext) || f.name().eq_ignore_ascii_case(ext)
                }))
        {
            name = stem.to_owned()
        }
        ensure!(
            !name.trim().is_empty()
                && name.len() <= 230
                && !name.starts_with('.')
                && !name.contains(['/', '\\', '{', '}'])
                && !name.chars().any(char::is_control),
            "文件名为空、过长或含无效字符"
        );
        Ok((directory(&dir)?, name))
    }
    pub fn save(&self, img: &RgbaImage, dimensions: (u32, u32)) -> Result<PathBuf> {
        let (dir, stem) = self.target(dimensions, Stamp::now())?;
        let bytes = self.encode(img, dimensions)?;
        commit(&dir, &stem, self.format.ext(), &bytes)
    }
    pub fn encode(&self, img: &RgbaImage, (w, h): (u32, u32)) -> Result<Vec<u8>> {
        check_size(w, h)?;
        ensure!(img.width() > 0 && img.height() > 0, "图片为空");
        let mut rgba = if img.dimensions() == (w, h) {
            std::borrow::Cow::Borrowed(img)
        } else {
            std::borrow::Cow::Owned(resize_alpha(img, w, h))
        };
        if self.format == Format::Pdf {
            return crate::paper::encode(&rgba, false);
        }
        // Composite over paper for formats without transparency. Ensure
        // fully transparent source pixels cannot leak hidden RGB values.
        if rgba.pixels().any(|p| p[3] != 255) {
            let keep_alpha = self.transparent && self.format.alpha();
            for p in rgba.to_mut().pixels_mut() {
                let a = p.0[3] as u32;
                if !keep_alpha {
                    for c in &mut p.0[..3] {
                        *c = ((u32::from(*c) * a + 255 * (255 - a) + 127) / 255) as u8;
                    }
                    p[3] = 255
                } else if a == 0 {
                    p.0 = [0; 4]
                }
            }
        }
        let mut out = Cursor::new(Vec::new());
        match self.format {
            Format::Pdf => unreachable!(),
            Format::Jpeg => {
                let rgb = rgb_bytes(&rgba);
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, self.quality)
                    .write_image(&rgb, w, h, ExtendedColorType::Rgb8)?;
            }
            Format::Avif => {
                ensure!(
                    w <= 16384 && h <= 16384 && u64::from(w) * u64::from(h) <= 16_777_216,
                    "AVIF 建议缩至 1600 万像素以内，单边不超过 16384"
                );
                image::codecs::avif::AvifEncoder::new_with_speed_quality(&mut out, 8, self.quality)
                    .with_num_threads(Some(2))
                    .write_image(&rgba, w, h, ExtendedColorType::Rgba8)?;
            }
            Format::Bmp => {
                DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, rgb_bytes(&rgba)).unwrap())
                    .write_to(&mut out, ImageFormat::Bmp)?
            }
            Format::Tiff => rgba.write_to(&mut out, ImageFormat::Tiff)?,
            Format::Png => rgba.write_to(&mut out, ImageFormat::Png)?,
            Format::Webp => rgba.write_to(&mut out, ImageFormat::WebP)?,
        }
        Ok(out.into_inner())
    }
}
/// Lanczos filtering must operate on associated color. Otherwise invisible
/// pixels bleed into neighboring text, especially around transparent cutouts.
pub fn resize_alpha(img: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    let filter = imageops::FilterType::Lanczos3;
    if img.pixels().all(|p| p[3] == 255) {
        return imageops::resize(img, w, h, filter);
    }
    let mut premultiplied = img.clone();
    for p in premultiplied.pixels_mut() {
        let a = u32::from(p[3]);
        for c in &mut p.0[..3] {
            *c = ((u32::from(*c) * a + 127) / 255) as u8;
        }
    }
    let mut out = imageops::resize(&premultiplied, w, h, filter);
    for p in out.pixels_mut() {
        let a = u32::from(p[3]);
        for c in &mut p.0[..3] {
            *c = (u32::from(*c) * 255 + a / 2)
                .checked_div(a)
                .unwrap_or_default()
                .min(255) as u8;
        }
    }
    out
}

pub fn check_size(w: u32, h: u32) -> Result<()> {
    ensure!(
        w > 0 && h > 0 && w.max(h) <= 120000 && u64::from(w) * u64::from(h) <= 64_000_000,
        "尺寸须大于 0，最多 6400 万像素，单边不超过 12 万"
    );
    Ok(())
}
fn rgb_bytes(rgba: &RgbaImage) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(rgba.len() / 4 * 3);
    for p in rgba.pixels() {
        bytes.extend_from_slice(&p.0[..3])
    }
    bytes
}
fn candidates(dir: &Path, stem: &str, ext: &str) -> impl Iterator<Item = PathBuf> {
    (0..10000).map(move |i| {
        if i == 0 {
            dir.join(format!("{stem}.{ext}"))
        } else {
            dir.join(format!("{stem} ({i}).{ext}"))
        }
    })
}

/// Read-only hint for the save dialog. Treat even a dangling symlink as in use.
/// A concurrent save may still get there first, so commit retries independently.
pub fn preview_path(dir: &Path, stem: &str, ext: &str) -> Result<PathBuf> {
    for path in candidates(dir, stem, ext) {
        match path.symlink_metadata() {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(path),
            Err(e) => return Err(e.into()),
        }
    }
    anyhow::bail!("同名文件过多，请换个文件名")
}

pub fn commit(dir: &Path, stem: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf> {
    ensure!(
        !stem.contains('/') && !ext.contains('/') && !stem.is_empty(),
        "无效文件名"
    );
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .context("无法创建输出目录")?;
    let mut file = tempfile::Builder::new()
        .prefix(".neko-")
        .tempfile_in(dir)
        .context("目录不可写")?;
    file.write_all(bytes).context("写入失败，请检查可用空间")?;
    file.as_file().sync_all()?;
    for path in candidates(dir, stem, ext) {
        match file.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => file = e.file,
            Err(e) => return Err(e.error.into()),
        }
    }
    anyhow::bail!("同名文件过多，请换个文件名")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_never_reserves_a_file_and_commit_handles_races() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("相册");
        let first = preview_path(&dir, "照片", "jpg").unwrap();
        assert!(!dir.exists());
        fs::create_dir(&dir).unwrap();
        std::os::unix::fs::symlink("missing", &first).unwrap();
        let next = preview_path(&dir, "照片", "jpg").unwrap();
        assert_eq!(next, dir.join("照片 (1).jpg"));
        assert!(!next.exists());
        fs::write(&next, "original").unwrap();
        let saved = commit(&dir, "照片", "jpg", b"new").unwrap();
        assert_eq!(saved, dir.join("照片 (2).jpg"));
        assert!(first.is_symlink());
        assert_eq!(fs::read(&next).unwrap(), b"original");
    }

    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn transparent_rgb_cannot_bleed_into_resized_export() {
        let mut first = RgbaImage::from_pixel(10, 8, image::Rgba([0, 255, 0, 255]));
        let mut second = first.clone();
        for y in 0..8 {
            for x in 0..5 {
                first[(x, y)] = image::Rgba([255, 0, 0, 0]);
                second[(x, y)] = image::Rgba([0, 0, 255, 0]);
            }
        }
        for transparent in [true, false] {
            let opts = Options {
                transparent,
                ..Default::default()
            };
            for dims in [(5, 4), (20, 16)] {
                assert_eq!(
                    opts.encode(&first, dims).unwrap(),
                    opts.encode(&second, dims).unwrap()
                );
            }
        }
    }

    #[test]
    fn formats_and_alpha() {
        let mut source = RgbaImage::from_pixel(40, 28, image::Rgba([29, 150, 241, 255]));
        source[(0, 0)] = image::Rgba([99, 22, 34, 0]);
        for format in Format::ALL {
            let options = Options {
                format,
                ..Default::default()
            };
            let bytes = options.encode(&source, source.dimensions()).unwrap();
            match format {
                Format::Pdf => {
                    assert!(bytes.starts_with(b"%PDF-1.4") && bytes.ends_with(b"%%EOF\n"));
                    let start = String::from_utf8_lossy(&bytes)
                        .split("startxref\n")
                        .last()
                        .unwrap()
                        .lines()
                        .next()
                        .unwrap()
                        .parse::<usize>()
                        .unwrap();
                    assert_eq!(&bytes[start..start + 5], b"xref\n");
                }
                Format::Avif => assert_eq!(image::guess_format(&bytes).unwrap(), ImageFormat::Avif),
                _ => {
                    let img = image::load_from_memory(&bytes).unwrap().to_rgba8();
                    assert_eq!(img.dimensions(), (40, 28));
                    if format.alpha() {
                        assert_eq!(img[(0, 0)].0, [0; 4])
                    } else if !format.lossy() {
                        assert_eq!(img[(0, 0)].0, [255; 4])
                    }
                }
            }
        }
    }
    #[test]
    fn no_clobber_and_bad_paths() {
        let dir = tempfile::tempdir().unwrap();
        let mut options = Options {
            dir: dir.path().join("{date}").display().to_string(),
            template: "图-{w}x{h}.png".into(),
            ..Default::default()
        };
        let source = RgbaImage::new(2, 3);
        let p = options.save(&source, (9, 8)).unwrap();
        assert_eq!(p.file_name().unwrap(), "图-9x8.png");
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::write(&p, b"keep me").unwrap();
        let p2 = options.save(&source, (9, 8)).unwrap();
        assert_eq!(p2.file_name().unwrap(), "图-9x8 (1).png");
        assert_eq!(&fs::read(&p).unwrap(), b"keep me");
        assert_eq!(image::image_dimensions(&p2).unwrap(), (9, 8));
        for s in ["../escape", "/x", ".", " {bad}", "test\0bad"] {
            options.template = s.into();
            assert!(options.validate().is_err())
        }
        for dims in [
            (0, 1),
            (5, 0),
            (200000, 1),
            (9000, 9000),
            (u32::MAX, u32::MAX),
        ] {
            assert!(options.encode(&source, dims).is_err())
        }
    }
}
