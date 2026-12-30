//! Present the immutable snapshot on the actual capture window *before* WGPU
//! initializes its surface. The same XID continues to receive key and pointer
//! events. A second window or an XTEST replay could lose or misdirect input.
//! Unsupported visuals and missing RENDER simply use GPUI's normal first draw.
use super::*;
use crate::document::Rect;
use gpui::RenderImage;
use x11rb::connection::RequestConnection;
use x11rb::protocol::render::{Color, ConnectionExt as _, CreatePictureAux, PictOp};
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
pub struct Frozen {
    conn: Arc<RustConnection>,
    id: Pixmap,
    width: u16,
    height: u16,
}
impl Drop for Frozen {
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
                && [visual.red_mask, visual.green_mask, visual.blue_mask]
                    == [0xff0000, 0xff00, 0xff],
            "unsupported root"
        );
        let root = d.root();
        let g = c.get_geometry(root)?.reply()?;
        let (width, height) = (g.width, g.height);
        ensure!(width.max(height) <= 8192, "oversize preview");
        let id = c.generate_id()?;
        c.create_pixmap(24, id, root, width, height)?.check()?;
        let snapshot = Self {
            conn: d.conn.clone(),
            id,
            width,
            height,
        };
        let gc = c.generate_id()?;
        c.create_gc(
            gc,
            id,
            &CreateGCAux::new()
                .subwindow_mode(SubwindowMode::INCLUDE_INFERIORS)
                .graphics_exposures(0),
        )?
        .check()?;
        let copy = c.copy_area(root, id, gc, 0, 0, 0, 0, width, height);
        c.free_gc(gc)?;
        // The popup uses GPUI's separate connection. Finish the copy before
        // handing its XID to that connection.
        copy?.check()?;
        Ok(snapshot)
    }
    pub fn area(&self) -> Rect {
        Rect::new(0, 0, self.width.into(), self.height.into())
    }
    pub fn pixels(self, d: &Desktop) -> Result<RgbaImage> {
        let reply = self
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.id,
                0,
                0,
                self.width,
                self.height,
                u32::MAX,
            )?
            .reply()?;
        let visual = self.conn.setup().roots[d.screen].root_visual;
        d.decode(self.area(), visual, reply)
    }
}

#[derive(Clone)]
pub enum Preview {
    Texture(Arc<RenderImage>),
    Frozen(Pixmap, u16, u16),
}

impl From<&Frozen> for Preview {
    fn from(s: &Frozen) -> Self {
        Self::Frozen(s.id, s.width, s.height)
    }
}

pub fn prepare(
    image: Preview,
    selection: Rect,
    accent: u32,
    dim: u8,
) -> std::rc::Rc<gpui_platform_linux::PopupFrame> {
    gpui_platform_linux::initial_popup_frame(ID, move |xcb, id, depth, scale| {
        let (w, h) = match &image {
            Preview::Texture(tex) => {
                let size = tex.size(0);
                (size.width.0 as u16, size.height.0 as u16)
            }
            Preview::Frozen(_, w, h) => (*w, *h),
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
        let formats = xcb.render_query_pict_formats()?.reply()?;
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
            xcb.render_create_picture(picture, pixmap, fmt.id, &CreatePictureAux::default())?
                .check()?;
            let copied = (|| -> Result<()> {
                match image {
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
                    Preview::Frozen(id, _, _) => {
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
                        xcb.render_create_picture(
                            source,
                            id,
                            rgb.id,
                            &CreatePictureAux::default(),
                        )?
                        .check()?;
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
                        copy?.check()?;
                        log::info!("Presented X11 snapshot before readback");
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
            overlay?;
            // GPUI's bounds are logical. Full-screen capture geometry is physical,
            // even if the HiDPI scale is fractional.
            xcb.configure_window(
                id,
                &ConfigureWindowAux::new()
                    .x(0)
                    .y(0)
                    .width(u32::from(w))
                    .height(u32::from(h)),
            )?
            .check()?;
            xcb.change_window_attributes(
                id,
                &ChangeWindowAttributesAux::new().background_pixmap(pixmap),
            )?
            .check()?;
            xcb.map_window(id)?.check()?;
            xcb.set_input_focus(InputFocus::PARENT, id, x11rb::CURRENT_TIME)?;
            xcb.change_window_attributes(
                id,
                &ChangeWindowAttributesAux::new().background_pixmap(x11rb::NONE),
            )?;
            Ok(())
        })();
        xcb.free_pixmap(pixmap)?;
        xcb.flush()?;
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
) -> Result<()> {
    let (l, t, u, v) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let (w, h) = (i32::from(w), i32::from(h));
    let rect = |x, y, right: i32, bottom: i32| Rectangle {
        x: x as i16,
        y: y as i16,
        width: (right - x) as u16,
        height: (bottom - y) as u16,
    };
    if dim.alpha > 0 {
        c.render_fill_rectangles(
            PictOp::OVER,
            pic,
            dim,
            &[
                rect(0, 0, w, t),
                rect(0, v, w, h),
                rect(0, t, l, v),
                rect(u, t, w, v),
            ],
        )?
        .check()?;
    }
    let p = scale.round().max(1.) as i32;
    c.render_fill_rectangles(
        PictOp::SRC,
        pic,
        fg,
        &[
            rect(l - p, t - p, u + p, t + p),
            rect(l - p, v - p, u + p, v + p),
            rect(l - p, t - p, l + p, v + p),
            rect(u - p, t - p, u + p, v + p),
        ],
    )?
    .check()?;
    Ok(())
}
