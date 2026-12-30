//! Recording-only pointer feedback. The worker never subscribes to keyboard
//! events. QueryPointer supplies modifier bits and coordinates, and XI2 only
//! delivers mouse button presses. No input stream is written to the project.
use super::*;
use crate::document::{Pos, Rect};
use image::{Rgba, RgbaImage};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use x11rb::protocol::{
    shape,
    xinput::{self, ConnectionExt as _},
};

const SIDE: u32 = 60;
const LIFE: Duration = Duration::from_millis(470);
const HOLD: Duration = Duration::from_millis(480);

#[derive(Clone, Copy, Default)]
pub struct Support {
    pub clicks: bool,
    pub modifiers: bool,
}
impl Desktop {
    pub fn hint_support(&self) -> Support {
        let setup = self.conn.setup();
        let screen = &setup.roots[self.screen];
        let mapped = screen
            .allowed_depths
            .iter()
            .flat_map(|d| &d.visuals)
            .any(|v| {
                v.visual_id == screen.root_visual
                    && [v.red_mask, v.green_mask, v.blue_mask] == [0xff0000, 0xff00, 0xff]
            });
        let shape = shape::query_version(self.conn.as_ref())
            .ok()
            .and_then(|r| r.reply().ok())
            .is_some_and(|v| (v.major_version, v.minor_version) >= (1, 1));
        if !shape
            || !mapped
            || setup.image_byte_order != ImageOrder::LSB_FIRST
            || !setup
                .pixmap_formats
                .iter()
                .any(|f| f.depth == screen.root_depth && f.bits_per_pixel == 32)
        {
            return Support::default();
        }
        Support {
            clicks: self
                .conn
                .xinput_xi_query_version(2, 0)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|v| v.major_version >= 2),
            modifiers: true,
        }
    }
}

struct Surface {
    id: Window,
    pixmap: Pixmap,
    gc: Gcontext,
    size: (u16, u16),
    shown: bool,
}
fn spans(img: &RgbaImage, origin: Pos, area: Rect) -> Vec<Rectangle> {
    let mut out = vec![];
    for (y, row) in img.rows().enumerate() {
        let dy = origin.1 + y as i32;
        if dy < area.y || dy >= area.y + area.h {
            continue;
        }
        let mut start = None;
        for (x, px) in row.enumerate() {
            let dx = origin.0 + x as i32;
            let on = px[3] > 0 && dx >= area.x && dx < area.x + area.w;
            if on && start.is_none() {
                start = Some(x);
            }
            if (!on || x + 1 == img.width() as usize)
                && let Some(first) = start.take()
            {
                out.push(Rectangle {
                    x: first as i16,
                    y: y as i16,
                    width: (x - first + usize::from(on)) as u16,
                    height: 1,
                });
            }
        }
    }
    out
}
impl Surface {
    fn new(d: &Desktop, max_w: u16, max_h: u16) -> Result<Self> {
        let c = &d.conn;
        let id = c.generate_id()?;
        let pixmap = c.generate_id()?;
        let gc = c.generate_id()?;
        let screen = &c.setup().roots[d.screen];
        c.create_pixmap(screen.root_depth, pixmap, d.root(), max_w, max_h)?
            .check()?;
        c.create_gc(gc, pixmap, &CreateGCAux::new())?.check()?;
        c.create_window(
            screen.root_depth,
            id,
            d.root(),
            0,
            0,
            max_w,
            max_h,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &CreateWindowAux::new()
                .override_redirect(1)
                .background_pixmap(pixmap),
        )?
        .check()?;
        // Empty input shape before the first map, including during a double click.
        c.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, id, 0, 0, &[])?
            .check()?;
        Ok(Self {
            id,
            pixmap,
            gc,
            size: (max_w, max_h),
            shown: false,
        })
    }
    fn hide(&mut self, d: &Desktop) -> Result<()> {
        if self.shown {
            d.conn.unmap_window(self.id)?;
            self.shown = false;
        }
        Ok(())
    }
    fn present(&mut self, d: &Desktop, mut img: RgbaImage, origin: Pos, area: Rect) -> Result<()> {
        let shape = spans(&img, origin, area);
        if shape.is_empty() {
            return self.hide(d);
        }
        let (w, h) = img.dimensions();
        ensure!(
            w <= u32::from(self.size.0) && h <= u32::from(self.size.1),
            "录屏提示尺寸过大"
        );
        for px in img.pixels_mut() {
            px.0.swap(0, 2);
        }
        let c = &d.conn;
        c.put_image(
            ImageFormat::Z_PIXMAP,
            self.pixmap,
            self.gc,
            w as u16,
            h as u16,
            0,
            0,
            0,
            c.setup().roots[d.screen].root_depth,
            &img,
        )?;
        c.configure_window(
            self.id,
            &ConfigureWindowAux::new()
                .x(origin.0)
                .y(origin.1)
                .width(w)
                .height(h)
                .stack_mode(StackMode::ABOVE),
        )?;
        c.shape_rectangles(
            SO::SET,
            SK::BOUNDING,
            ClipOrdering::UNSORTED,
            self.id,
            0,
            0,
            &shape,
        )?;
        c.clear_area(false, self.id, 0, 0, 0, 0)?;
        if !self.shown {
            c.map_window(self.id)?;
            self.shown = true;
        }
        Ok(())
    }
}
fn pulse(button: u32, t: f32) -> RgbaImage {
    let color = match button {
        1 => [36, 230, 185, 255],
        2 => [255, 190, 50, 255],
        3 => [255, 91, 119, 255],
        _ => [102, 176, 255, 255],
    };
    let r = 11. + 16. * (1. - (1. - t).powi(3));
    RgbaImage::from_fn(SIDE, SIDE, |x, y| {
        let x = x as f32 - (SIDE / 2) as f32;
        let y = y as f32 - (SIDE / 2) as f32;
        let edge = (x.hypot(y) - r).abs();
        Rgba(if edge < 2.8 - 1.5 * t {
            color
        } else if edge < 4. - 1.5 * t {
            [14, 34, 49, 255]
        } else if (4..=7).contains(&button) && {
            let (dx, dy) = if button < 6 {
                (x, if button == 4 { -y } else { y })
            } else {
                (y, if button == 6 { -x } else { x })
            };
            dx.abs() < 8. && (dy - 4. + dx.abs()).abs() < 2.
        } {
            color
        } else {
            [0; 4]
        })
    })
}
fn modifiers(mask: u16, alt: u16, meta: u16) -> String {
    [(4, "Ctrl"), (alt, "Alt"), (1, "Shift"), (meta, "Super")]
        .into_iter()
        .filter_map(|(k, name)| (mask & k != 0).then_some(name))
        .collect::<Vec<_>>()
        .join(" + ")
}
fn keycap(label: &str) -> RgbaImage {
    let (w, h) = crate::annotations::measure_label(label, 20.);
    let (w, h) = (w + 32, h + 18);
    let mut img = RgbaImage::new(w, h);
    for span in crate::launcher::shape(w as i32, h as i32) {
        for x in span.x as u32..(span.x as u32 + u32::from(span.width)).min(w) {
            img.put_pixel(
                x,
                span.y as u32,
                Rgba(if span.y as u32 >= h - 3 {
                    [41, 215, 177, 255]
                } else {
                    [15, 35, 51, 255]
                }),
            );
        }
    }
    crate::annotations::text(&mut img, (16, 7), label, 20., [247, 252, 255, 255]);
    img
}
struct Display {
    d: Desktop,
    area: Rect,
    clicks: Option<Surface>,
    keys: Option<Surface>,
    alt: u16,
    meta: u16,
}
impl Display {
    fn start(area: Rect, clicks: bool, keys: bool) -> Result<Self> {
        let d = Desktop::open()?;
        let support = d.hint_support();
        ensure!(!clicks || support.clicks, "当前 X11 会话不支持点击提示");
        ensure!(!keys || support.modifiers, "当前 X11 会话不支持修饰键提示");
        ensure!(
            !keys || area.w >= 272 && area.h >= 58,
            "修饰键提示需要至少 272 × 58 的区域"
        );
        let map = Keymap::read(&d.conn)?;
        let clicks = if clicks {
            d.conn
                .xinput_xi_select_events(
                    d.root(),
                    &[xinput::EventMask {
                        deviceid: xinput::Device::ALL_MASTER.into(),
                        mask: vec![xinput::XIEventMask::RAW_BUTTON_PRESS],
                    }],
                )?
                .check()?;
            Some(Surface::new(&d, SIDE as u16, SIDE as u16)?)
        } else {
            None
        };
        let keys = if keys {
            Some(Surface::new(&d, 384, 48)?)
        } else {
            None
        };
        Ok(Self {
            d,
            area,
            clicks,
            keys,
            alt: map.alt,
            meta: map.meta,
        })
    }
    fn run(mut self, stop: mpsc::Receiver<()>) -> Result<()> {
        let mut ripple = None;
        let mut last = String::new();
        let mut held = Instant::now();
        let d = &self.d;
        while let Err(mpsc::RecvTimeoutError::Timeout) =
            stop.recv_timeout(Duration::from_millis(if ripple.is_some() {
                23
            } else {
                32
            }))
        {
            let now = Instant::now();
            let mut button = None;
            while let Some(event) = d.conn.poll_for_event()? {
                if let Event::XinputRawButtonPress(e) = event
                    && (1..=7).contains(&e.detail)
                {
                    button = Some(e.detail);
                }
            }
            if button.is_some() || self.keys.is_some() {
                let ptr = d.conn.query_pointer(d.root())?.reply()?;
                let pos = (i32::from(ptr.root_x), i32::from(ptr.root_y));
                let inside = ptr.same_screen && self.area.contains(pos);
                if inside && let Some(b) = button {
                    ripple = Some((b, pos, now));
                }
                if let Some(keys) = &mut self.keys {
                    let label = modifiers(u16::from(ptr.mask), self.alt, self.meta);
                    if inside && !label.is_empty() {
                        held = now;
                        if label != last {
                            let img = keycap(&label);
                            let p = (
                                self.area.x + (self.area.w - img.width() as i32) / 2,
                                self.area.y + self.area.h - 10 - img.height() as i32,
                            );
                            keys.present(d, img, p, self.area)?;
                            last = label;
                        }
                    } else if !inside || now.duration_since(held) > HOLD {
                        keys.hide(d)?;
                        last.clear();
                    }
                }
            }
            if let Some(layer) = &mut self.clicks
                && let Some((b, (x, y), start)) = ripple
            {
                let elapsed = now.duration_since(start);
                if elapsed >= LIFE {
                    ripple = None;
                    layer.hide(d)?;
                } else {
                    let half = (SIDE / 2) as i32;
                    layer.present(
                        d,
                        pulse(b, elapsed.as_secs_f32() / LIFE.as_secs_f32()),
                        (x - half, y - half),
                        self.area,
                    )?;
                }
            }
            d.conn.flush()?;
        }
        Ok(())
    }
}

pub struct Guard {
    stop: mpsc::Sender<()>,
    worker: Option<JoinHandle<()>>,
}
impl Guard {
    pub fn open(area: Rect, clicks: bool, keys: bool) -> Result<Option<Self>> {
        if !clicks && !keys {
            return Ok(None);
        }
        let display = Display::start(area, clicks, keys)?;
        let (stop, rx) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("recording-hints".into())
            .spawn(move || {
                if let Err(e) = display.run(rx) {
                    log::warn!("录屏提示已停止  {e}");
                }
            })?;
        Ok(Some(Self {
            stop,
            worker: Some(worker),
        }))
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modifier_pills_never_include_toggles_or_pointer_bits() {
        assert_eq!(modifiers(0xff02, 8, 64), "");
        assert_eq!(modifiers(0xffff, 8, 64), "Ctrl + Alt + Shift + Super");
        assert_eq!(modifiers(1 << 3 | 1 << 2, 8, 64), "Ctrl + Alt");
        assert!(keycap(&modifiers(0xffff, 8, 64)).width() <= 272)
    }
    #[test]
    fn exact_ring_stays_inside_both_edges_and_center_is_clear() {
        let r = Rect::new(20, 40, 137, 90);
        let p = (r.x - 30, r.y + r.h - 31);
        for b in 1..=7 {
            let img = pulse(b, 0.67);
            let runs = spans(&img, p, r);
            assert!(!runs.is_empty());
            for line in runs {
                for x in line.x..line.x + line.width as i16 {
                    let pt = (p.0 + i32::from(x), p.1 + i32::from(line.y));
                    assert!(r.contains(pt));
                    assert!(img.get_pixel(x as u32, line.y as u32)[3] > 0);
                }
            }
            if b <= 3 {
                assert_eq!(img.get_pixel(30, 30)[3], 0);
            }
        }
    }
}
