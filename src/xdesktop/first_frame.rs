//! Present the immutable snapshot on the actual capture window *before* WGPU
//! initializes its surface. The same XID continues to receive key and pointer
//! events. A second window or an XTEST replay could lose or misdirect input.
//! Unsupported visuals and missing RENDER simply use GPUI's normal first draw.
use super::*;
use crate::document::Rect;
use gpui::RenderImage;
use std::fs::File;
use std::io::Read;
use x11rb::connection::RequestConnection;
use x11rb::protocol::render::{Color, ConnectionExt as _, CreatePictureAux, PictOp};
use x11rb::protocol::shm;
use x11rb::xcb_ffi::XCBConnection;

pub const ID: &str = "neko-pix-capture";

fn color(rgb: u32, alpha: u16) -> Color {
    let channel = |v: u32| ((v & 255) * u32::from(alpha) / 255) as u16;
    Color {
        red: channel(rgb >> 16),
        green: channel(rgb >> 8),
        blue: channel(rgb),
        alpha,
    }
}

/// Keep the original pixels on the server until the capture window is
/// mapped. The dim overlay is painted on a different pixmap. Reading the
/// root after mapping would include the overlay itself.
#[derive(Clone)]
pub struct Frozen {
    snapshot: Arc<Snapshot>,
    pending: std::rc::Rc<std::cell::OnceCell<Readback>>,
}
struct Readback {
    region: Rect,
    receiver: std::sync::mpsc::Receiver<Result<RgbaImage>>,
}

struct Snapshot {
    conn: Arc<RustConnection>,
    id: Pixmap,
    width: u16,
    height: u16,
}
impl Drop for Snapshot {
    fn drop(&mut self) {
        let _ = self.conn.free_pixmap(self.id);
        let _ = self.conn.flush();
    }
}
impl Frozen {
    pub fn capture(d: &Desktop) -> Result<Self> {
        let c = d.conn.as_ref();
        let screen = &c.setup().roots[d.screen];
        let visual = screen
            .allowed_depths
            .iter()
            .flat_map(|d| &d.visuals)
            .find(|v| v.visual_id == screen.root_visual)
            .context("unknown root visual")?;
        ensure!(
            screen.root_depth == 24
                && c.setup().image_byte_order == ImageOrder::LSB_FIRST
                && c.setup()
                    .pixmap_formats
                    .iter()
                    .any(|f| f.depth == 24 && f.bits_per_pixel == 32)
                && [visual.red_mask, visual.green_mask, visual.blue_mask]
                    == [0xff0000, 0xff00, 0xff],
            "unsupported root"
        );
        let root = d.root();
        let g = c.get_geometry(root)?.reply()?;
        let (width, height) = (g.width, g.height);
        ensure!(width.max(height) <= 8192, "oversize preview");
        let id = c.generate_id()?;
        let create = c.create_pixmap(24, id, root, width, height)?;
        let snapshot = Snapshot {
            conn: d.conn.clone(),
            id,
            width,
            height,
        };
        let gc = c.generate_id()?;
        let context = c.create_gc(
            gc,
            id,
            &CreateGCAux::new()
                .subwindow_mode(SubwindowMode::INCLUDE_INFERIORS)
                .graphics_exposures(0),
        )?;
        let copy = c.copy_area(root, id, gc, 0, 0, 0, 0, width, height);
        c.free_gc(gc)?;
        // The popup uses GPUI's separate connection. Finish the copy before
        // handing its XID to that connection.
        c.get_input_focus()?.reply()?;
        create.check()?;
        context.check()?;
        copy?.check()?;
        Ok(Self {
            snapshot: Arc::new(snapshot),
            pending: Default::default(),
        })
    }
    pub fn area(&self) -> Rect {
        Rect::new(
            0,
            0,
            self.snapshot.width.into(),
            self.snapshot.height.into(),
        )
    }
    // Start only after mapping the candidate. GPUI can finish window setup
    // concurrently. Both paths keep the pixmap alive until readback ends.
    pub fn prefetch(&self, region: Rect, executor: &gpui::BackgroundExecutor) {
        let (send, recv) = std::sync::mpsc::sync_channel(1);
        if self
            .pending
            .set(Readback {
                region,
                receiver: recv,
            })
            .is_ok()
        {
            let snapshot = self.snapshot.clone();
            executor
                .spawn(async move {
                    let _ = send.send(snapshot.read(region));
                })
                .detach();
        }
    }
    pub fn pixels(&mut self, region: Rect) -> Result<RgbaImage> {
        if let Some(job) = std::mem::take(&mut self.pending).get()
            && job.region == region
        {
            return job.receiver.recv().context("截图读取任务中断")?;
        }
        self.snapshot.read(region)
    }
}

impl Snapshot {
    // Fetch large ZPixmaps via an X11-owned descriptor. No persistent
    // SysV segment, raw pointer, file on disk or requirement for XShm.
    fn shared_read(&self, region: Rect) -> Result<RgbaImage> {
        let c = self.conn.as_ref();
        let version = shm::query_version(c)?.reply()?;
        ensure!(
            (version.major_version, version.minor_version) >= (1, 2),
            "no MIT-SHM 1.2"
        );
        let id = c.generate_id()?;
        let len = region.w as u32 * region.h as u32 * 4;
        let file = File::from(shm::create_segment(c, id, len, false)?.reply()?.shm_fd);
        let sent = shm::get_image(
            c,
            self.id,
            region.x as i16,
            region.y as i16,
            region.w as u16,
            region.h as u16,
            u32::MAX,
            u8::from(ImageFormat::Z_PIXMAP),
            id,
            0,
        );
        shm::detach(c, id)?;
        let reply = sent?.reply()?;
        ensure!(
            reply.size == len && reply.depth == 24,
            "unexpected XShm image"
        );
        let mut data = Vec::with_capacity(len as usize);
        file.take(u64::from(len)).read_to_end(&mut data)?;
        ensure!(data.len() == len as usize, "incomplete XShm image");
        for pixel in data.as_chunks_mut::<4>().0 {
            *pixel = crate::ui::swap_red_blue(*pixel);
            pixel[3] = 255;
        }
        RgbaImage::from_raw(region.w as u32, region.h as u32, data).context("截图像素不完整")
    }
    fn read(&self, region: Rect) -> Result<RgbaImage> {
        ensure!(
            region.valid()
                && region.intersect(Rect::new(0, 0, self.width.into(), self.height.into()))
                    == Some(region),
            "截图范围无效"
        );
        if region.w * region.h >= 1_500_000
            && std::env::var_os("NEKOPIX_NO_SHM").is_none()
            && let Ok(img) = self.shared_read(region)
        {
            log::info!("Read local X11 snapshot via MIT-SHM");
            return Ok(img);
        }
        // Bounded replies keep x11rb's receive buffer small even on 4K
        // displays. All strips come from one frozen pixmap, never live root.
        let (w, h) = (region.w as usize, region.h as usize);
        let rows = (512 * 1024 / (w * 4)).max(1);
        let mut result = Vec::with_capacity(w * h);
        let mut requests = Vec::new();
        for y in (0..h).step_by(rows) {
            let count = rows.min(h - y);
            requests.push((
                count,
                self.conn.get_image(
                    ImageFormat::Z_PIXMAP,
                    self.id,
                    region.x as i16,
                    (region.y + y as i32) as i16,
                    region.w as u16,
                    count as u16,
                    u32::MAX,
                )?,
            ));
        }
        self.conn.flush()?;
        for (count, request) in requests {
            // GetImage's fixed 32-byte reply header precedes the packed
            // ZPixmap. Avoid the protocol decoder's second copy into a Vec.
            let reply = request.raw_reply()?;
            ensure!(
                reply.len() == 32 + w * count * 4 && reply[1] == 24,
                "截图像素不完整"
            );
            result.extend(
                reply[32..]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&[b, g, r, _]| [r, g, b, 255]),
            );
        }
        RgbaImage::from_raw(w as u32, h as u32, result.into_flattened()).context("截图像素不完整")
    }
}

#[derive(Clone)]
pub enum Preview {
    Texture(Arc<RenderImage>),
    Frozen(Frozen),
}

impl From<&Frozen> for Preview {
    fn from(s: &Frozen) -> Self {
        Self::Frozen(s.clone())
    }
}

pub fn prepare(
    image: Preview,
    selection: Rect,
    accent: u32,
    dim: u8,
    read_area: Rect,
    executor: gpui::BackgroundExecutor,
) -> std::rc::Rc<gpui_platform_linux::PopupFrame> {
    let start = std::time::Instant::now();
    gpui_platform_linux::initial_popup_frame(ID, move |xcb, id, depth, scale| {
        let setup = start.elapsed();
        let (w, h) = match &image {
            Preview::Texture(tex) => {
                let size = tex.size(0);
                (size.width.0 as u16, size.height.0 as u16)
            }
            Preview::Frozen(s) => (s.snapshot.width, s.snapshot.height),
        };
        ensure!(
            matches!(depth, 24 | 32)
                && xcb.setup().image_byte_order == ImageOrder::LSB_FIRST
                && xcb
                    .setup()
                    .pixmap_formats
                    .iter()
                    .any(|f| f.depth == depth && f.bits_per_pixel == 32),
            "unsupported visual"
        );
        // The popup is opaque even on ARGB visuals. Tell Mutter it can
        // skip compositing windows behind the frozen desktop.
        let opaque = xcb.intern_atom(false, b"_NET_WM_OPAQUE_REGION")?;
        let formats = xcb.render_query_pict_formats()?.reply()?;
        if let Ok(atom) = opaque.reply() {
            use x11rb::wrapper::ConnectionExt as _;
            let _ = xcb.change_property32(
                PropMode::REPLACE,
                id,
                atom.atom,
                AtomEnum::CARDINAL,
                &[0, 0, u32::from(w), u32::from(h)],
            );
        }
        let fmt = formats
            .formats
            .iter()
            .find(|f| {
                f.depth == depth
                    && f.direct.red_shift == 16
                    && f.direct.green_shift == 8
                    && f.direct.blue_shift == 0
                    && f.direct.red_mask == 255
                    && f.direct.green_mask == 255
                    && f.direct.blue_mask == 255
                    && (depth == 24 || (f.direct.alpha_shift == 24 && f.direct.alpha_mask == 255))
            })
            .context("unsupported RENDER format")?;
        let pixmap = xcb.generate_id()?;
        let picture = xcb.generate_id()?;
        xcb.create_pixmap(depth, pixmap, id, w, h)?.check()?;
        let drawn = (|| -> Result<()> {
            let mut pending = vec![xcb.render_create_picture(
                picture,
                pixmap,
                fmt.id,
                &CreatePictureAux::default(),
            )?];
            let copied = (|| -> Result<()> {
                match &image {
                    Preview::Texture(tex) => {
                        let gc = xcb.generate_id()?;
                        xcb.create_gc(gc, pixmap, &CreateGCAux::new())?.check()?;
                        let sent = upload(
                            xcb,
                            pixmap,
                            gc,
                            depth,
                            (w, h),
                            tex.as_bytes(0).unwrap_or_default(),
                        );
                        xcb.free_gc(gc)?;
                        sent?;
                    }
                    Preview::Frozen(s) => {
                        // XRender supplies opaque alpha when expanding RGB24
                        // into the GPUI window's usual ARGB32 visual.
                        let rgb = formats
                            .formats
                            .iter()
                            .find(|f| {
                                f.depth == 24
                                    && f.direct.red_shift == 16
                                    && f.direct.green_shift == 8
                                    && f.direct.blue_shift == 0
                                    && f.direct.red_mask == 255
                                    && f.direct.green_mask == 255
                                    && f.direct.blue_mask == 255
                                    && f.direct.alpha_mask == 0
                            })
                            .context("no RGB24 format")?;
                        let source = xcb.generate_id()?;
                        pending.push(xcb.render_create_picture(
                            source,
                            s.snapshot.id,
                            rgb.id,
                            &CreatePictureAux::default(),
                        )?);
                        let copy = xcb.render_composite(
                            PictOp::SRC,
                            source,
                            x11rb::NONE,
                            picture,
                            0,
                            0,
                            0,
                            0,
                            0,
                            0,
                            w,
                            h,
                        );
                        xcb.render_free_picture(source)?;
                        pending.push(copy?);
                    }
                }
                Ok(())
            })();
            let overlay = copied.and_then(|()| {
                draw(
                    xcb,
                    picture,
                    selection,
                    (w, h),
                    color(accent, u16::MAX),
                    color(0x070e1d, (u32::from(dim) * 65535 / 100) as u16),
                    scale,
                )
            });
            xcb.render_free_picture(picture)?;
            pending.extend(overlay?);
            // GPUI's bounds are logical. Full-screen capture geometry is physical,
            // even if the HiDPI scale is fractional.
            let configure = xcb.configure_window(
                id,
                &ConfigureWindowAux::new()
                    .x(0)
                    .y(0)
                    .width(u32::from(w))
                    .height(u32::from(h)),
            )?;
            // Never attach the pixmap until all drawing requests succeeded.
            // GPUI may still map the window on the normal fallback path.
            xcb.get_input_focus()?.reply()?;
            for request in pending {
                request.check()?;
            }
            configure.check()?;
            xcb.change_window_attributes(
                id,
                &ChangeWindowAttributesAux::new().background_pixmap(pixmap),
            )?
            .check()?;
            let mapped = xcb.map_window(id)?;
            let focused = xcb.set_input_focus(InputFocus::PARENT, id, x11rb::CURRENT_TIME)?;
            xcb.get_input_focus()?.reply()?;
            mapped.check()?;
            focused.check()?;
            xcb.change_window_attributes(
                id,
                &ChangeWindowAttributesAux::new().background_pixmap(x11rb::NONE),
            )?;
            Ok(())
        })();
        xcb.free_pixmap(pixmap)?;
        xcb.flush()?;
        if drawn.is_ok()
            && let Preview::Frozen(frame) = image
        {
            log::info!("X11 popup setup {setup:?}, mapped {:?}", start.elapsed());
            frame.prefetch(read_area, &executor);
        }
        drawn
    })
}

fn upload(
    c: &XCBConnection,
    pm: Pixmap,
    gc: Gcontext,
    depth: u8,
    (w, h): (u16, u16),
    data: &[u8],
) -> Result<()> {
    let stride = usize::from(w) * 4;
    ensure!(
        data.len() == stride * usize::from(h),
        "invalid frame length"
    );
    let rows = (c
        .maximum_request_bytes()
        .min(1024 * 1024)
        .saturating_sub(64)
        / stride)
        .max(1);
    // Queue the entire transfer, then check the cookies behind a single
    // barrier. No uninitialised pixmap is ever installed as a background.
    let mut pending = Vec::new();
    for (n, bytes) in data.chunks(rows * stride).enumerate() {
        pending.push(c.put_image(
            ImageFormat::Z_PIXMAP,
            pm,
            gc,
            w,
            (bytes.len() / stride) as u16,
            0,
            (n * rows) as i16,
            0,
            depth,
            bytes,
        )?);
    }
    c.get_input_focus()?.reply()?;
    for sent in pending {
        sent.check()?;
    }
    Ok(())
}

fn draw(
    c: &XCBConnection,
    pic: u32,
    r: Rect,
    (w, h): (u16, u16),
    fg: Color,
    dim: Color,
    scale: f32,
) -> Result<Vec<x11rb::cookie::VoidCookie<'_, XCBConnection>>> {
    let (l, t, u, v) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let (w, h) = (i32::from(w), i32::from(h));
    let rect = |x, y, right: i32, bottom: i32| Rectangle {
        x: x as i16,
        y: y as i16,
        width: (right - x) as u16,
        height: (bottom - y) as u16,
    };
    let mut pending = Vec::with_capacity(2);
    if dim.alpha > 0 {
        pending.push(c.render_fill_rectangles(
            PictOp::OVER,
            pic,
            dim,
            &[
                rect(0, 0, w, t),
                rect(0, v, w, h),
                rect(0, t, l, v),
                rect(u, t, w, v),
            ],
        )?);
    }
    let p = scale.round().max(1.) as i32;
    pending.push(c.render_fill_rectangles(
        PictOp::SRC,
        pic,
        fg,
        &[
            rect(l - p, t - p, u + p, t + p),
            rect(l - p, v - p, u + p, v + p),
            rect(l - p, t - p, l + p, v + p),
            rect(u - p, t - p, u + p, v + p),
        ],
    )?);
    Ok(pending)
}
