//! Bounded X11 CLIPBOARD import. GPUI 0.3's get_any probes unadvertised
//! targets and has neither an encoded-size cap nor a total INCR deadline.
//! Use its MIME names, but keep external transfers on a private X connection.
use crate::Core;
use anyhow::{Context, Result, ensure};
use gpui::{App, ImageFormat as Mime};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use std::{
    io::Cursor,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{Event, xproto::*},
    rust_connection::RustConnection,
};

static OWN_BYTES: AtomicUsize = AtomicUsize::new(0);

/// Only consulted when XRes confirms that our process still owns the PNG.
/// Keep the decoded length, never a second copy of the user's pixels.
pub fn copied(bytes: usize) {
    OWN_BYTES.store(bytes, Ordering::Relaxed);
}

x11rb::atom_manager! {
    Atoms: Cookies {
        CLIPBOARD,
        TARGETS,
        INCR,
        NEKOPIX_SELECTION,
        PNG: Mime::Png.mime_type().as_bytes(),
        WEBP: Mime::Webp.mime_type().as_bytes(),
        TIFF: Mime::Tiff.mime_type().as_bytes(),
        BMP: Mime::Bmp.mime_type().as_bytes(),
        GIF: Mime::Gif.mime_type().as_bytes(),
        JPEG: Mime::Jpeg.mime_type().as_bytes(),
        JPG: b"image/jpg",
        TIF: b"image/tif",
        X_BMP: b"image/x-bmp",
        X_MS_BMP: b"image/x-ms-bmp",
        X_PNG: b"image/x-png",
    }
}

impl Atoms {
    fn formats(&self) -> [(Atom, ImageFormat); 11] {
        use ImageFormat::*;
        // Prefer PNG and other alpha-capable formats over lossy fallbacks.
        [
            (self.PNG, Png),
            (self.X_PNG, Png),
            (self.WEBP, WebP),
            (self.TIFF, Tiff),
            (self.TIF, Tiff),
            (self.BMP, Bmp),
            (self.X_BMP, Bmp),
            (self.X_MS_BMP, Bmp),
            (self.GIF, Gif),
            (self.JPEG, Jpeg),
            (self.JPG, Jpeg),
        ]
    }
}

struct Selection {
    conn: RustConnection,
    atoms: Atoms,
    owner: Window,
    window: Window,
    deadline: Instant,
}

impl Selection {
    fn open() -> Result<Option<Self>> {
        let (conn, screen) = x11rb::connect(None)?;
        let atoms = Atoms::new(&conn)?.reply()?;
        let owner = conn.get_selection_owner(atoms.CLIPBOARD)?.reply()?.owner;
        if owner == NONE {
            return Ok(None);
        }
        let window = conn.generate_id()?;
        conn.create_window(
            0,
            window,
            conn.setup().roots[screen].root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )?;
        Ok(Some(Self {
            conn,
            atoms,
            owner,
            window,
            deadline: Instant::now() + Duration::from_secs(3),
        }))
    }

    fn ensure_owner(&self) -> Result<()> {
        ensure!(
            self.conn
                .get_selection_owner(self.atoms.CLIPBOARD)?
                .reply()?
                .owner
                == self.owner,
            "剪贴板内容已更换，请再试一次"
        );
        Ok(())
    }

    // Only the owner can delay SelectionNotify. X replies for the window
    // itself come from the server. Discarding this connection also releases
    // a stalled INCR transfer without consuming events from GPUI's display.
    fn request(&self, target: Atom, cap: usize) -> Result<Option<Vec<u8>>> {
        let a = &self.atoms;
        let targets = target == a.TARGETS;
        let expected = if targets {
            AtomEnum::ATOM.into()
        } else {
            target
        };
        let format = if targets { 32 } else { 8 };
        self.conn.convert_selection(
            self.window,
            a.CLIPBOARD,
            target,
            a.NEKOPIX_SELECTION,
            CURRENT_TIME,
        )?;
        self.conn.flush()?;
        let mut incr = false;
        let mut bytes = Vec::new();
        let mut idle = Instant::now() + Duration::from_millis(if targets { 400 } else { 800 });
        loop {
            ensure!(
                Instant::now() < idle.min(self.deadline),
                "剪贴板没有及时响应，请重新复制后重试"
            );
            match self.conn.poll_for_event()? {
                None => {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                }
                Some(Event::SelectionNotify(e))
                    if !incr
                        && e.requestor == self.window
                        && e.selection == a.CLIPBOARD
                        && e.target == target =>
                {
                    if e.property != a.NEKOPIX_SELECTION {
                        return Ok(None);
                    }
                }
                Some(Event::PropertyNotify(e))
                    if incr
                        && e.window == self.window
                        && e.atom == a.NEKOPIX_SELECTION
                        && e.state == Property::NEW_VALUE => {}
                _ => continue,
            }
            // Deleting each property acknowledges the chunk to an INCR owner.
            let left = cap - bytes.len();
            let reply = self
                .conn
                .get_property(
                    true,
                    self.window,
                    a.NEKOPIX_SELECTION,
                    AtomEnum::ANY,
                    0,
                    left.div_ceil(4).max(1).try_into()?,
                )?
                .reply()?;
            if !incr && reply.type_ == a.INCR {
                ensure!(reply.bytes_after == 0, "剪贴板传输信息无效");
                let lower_bound = reply
                    .value32()
                    .and_then(|mut n| n.next())
                    .unwrap_or_default();
                ensure!(lower_bound as usize <= cap, "剪贴板传输超出大小限制");
                incr = true;
            } else {
                if reply.type_ != expected || reply.format != format {
                    ensure!(!incr, "剪贴板传输期间格式发生变化");
                    return Ok(None);
                }
                ensure!(
                    reply.bytes_after == 0 && reply.value.len() <= left,
                    "剪贴板传输超出大小限制"
                );
                if !incr {
                    return Ok(Some(reply.value));
                }
                if reply.value.is_empty() {
                    return Ok(Some(bytes));
                }
                let needed = bytes.len() + reply.value.len();
                if needed > bytes.capacity() {
                    let next = needed.max(bytes.capacity().saturating_mul(2)).min(cap);
                    bytes
                        .try_reserve_exact(next - bytes.len())
                        .context("没有足够的内存接收剪贴板图片")?;
                }
                bytes.extend_from_slice(&reply.value);
            }
            idle = Instant::now() + Duration::from_millis(400);
        }
    }

    fn targets(&self) -> Result<Vec<Atom>> {
        let bytes = self
            .request(self.atoms.TARGETS, 16 * 1024)?
            .unwrap_or_default();
        Ok(bytes
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(u32::from_ne_bytes)
            .collect())
    }
}

fn check_dimensions(w: u32, h: u32, limit: usize) -> Result<()> {
    ensure!(
        w != 0 && h != 0 && u64::from(w) * u64::from(h) <= (limit / 4) as u64,
        "剪贴板图片为空或解码后超过 {} MiB",
        limit / (1024 * 1024)
    );
    Ok(())
}

fn decode(data: &[u8], format: ImageFormat, limit: usize) -> Result<RgbaImage> {
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(120_000);
    limits.max_image_height = Some(120_000);
    limits.max_alloc = Some(limit as u64);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().context("无法读取剪贴板图片头")?;
    let (w, h) = decoder.dimensions();
    check_dimensions(w, h, limit)?;
    ensure!(
        decoder.total_bytes() <= limit as u64,
        "剪贴板图片解码所需内存过大"
    );
    let orientation = decoder.orientation().ok();
    // ImageDecoder decodes a single frame, even for an animated GIF or WebP.
    let mut image = DynamicImage::from_decoder(decoder).context("剪贴板图片无法解码")?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Ok(image.into_rgba8())
}

/// The limit is in decoded RGBA bytes. None lets file, HTML and text imports
/// proceed without issuing a speculative image request to a non-image owner.
pub fn read(cx: &mut App, limit: usize) -> Result<Option<RgbaImage>> {
    let Some(selection) = Selection::open()? else {
        return Ok(None);
    };
    let targets = selection.targets()?;
    let mut error = None;
    for (atom, format) in selection.atoms.formats() {
        if !targets.contains(&atom) {
            continue;
        }
        selection.ensure_owner()?;
        if atom == selection.atoms.PNG
            && cx.global::<Core>().desktop.process(selection.owner) == Some(std::process::id())
        {
            // arboard owns our PNGs. Its local path avoids the maximum X11
            // request length when re-pinning a large screenshot we just copied.
            ensure!(
                OWN_BYTES.load(Ordering::Relaxed) <= limit,
                "剪贴板图片解码后超过 {} MiB",
                limit / (1024 * 1024)
            );
            let local = cx
                .global_mut::<Core>()
                .clip
                .get_image()
                .context("无法读取本次复制的图片")?;
            check_dimensions(local.width.try_into()?, local.height.try_into()?, limit)?;
            let image = RgbaImage::from_raw(
                local.width as u32,
                local.height as u32,
                local.bytes.into_owned(),
            )
            .context("无效的剪贴板图片")?;
            return Ok(Some(image));
        }
        // Allow container headers and lossless coding overhead, not an
        // unbounded reservation from an owner-provided length hint.
        let cap = limit.min(192 * 1024 * 1024).saturating_add(1024 * 1024);
        let Some(data) = selection.request(atom, cap)? else {
            continue;
        };
        if image::guess_format(&data).ok() != Some(format) {
            continue;
        }
        match decode(&data, format, limit) {
            Ok(image) => return Ok(Some(image)),
            Err(e) => error = Some(e),
        }
    }
    match error {
        Some(e) => Err(e),
        None => Ok(None),
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_applies_to_expanded_rgba_not_container_bytes() {
        let source = DynamicImage::new_luma8(384, 256);
        let mut png = Cursor::new(Vec::new());
        source.write_to(&mut png, ImageFormat::Png).unwrap();
        let limit = 384 * 256 * 4;
        let bytes = png.into_inner();
        assert!(bytes.len() < limit / 100);
        assert!(decode(&bytes, ImageFormat::Png, limit - 1).is_err());
        assert_eq!(
            decode(&bytes, ImageFormat::Png, limit).unwrap().len(),
            limit
        );
        assert!(check_dimensions(0, 1, limit).is_err());
        assert!(check_dimensions(u32::MAX, u32::MAX, usize::MAX).is_err());
    }

    #[test]
    fn orientation_is_applied_without_requiring_an_image_file() {
        use image::{ExtendedColorType, ImageEncoder, codecs::jpeg::JpegEncoder};
        // Little-endian EXIF Orientation 6 = rotate 90 degrees clockwise.
        let exif = vec![
            0x49, 0x49, 0x2a, 0, 8, 0, 0, 0, 1, 0, 0x12, 1, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0,
            0,
        ];
        let mut jpeg = Vec::new();
        let mut encoder = JpegEncoder::new(&mut jpeg);
        encoder.set_exif_metadata(exif).unwrap();
        encoder
            .write_image(&[86; 12 * 8 * 3], 12, 8, ExtendedColorType::Rgb8)
            .unwrap();
        let image = decode(&jpeg, ImageFormat::Jpeg, 1024 * 1024).unwrap();
        assert_eq!(image.dimensions(), (8, 12));
        assert_eq!(image[(0, 0)][3], 255);
    }
}
