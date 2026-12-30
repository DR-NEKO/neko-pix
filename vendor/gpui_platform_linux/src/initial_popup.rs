//! NekoPix addition to GPUI Linux 0.3.0, Apache-2.0.
//! One-shot, main-thread preview for an override-redirect X11 popup.
//! A waiting application may paint immediately before the (possibly slow)
//! renderer is initialized. The real GPUI window receives all input.
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use x11rb::xcb_ffi::XCBConnection;

type Paint = Box<dyn FnOnce(&XCBConnection, u32, u8, f32) -> anyhow::Result<()>>;

thread_local! {
    static PENDING: RefCell<Weak<PopupFrame>> = const { RefCell::new(Weak::new()) };
}

pub struct PopupFrame {
    app_id: &'static str,
    paint: RefCell<Option<Paint>>,
}

/// Lifetime is tied to the caller. No pixels survive a failed or cancelled open.
#[must_use]
pub fn initial_popup_frame(
    app_id: &'static str,
    paint: impl FnOnce(&XCBConnection, u32, u8, f32) -> anyhow::Result<()> + 'static,
) -> Rc<PopupFrame> {
    let ticket = Rc::new(PopupFrame { app_id, paint: RefCell::new(Some(Box::new(paint))) });
    PENDING.with(|p| p.replace(Rc::downgrade(&ticket)));
    ticket
}

pub(crate) fn paint_if_requested(
    app_id: Option<&str>,
    conn: &XCBConnection,
    window: u32,
    depth: u8,
    scale: f32,
) {
    let Some(frame) = PENDING.with(|p| p.borrow().upgrade()) else { return };
    if Some(frame.app_id) == app_id
        && let Some(paint) = frame.paint.take()
        && let Err(err) = paint(conn, window, depth, scale)
    {
        log::debug!("X11 initial presentation skipped: {err:#}");
    }
}
