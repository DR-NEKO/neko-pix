//! NekoPix addition to GPUI Linux 0.3.0, Apache-2.0.
//! One-shot, main-thread preview for an override-redirect X11 popup.
//! A waiting application may paint immediately before the (possibly slow)
//! renderer is initialized. The real GPUI window receives all input.
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use x11rb::xcb_ffi::XCBConnection;

type StartRenderer = Box<dyn FnOnce() -> anyhow::Result<()>>;
type Paint = Box<dyn FnOnce(&XCBConnection, u32, u8, f32) -> anyhow::Result<()>>;

thread_local! {
    static PENDING: RefCell<Weak<PopupFrame>> = const { RefCell::new(Weak::new()) };
}

pub struct PopupFrame {
    app_id: &'static str,
    paint: RefCell<Option<Paint>>,
    visible: Cell<Option<u32>>,
    start: RefCell<Option<StartRenderer>>,
}

impl PopupFrame {
    /// True only when a native frame has actually been mapped.
    pub fn visible(&self) -> bool {
        self.visible.get().is_some()
    }

    /// Let the first complete GPUI scene replace the native frame.
    pub fn finish(&self) -> anyhow::Result<()> {
        if let Some(start) = self.start.take() {
            start()?;
        }
        self.visible.set(None);
        Ok(())
    }
}

pub(crate) fn on_finish(window: u32, start: impl FnOnce() -> anyhow::Result<()> + 'static) {
    if let Some(frame) = PENDING.with(|p| p.borrow().upgrade())
        && frame.visible.get() == Some(window)
    {
        frame.start.replace(Some(Box::new(start)));
    }
}

pub(crate) fn holding(window: u32) -> bool {
    PENDING.with(|p| {
        p.borrow()
            .upgrade()
            .is_some_and(|t| t.visible.get() == Some(window))
    })
}

/// Lifetime is tied to the caller. No pixels survive a failed or cancelled open.
#[must_use]
pub fn initial_popup_frame(
    app_id: &'static str,
    paint: impl FnOnce(&XCBConnection, u32, u8, f32) -> anyhow::Result<()> + 'static,
) -> Rc<PopupFrame> {
    let ticket = Rc::new(PopupFrame {
        app_id,
        visible: Cell::new(None),
        start: RefCell::new(None),
        paint: RefCell::new(Some(Box::new(paint))),
    });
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
    let Some(frame) = PENDING.with(|p| p.borrow().upgrade()) else {
        return;
    };
    if Some(frame.app_id) == app_id
        && let Some(paint) = frame.paint.take()
    {
        match paint(conn, window, depth, scale) {
            Ok(()) => frame.visible.set(Some(window)),
            Err(err) => log::debug!("X11 initial presentation skipped: {err:#}"),
        }
    }
}

// GPUI asks for a stable atlas at window creation, even if the first
// dispatch tree has only input handlers. Forward to the real atlas once
// the application requests the first interactive frame.
use gpui::{AtlasKey, AtlasTextureId, AtlasTile, DevicePixels, PlatformAtlas, Size};
use std::{
    borrow::Cow,
    sync::{Arc, OnceLock},
};

#[derive(Default)]
pub(crate) struct PreviewAtlas(pub OnceLock<Arc<gpui_renderer_wgpu::WgpuAtlas>>);

impl PlatformAtlas for PreviewAtlas {
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        build: &mut dyn FnMut() -> anyhow::Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> anyhow::Result<Option<AtlasTile>> {
        match self.0.get() {
            Some(atlas) => atlas.get_or_insert_with(key, build),
            None => Ok(None),
        }
    }

    fn remove(&self, key: &AtlasKey) {
        if let Some(atlas) = self.0.get() {
            atlas.remove(key);
        }
    }

    fn remove_where(&self, predicate: &mut dyn FnMut(&AtlasKey) -> bool) {
        if let Some(atlas) = self.0.get() {
            atlas.remove_where(predicate);
        }
    }

    fn texture_bytes(&self, id: AtlasTextureId) -> usize {
        self.0.get().map_or(0, |a| a.texture_bytes(id))
    }

    fn take_glyphs_invalidated(&self) -> bool {
        self.0.get().is_some_and(|a| a.take_glyphs_invalidated())
    }
}
