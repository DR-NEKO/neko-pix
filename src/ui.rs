//! Shared chrome, embedded icons and native image conversion.
use gpui::{prelude::*, *};
use image::{Frame, RgbaImage};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{borrow::Cow, sync::Arc};

pub struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let data: Option<&'static [u8]> = include!(concat!(env!("OUT_DIR"), "/icons.rs"));
        Ok(data.map(Cow::Borrowed))
    }
    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(vec![])
    }
}
pub const INK: u32 = 0x20303c;
pub const MUTED: u32 = 0x5d707e;
pub const HAIR: u32 = 0xdfe7eb;
pub const HOVER: u32 = 0xeaf1f5;
pub const TEAL: u32 = 0x06796c;
pub const GREEN: u32 = 0xdff6ef;
pub const WHITE: u32 = 0xffffff;

pub fn icon(name: &'static str, color: u32, size: f32) -> Svg {
    svg()
        .path(format!("{name}.svg"))
        .size(px(size))
        .text_color(if color == WHITE {
            rgb(WHITE)
        } else {
            tone(color)
        })
        .flex_none()
}
pub fn row() -> Div {
    div().flex().flex_row().items_center()
}
pub fn panel() -> Div {
    row()
        .bg(tone(WHITE))
        .text_color(tone(INK))
        .text_size(px(13.))
        .rounded(px(11.))
        .p(px(6.))
        .border_1()
        .border_color(tone(HAIR))
        .shadow_lg()
        .gap(px(2.))
}
pub fn sep() -> Div {
    div()
        .bg(tone(HAIR))
        .w(px(1.))
        .h(px(20.))
        .mx(px(4.))
        .flex_none()
}
pub fn action(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    active: bool,
) -> Stateful<Div> {
    let danger = id == "ok" && glyph == "trash";
    let primary = id == "copy" || id == "ok";
    let fg = if primary {
        WHITE
    } else if active {
        TEAL
    } else {
        INK
    };
    row()
        .id(id)
        .flex_none()
        .gap(px(5.))
        .justify_center()
        .rounded(px(7.))
        .min_w(px(33.))
        .h(px(34.))
        .px(px(if label.is_empty() { 6. } else { 9. }))
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .bg(tone(if danger {
            0xae3834
        } else if primary {
            0x08796c
        } else if active {
            GREEN
        } else {
            WHITE
        }))
        .hover(move |s| {
            s.bg(tone(if danger {
                0x92302d
            } else if primary {
                0x006656
            } else {
                HOVER
            }))
        })
        .text_color(if fg == WHITE { rgb(WHITE) } else { tone(fg) })
        .when(!glyph.is_empty(), |d| d.child(icon(glyph, fg, 18.)))
        .when(!label.is_empty(), |d| d.child(label))
}
pub fn native_id(window: &Window) -> u32 {
    match HasWindowHandle::window_handle(window).unwrap().as_raw() {
        RawWindowHandle::Xcb(h) => h.window.get(),
        RawWindowHandle::Xlib(h) => h.window as u32,
        _ => unreachable!("X11 backend required"),
    }
}
pub fn thumbnail_if_large(image: &RgbaImage) -> Option<RgbaImage> {
    // Bound preview textures even for a 60,000 px strip. Exports use the document.
    let (w, h) = image.dimensions();
    if w.max(h) > 8192 {
        let fit = |n: u32| ((n as u64 * 8192 / w.max(h) as u64) as u32).max(1);
        return Some(image::imageops::thumbnail(image, fit(w), fit(h)));
    }
    None
}

// Rotate red and blue together, keeping green and alpha in place.
// Operating on one word avoids four byte stores per pixel on full desktops.
#[inline]
pub(crate) fn swap_red_blue(pixel: [u8; 4]) -> [u8; 4] {
    let word = u32::from_le_bytes(pixel);
    ((word & 0xff00_ff00) | (word.rotate_left(16) & 0x00ff_00ff)).to_le_bytes()
}

/// Share the full-resolution source with the editor or OCR worker. Resize
/// before copying, and write the display-order bytes in a single pass.
pub fn texture_ref(image: &RgbaImage) -> Arc<RenderImage> {
    if let Some(small) = thumbnail_if_large(image) {
        return texture(small);
    }
    let data: Vec<u8> = image
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(swap_red_blue)
        .collect::<Vec<_>>()
        .into_flattened();
    let frame = RgbaImage::from_raw(image.width(), image.height(), data)
        .expect("one BGRA tuple per source pixel");
    Arc::new(RenderImage::new([Frame::new(frame)]))
}
pub fn texture(image: RgbaImage) -> Arc<RenderImage> {
    let mut image = thumbnail_if_large(&image).unwrap_or(image);
    // GPUI takes BGRA bytes even though the source Frame type is named Rgba.
    for p in image.as_chunks_mut::<4>().0 {
        *p = swap_red_blue(*p);
    }
    Arc::new(RenderImage::new([Frame::new(image)]))
}
pub fn logo() -> RgbaImage {
    (*cached_logo()).clone()
}
fn cached_logo() -> Arc<RgbaImage> {
    static LOGO: std::sync::OnceLock<Arc<RgbaImage>> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        Arc::new(
            image::load_from_memory(include_bytes!("../packaging/neko-pix.png"))
                .unwrap()
                .into_rgba8(),
        )
    })
    .clone()
}
pub fn options(bounds: Bounds<Pixels>, popup: bool) -> WindowOptions {
    WindowOptions {
        titlebar: None,
        window_decorations: Some(WindowDecorations::Client),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        kind: if popup {
            WindowKind::PopUp
        } else {
            WindowKind::Normal
        },
        app_id: Some("neko-pix".into()),
        icon: (!popup).then(cached_logo),
        is_resizable: !popup,
        ..Default::default()
    }
}
/// Managed windows can be repositioned by the WM at map time. Configure
/// once after mapping, in native pixels. Never reposition a user drag.
pub fn place(win: &mut Window, cx: &App, width: f32, height: f32) {
    let id = native_id(win);
    let desk = &cx.global::<crate::Core>().desktop;
    desk.undecorate(id);
    let area = desk.work_area();
    let scale = win.scale_factor();
    let w = ((scale * width).round() as i32).min(area.w);
    let h = ((scale * height).round() as i32).min(area.h);
    let x = area.x + (area.w - w) / 2;
    let y = area.y + (area.h - h) / 2;
    win.on_next_frame(move |_, cx| {
        cx.global::<crate::Core>()
            .desktop
            .position(id, x, y, w as u32, h as u32);
    });
}

/// Let a focused dialog clear the user's always-on-top pins. On focus
/// loss, return it to the normal layer so other applications stay usable.
pub fn float_while_active<T: 'static>(win: &mut Window, cx: &mut Context<T>) {
    let id = native_id(win);
    win.on_next_frame(move |_, cx| cx.global::<crate::Core>().desktop.above(id, true));
    cx.observe_window_activation(win, move |_, win, cx| {
        cx.global::<crate::Core>()
            .desktop
            .above(id, win.is_window_active())
    })
    .detach();
}

pub fn at(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
}
pub fn font(cx: &App) -> SharedString {
    cx.global::<crate::Core>().font.clone()
}

/// A focus group of single-line inputs. The active field keeps native IME
/// control over Enter and Escape until composition has completed.
#[derive(Default)]
pub struct Fields(pub Vec<Entity<crate::input::TextInput>>);
impl Fields {
    pub fn new(values: impl IntoIterator<Item = String>, cx: &mut App) -> Self {
        Self(
            values
                .into_iter()
                .map(|v| cx.new(|cx| crate::input::TextInput::new(v, cx)))
                .collect(),
        )
    }
    pub fn set(&self, i: usize, text: String, cx: &mut App) {
        self.0[i].update(cx, |s, cx| s.set(text, cx))
    }
    pub fn text(&self, i: usize, cx: &App) -> String {
        self.0[i].read(cx).text().trim().to_owned()
    }
    pub fn composing(&self, cx: &App) -> bool {
        self.0.iter().any(|i| i.read(cx).is_composing())
    }
    pub fn focus(&self, i: usize, win: &mut Window, cx: &mut App) {
        if let Some(field) = self.0.get(i) {
            field.update(cx, |s, cx| s.focus_all(win, cx))
        }
    }
    pub fn advance(&self, back: bool, win: &mut Window, cx: &mut App) {
        let n = self.0.len();
        if n == 0 {
            return;
        }
        let from = self
            .0
            .iter()
            .position(|i| i.read(cx).focus_handle(cx).is_focused(win))
            .unwrap_or(0);
        self.focus((from + if back { n - 1 } else { 1 }) % n, win, cx)
    }
    pub fn field(&self, i: usize, name: &'static str) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .min_w_0()
            .flex_1()
            .text_size(px(12.))
            .text_color(tone(MUTED))
            .child(name)
            .child(self.0[i].clone())
    }
}
pub fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .bg(tone(WHITE))
        .text_color(tone(INK))
        .text_size(px(13.))
        .p(px(16.))
        .border_1()
        .border_color(tone(HAIR))
        .rounded(px(13.))
        .shadow_lg()
}
pub fn heading(glyph: &'static str, label: &'static str) -> Div {
    row()
        .gap(px(8.))
        .text_size(px(15.))
        .text_color(tone(INK))
        .font_weight(FontWeight::SEMIBOLD)
        .child(icon(glyph, TEAL, 18.))
        .child(label)
}
pub fn muted(text: impl Into<SharedString>) -> Div {
    div()
        .text_color(tone(MUTED))
        .text_size(px(12.))
        .child(text.into())
}
pub fn spacer() -> Div {
    div().flex_1().min_w_0()
}

/// Scale an image into a bounded preview without changing its aspect ratio.
pub fn thumbnail(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let ratio = (width as f32 / image.width() as f32)
        .min(height as f32 / image.height() as f32)
        .min(1.);
    let dim = |n: u32| (n as f32 * ratio).round().max(1.) as u32;
    image::imageops::thumbnail(image, dim(image.width()), dim(image.height()))
}
pub fn titlebar(glyph: &'static str, title: &'static str) -> Div {
    row()
        .flex_none()
        .w_full()
        .h(px(52.))
        .p(px(10.))
        .pl(px(18.))
        .gap(px(6.))
        .bg(tone(WHITE))
        .border_b_1()
        .border_color(tone(HAIR))
        .child(
            heading(glyph, title)
                .flex_1()
                .h_full()
                .on_mouse_down(MouseButton::Left, |_, win, _| win.start_window_move()),
        )
        .child(
            action("minimize-window", "minimize", "", false)
                .on_click(|_, win, _| win.minimize_window()),
        )
        .child(action("close-window", "close", "", false).on_click(|_, win, _| win.remove_window()))
}
pub fn surface(cx: &App) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .font_family(crate::ui::font(cx))
        .text_color(tone(INK))
        .text_size(px(13.))
        .bg(tone(0xf4f7f9))
        .border_1()
        .border_color(tone(HAIR))
        .overflow_hidden()
}
pub fn flat() -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(11.))
        .border_1()
        .border_color(tone(HAIR))
        .bg(tone(WHITE))
        .overflow_hidden()
}
pub fn chip(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    active: bool,
) -> Stateful<Div> {
    action(id, glyph, label, active)
        .min_w(px(27.))
        .h(px(29.))
        .px(px(6.))
        .text_size(px(12.))
        .gap(px(4.))
}
pub fn dynamic(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: impl Into<SharedString>,
    active: bool,
) -> Stateful<Div> {
    let fg = if active { TEAL } else { INK };
    let text = label.into();
    row()
        .id(id)
        .h(px(30.))
        .min_w(px(30.))
        .px(px(if text.is_empty() { 6. } else { 9. }))
        .gap(px(5.))
        .rounded(px(7.))
        .cursor_pointer()
        .justify_center()
        .text_size(px(13.))
        .flex_none()
        .text_color(if fg == WHITE { rgb(WHITE) } else { tone(fg) })
        .bg(tone(if active { GREEN } else { WHITE }))
        .hover(|s| s.bg(tone(HOVER)))
        .when(!glyph.is_empty(), |d| d.child(icon(glyph, fg, 16.)))
        .when(!text.is_empty(), |d| d.child(text))
}

// Restrict theme mapping to chrome. Bitmap data, the eyedropper and palette
// swatches always use the literal color and never pass through this function.
thread_local! {static DARK:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
pub fn set_theme(theme: crate::prefs::Theme, cx: &App) {
    use crate::prefs::Theme;
    let dark = theme == Theme::Dark
        || (theme == Theme::System
            && matches!(
                cx.window_appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ));
    DARK.set(dark);
}
pub fn sync_theme(cx: &mut App) {
    let theme = cx.global::<crate::prefs::Prefs>().theme;
    let previous = DARK.get();
    set_theme(theme, cx);
    if DARK.get() != previous {
        cx.refresh_windows()
    }
}
pub fn tone(c: u32) -> Rgba {
    gpui::rgb(if !DARK.get() {
        c
    } else {
        match c {
            WHITE => 0x202a34,
            INK | 0x192d36 => 0xe4edf3,
            MUTED => 0xa9bdca,
            HAIR => 0x374451,
            HOVER | 0xeef3f5 | 0xebf0f2 => 0x303e4b,
            TEAL | 0x08796e => 0x61debf,
            GREEN | 0xeef8f6 | 0xf1fbf8 => 0x193e3c,
            0xf4f7f9 => 0x131c25,
            0xc9d9df => 0x465766,
            0xbceddf => 0x315f60,
            0xb54129 | 0xbc4141 | 0xb44439 | 0xc95142 | 0xb84040 => 0xff8b7e,
            _ => c,
        }
    })
}

/// Show transparency in previews without modifying the image we deliver.
pub fn checker(pixels: &mut RgbaImage) {
    for (x, y, p) in pixels.enumerate_pixels_mut() {
        let a = u16::from(p[3]);
        if a == 255 {
            continue;
        }
        let base = if (x / 10 + y / 10) % 2 == 0 {
            229u16
        } else {
            245u16
        };
        for c in &mut p.0[0..3] {
            *c = ((u16::from(*c) * a + base * (255 - a) + 127) / 255) as u8;
        }
        p[3] = 255;
    }
}

/// The closest row of a vertical list, including the gaps between rows.
/// GPUI reports child bounds before applying the current scroll offset.
pub fn row_at(scroll: &ScrollHandle, at: Point<Pixels>, count: usize) -> Option<usize> {
    if !scroll.bounds().contains(&at) {
        return None;
    }
    let y = at.y - scroll.offset().y;
    (0..count)
        .filter_map(|i| Some((i, (scroll.bounds_for_item(i)?.center().y - y).abs())))
        .min_by_key(|&(_, distance)| distance)
        .map(|(i, _)| i)
}

/// Advance a dragged list one tick while hovering near a vertical edge.
pub fn scroll_edge(scroll: &ScrollHandle, at: Point<Pixels>) -> bool {
    let bounds = scroll.bounds();
    if !bounds.contains(&at) {
        return false;
    }
    let mut offset = scroll.offset();
    let next = if at.y < bounds.top() + px(18.) {
        (offset.y + px(8.)).min(px(0.))
    } else if at.y > bounds.bottom() - px(18.) {
        (offset.y - px(8.)).max(-scroll.max_offset().y)
    } else {
        return false;
    };
    if next == offset.y {
        return false;
    }
    offset.y = next;
    scroll.set_offset(offset);
    true
}

/// An X11 button grab can deliver valid motion after a quick move has
/// already left a small window. Div::on_mouse_move filters these events.
pub fn grabbed_motion(
    listener: impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, win, _| {
            win.on_mouse_event(move |event: &MouseMoveEvent, phase, win, cx| {
                if phase == DispatchPhase::Capture
                    && event.pressed_button == Some(MouseButton::Left)
                {
                    listener(event, win, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// Delayed help for compact tools. Dropping the task cancels stale tips when
/// the pointer crosses adjacent buttons or the toolbar is hidden.
#[derive(Default)]
pub struct HoverHint {
    pub state: Option<(&'static str, String)>,
    delay: Option<(&'static str, Task<()>)>,
    last_hide: Option<std::time::Instant>,
}
impl HoverHint {
    pub fn set<T: 'static>(
        view: &mut T,
        get: fn(&mut T) -> &mut Self,
        title: &'static str,
        key: String,
        over: bool,
        cx: &mut Context<T>,
    ) {
        let hint = get(view);
        // GPUI can report the previous button's leave after its neighbour's enter.
        if !over && hint.delay.as_ref().is_none_or(|v| v.0 != title) {
            return;
        }
        hint.delay = None;
        if hint.state.take().is_some() {
            hint.last_hide = Some(std::time::Instant::now());
            cx.notify();
        }
        if over {
            // Accelerate browsing only after a tip actually appeared. Sweeping
            // across the toolbar on the way to a click should stay quiet.
            let recent = hint
                .last_hide
                .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(360));
            let delay = std::time::Duration::from_millis(if recent { 50 } else { 320 });
            let wait = cx.spawn(async move |weak, cx| {
                cx.background_executor().timer(delay).await;
                let _ = weak.update(cx, |s, cx| {
                    get(s).state = Some((title, key));
                    cx.notify();
                });
            });
            hint.delay = Some((title, wait));
        }
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::{RgbaImage, texture, texture_ref};
    #[test]
    fn preview_preserves_source_and_alpha() {
        let image = RgbaImage::from_raw(2, 1, vec![1, 2, 3, 4, 255, 79, 0, 0]).unwrap();
        let expected = [3, 2, 1, 4, 0, 79, 255, 0];
        assert_eq!(texture_ref(&image).as_bytes(0).unwrap(), &expected);
        assert_eq!(image[(0, 0)].0, [1, 2, 3, 4]);
        assert_eq!(texture(image).as_bytes(0).unwrap(), &expected);
    }
    #[test]
    fn tall_image_scales_only_the_preview() {
        let image = RgbaImage::new(1, 16384);
        assert_eq!(texture_ref(&image).as_bytes(0).unwrap().len(), 8192 * 4);
        assert_eq!(image.dimensions(), (1, 16384));
    }
}
