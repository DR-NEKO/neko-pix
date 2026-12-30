//! One immutable screen snapshot, a movable pixel-space selection and a
//! separate annotation history. Only the selected pixels ever leave this view.
mod audit;
mod beauty;
mod canvas;
mod controls;
mod events;
mod selection;
mod shapes;
mod styles;
mod toolbar;
use styles::Ink;
mod watermark;
use crate::{
    Capture, Core,
    annotations::{Annotations, Style, Tool, Typeface},
    color::Format,
    copy_text,
    document::{Document, Meta, Pos, Rect},
    history::History,
    input::TextInput,
    ocr_view,
    pin::{self, Pin},
    prefs::{self, Prefs},
    save_as,
    ui::*,
};
use gpui::{prelude::*, *};
use image::RgbaImage;
use selection::{Scope, Targets};
use std::sync::Arc;

pub type ToolSpec = (Tool, &'static str, &'static str, &'static str);
pub const TOOLS: [ToolSpec; 16] = [
    (Tool::Move, "move", "选择与移动", "V"),
    (Tool::Rect, "rect", "矩形", "B"),
    (Tool::Ellipse, "ellipse", "椭圆", "O"),
    (Tool::Arrow, "arrow", "箭头", "A"),
    (Tool::Pen, "pen", "画笔", "P"),
    (Tool::Highlight, "highlight", "荧光笔", "H"),
    (Tool::Text, "text", "文字", "T"),
    (Tool::Number, "number", "序号", "N"),
    (Tool::Pixelate, "pixelate", "马赛克", "M"),
    (Tool::Mask, "mask", "实色遮挡", "X"),
    (Tool::Line, "line", "直线", "I"),
    (Tool::Polyline, "polyline", "折线", "J"),
    (Tool::Blur, "blur", "模糊", "U"),
    (Tool::Eraser, "eraser", "橡皮擦", "E"),
    (Tool::Spot, "spot", "聚光灯", "F"),
    (Tool::Loupe, "loupe", "局部放大", "Z"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    More,
    Font,
    Ink(Ink),
    Metric(styles::Metric),
    Size,
    Stamp,
}
struct Entry {
    at: Pos,
    index: Option<usize>,
    input: Entity<TextInput>,
}
const COLORS: [u32; 7] = [
    0xff554f, 0xffac33, 0xf7e34c, 0x16c491, 0x3688fc, 0x151b24, 0xffffff,
];
#[derive(Clone, Copy)]
enum Drag {
    Select(Pos),
    Move(Pos, Rect),
    Size(usize, Rect, Pos),
    Draw,
    Erase,
    Object {
        index: usize,
        anchor: Pos,
        handle: Option<usize>,
    },
}
#[derive(Default)]
struct LastStyles(std::collections::HashMap<Tool, Style>);
impl Global for LastStyles {}

#[derive(Clone, Copy)]
enum Picker {
    Ink(Ink),
    Clipboard,
}

pub struct Editor {
    returning: bool,
    focus: FocusHandle,
    recording: Option<crate::media::Request>,
    base: Arc<RgbaImage>,
    meta: Meta,
    texture: std::cell::OnceCell<Arc<RenderImage>>,
    preview: Option<std::rc::Rc<gpui_platform_linux::PopupFrame>>,
    // During native presentation base can contain just the hovered window.
    // All interactive editing uses the original, full frozen pixmap.
    partial: Option<(Frozen, Rect)>,
    interactive: bool,
    marked: Option<Arc<RenderImage>>,
    patch: Option<(Rect, Arc<RenderImage>)>,
    marks: Annotations,
    targets: Targets,
    spec: Capture,
    picked: Option<usize>,
    crop: bool,
    panel: Option<Panel>,
    stamp: watermark::Options,
    audit: Option<audit::Audit>,
    quick_read: Option<crate::ocr::Job>,
    probe: crate::codes_view::Probe,
    codes: Option<Entity<crate::codes_view::Sheet>>,
    saving: Option<Entity<save_as::Form>>,
    cut: Option<crate::cutout::Selection>,
    cutting: Option<shapes::Pad>,
    beauty: Option<beauty::Studio>,
    last_look: Option<crate::frame::Style>,
    fields: Fields,
    ratio: Option<Pos>,
    draft_ratio: Option<Pos>,
    format: Format,
    template: String,
    hover: HoverHint,
    hover_tool: Option<&'static str>,
    picker: Option<Picker>,
    nudge_origin: Option<Pos>,
    scale: f32,
    selected: Option<Rect>,
    edge_candidate: Option<Rect>,
    handle_size: u8,
    pointer: Pos,
    drag: Option<Drag>,
    // Pointer and selection at the start of a temporary Space-drag.
    pan: Option<(Pos, Rect)>,
    before_drag: Option<Rect>,
    before_candidate: Option<Rect>,
    // A copy or pin shortcut may precede ButtonRelease by one event.
    on_release: Option<&'static str>,
    tool: Tool,
    style: Style,
    styles: std::collections::HashMap<Tool, Style>,
    hidden: bool,
    notice: String,
    entry: Option<Entry>,
    owner: Option<WindowHandle<Pin>>,
    dirty: bool,
    magnify: bool,
    auto_lens: bool,
    format_shift: bool,
    shift_down: bool,
}

// Pixel mapping also permits editing a pin at a display-only zoom level.
#[derive(Clone, Copy)]
struct View {
    dx: f32,
    dy: f32,
    scale: f32,
    w: f32,
    h: f32,
}
impl View {
    fn to_source(self, at: Point<Pixels>) -> Pos {
        (
            ((f32::from(at.x) - self.dx) / self.scale).round() as i32,
            ((f32::from(at.y) - self.dy) / self.scale).round() as i32,
        )
    }
    fn pos(self, (x, y): Pos) -> (f32, f32) {
        (
            self.dx + x as f32 * self.scale,
            self.dy + y as f32 * self.scale,
        )
    }
    fn rect(self, r: Rect) -> (f32, f32, f32, f32) {
        let (x, y) = self.pos((r.x, r.y));
        (x, y, r.w as f32 * self.scale, r.h as f32 * self.scale)
    }
}
use crate::xdesktop::first_frame::{Frozen, Preview};

enum Source {
    Ready(Box<Document>),
    Snapshot(Frozen),
}

pub fn open(spec: Capture, with_cursor: bool, cx: &mut App) -> anyhow::Result<()> {
    let start = std::time::Instant::now();
    let d = &cx.global::<Core>().desktop;
    let source = if !with_cursor
        && !spec.screen
        && spec.initial.is_none()
        && !spec.immediate
        && std::env::var_os("NEKOPIX_NO_PREVIEW").is_none()
        && std::env::var_os("NEKOPIX_NO_PIXMAP").is_none()
        && let Ok(frame) = Frozen::capture(d)
    {
        Source::Snapshot(frame)
    } else {
        Source::Ready(Box::new(Document::new(d.screenshot(with_cursor)?)))
    };
    let frozen = start.elapsed();
    let targets = Targets::new(d);
    log::info!(
        "X11 capture frozen {frozen:?}, targets ready {:?}",
        start.elapsed()
    );
    launch(source, targets, None, spec, None, None, cx);
    Ok(())
}
pub fn busy(cx: &App) -> bool {
    crate::find_window::<Editor>(cx).is_some()
        || cx.global::<Core>().screenshot_pending
        || crate::media::busy(cx)
        || crate::workflow::busy(cx)
}
pub fn edit(doc: Document, owner: WindowHandle<Pin>, cx: &mut App) {
    if busy(cx) {
        return;
    }
    cx.global_mut::<Core>().screenshot_pending = true;
    let spec = Capture {
        private: doc.meta.private,
        ..Default::default()
    };
    launch(
        Source::Ready(Box::new(doc)),
        Targets::default(),
        Some(owner),
        spec,
        None,
        None,
        cx,
    )
}
/// Keep the original frozen screen and editable marks in memory only
/// while the review window is open. The OCR worker receives flat pixels.
pub struct Resume {
    doc: Document,
    targets: Targets,
    spec: Capture,
    owner: Option<WindowHandle<Pin>>,
    cut: Option<crate::cutout::Selection>,
}
impl Resume {
    pub fn restore(self, cx: &mut App) {
        cx.global_mut::<Core>().screenshot_pending = true;
        launch(
            Source::Ready(Box::new(self.doc)),
            self.targets,
            self.owner,
            self.spec,
            None,
            self.cut,
            cx,
        )
    }
}
pub fn record_area(previous: crate::media::Request, cx: &mut App) {
    if busy(cx) {
        return;
    }
    cx.global_mut::<Core>().screenshot_pending = true;
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(170))
            .await;
        cx.update(|cx| {
            let desk = &cx.global::<Core>().desktop;
            match desk.screenshot(false) {
                Ok(img) => {
                    let targets = Targets::new(desk);
                    let spec = Capture {
                        private: previous.private,
                        ..Default::default()
                    };
                    launch(
                        Source::Ready(Box::new(Document::new(img))),
                        targets,
                        None,
                        spec,
                        Some(previous),
                        None,
                        cx,
                    )
                }
                Err(e) => {
                    cx.global_mut::<Core>().screenshot_pending = false;
                    crate::report(format!("无法重新框选  {e}"), cx)
                }
            }
        })
    })
    .detach()
}
fn launch(
    source: Source,
    targets: Targets,
    owner: Option<WindowHandle<Pin>>,
    spec: Capture,
    recording: Option<crate::media::Request>,
    cut: Option<crate::cutout::Selection>,
    cx: &mut App,
) {
    #[cfg(target_env = "gnu")]
    {
        cx.global_mut::<Core>().release_pages = None;
    }
    let desktop = &cx.global::<Core>().desktop;
    let (w, h) = desktop.size();
    let pointer = desktop.pointer();
    let area = match &source {
        Source::Ready(doc) => Rect::of(&doc.base),
        Source::Snapshot(frame) => frame.area(),
    };
    let selected = if owner.is_some() {
        Some(spec.initial.unwrap_or(area))
    } else if spec.screen {
        Some(targets.monitor(pointer, area))
    } else {
        spec.initial
    };
    if selected.is_some_and(|r| !r.valid() || r.intersect(area) != Some(r)) {
        cx.global_mut::<Core>().screenshot_pending = false;
        return crate::report("指定区域超出当前桌面，请检查坐标和分辨率", cx);
    }
    if let Some(plan) = spec.plan
        && spec.immediate
    {
        cx.global_mut::<Core>().screenshot_pending = false;
        if let (Some(sel), Source::Ready(doc)) = (selected, source) {
            let mut data = if sel == area {
                *doc
            } else {
                Document::new(sel.crop(&doc.base))
            };
            data.meta.private = spec.private;
            if let Err(e) = crate::workflow::capture(data, Some(sel), plan, cx) {
                crate::report(e.to_string(), cx)
            }
        } else {
            crate::report("请先指定立即执行的截图范围", cx)
        }
        return;
    }
    let prefs = cx.global::<Prefs>().clone();
    let preview = match &source {
        Source::Ready(doc) => Preview::Texture(texture_ref(&doc.base)),
        Source::Snapshot(frame) => Preview::from(frame),
    };
    let mut opts = options(at(0., 0., w as f32, h as f32), true);
    // Never present the unmarked base of an edited or masked document.
    let candidate = targets.current(pointer, area);
    let mut read_area = area;
    let initial = if !spec.pick_color
        && owner.is_none()
        && selected.is_none()
        && cut.is_none()
        && !matches!(&source, Source::Ready(doc) if !doc.marks.is_empty())
        && area.w == w
        && area.h == h
        && w.max(h) <= 8192
        && std::env::var_os("NEKOPIX_NO_PREVIEW").is_none()
    {
        // Never pay for two whole-desktop readbacks on large windows.
        if matches!(source, Source::Snapshot(_))
            && candidate.valid()
            && i64::from(candidate.w) * i64::from(candidate.h) * 3
                <= i64::from(area.w) * i64::from(area.h)
        {
            read_area = candidate;
        }
        opts.app_id = Some(crate::xdesktop::first_frame::ID.into());
        Some(crate::xdesktop::first_frame::prepare(
            preview.clone(),
            candidate,
            prefs.accent,
            prefs.dim,
            read_area,
            cx.background_executor().clone(),
        ))
    } else {
        None
    };
    let ticket = initial.clone();
    let win = cx.open_window(opts, move |win, cx| {
        let mut partial = None;
        let (doc, texture) = match (source, preview) {
            (Source::Ready(doc), Preview::Texture(tex)) => (*doc, tex.into()),
            (Source::Snapshot(mut frame), _) => {
                // Read only the original pixmap, even if the desktop changed
                // during window creation. Never sample our own window.
                let image = match frame.pixels(read_area) {
                    Ok(img) => {
                        if read_area != area {
                            partial = Some((frame, read_area));
                        }
                        img
                    }
                    Err(err) => {
                        win.remove_window();
                        cx.defer(move |cx| crate::report(format!("读取桌面失败  {err}"), cx));
                        RgbaImage::new(1, 1)
                    }
                };
                (Document::new(image), Default::default())
            }
            _ => unreachable!("preview belongs to its source"),
        };
        win.set_window_title("截图 · NekoPix");
        let id = native_id(win);
        let d = &cx.global::<Core>().desktop;
        d.position(id, 0, 0, w as u32, h as u32);
        win.on_next_frame(move |_, cx| {
            let d = &cx.global::<Core>().desktop;
            d.position(id, 0, 0, w as u32, h as u32);
            d.focus(id);
        });
        cx.new(|cx: &mut Context<Editor>| {
            let focus = cx.focus_handle();
            focus.focus(win, cx);
            cx.on_release(|this, cx| {
                if this.spec.joining {
                    cx.defer(crate::collage::resume)
                }
                this.release_cut(cx);
                if let Some(mut studio) = this.beauty.take() {
                    studio.release(cx)
                }
                #[cfg(target_env = "gnu")]
                if this.base.len() >= 2 * 1024 * 1024 {
                    crate::reclaim_after_idle(cx);
                }
                if let Some(texture) = this.texture.take() {
                    cx.drop_image(texture, None);
                }
                if let Some((_, img)) = this.patch.take() {
                    cx.drop_image(img, None)
                }
                if let Some(tex) = this.marked.take() {
                    cx.drop_image(tex, None)
                }
            })
            .detach();
            // Keep the native preview while dispatching any queued hotkeys.
            // A click or movement promotes it to a complete interactive scene
            // immediately, even if the timer has not fired.
            let preview = ticket.filter(|frame| frame.visible());
            // Motion between the initial pointer query and mapping the editor
            // need not generate an event for this window. Reconcile it before
            // processing queued copy or pin keys, using the same frozen scene.
            let current = if preview.is_some() || spec.pick_color {
                cx.global::<Core>().desktop.pointer()
            } else {
                pointer
            };
            let auto_lens = prefs.auto_lens && owner.is_none() && recording.is_none();
            let interactive = preview.is_some() && current != pointer;
            if preview.is_some() && !interactive {
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        // Allow queued C / Ctrl+C to use the native preview.
                        // With a stationary cursor show the lens without the
                        // longer idle delay used for a plain window outline.
                        .timer(std::time::Duration::from_millis(if auto_lens {
                            24
                        } else {
                            110
                        }))
                        .await;
                    let _ = this.update(cx, |s, cx| {
                        if s.preview.is_some() {
                            s.interactive = true;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            Editor {
                preview,
                partial,
                interactive,
                returning: false,
                focus,
                recording,
                texture,
                base: doc.base,
                meta: doc.meta,
                marks: doc.marks,
                targets,
                spec,
                picked: None,
                crop: owner.is_some() && selected != Some(area),
                panel: None,
                stamp: Default::default(),
                saving: None,
                cut,
                cutting: None,
                beauty: None,
                last_look: None,
                audit: None,
                quick_read: None,
                probe: Default::default(),
                codes: None,
                fields: Fields::default(),
                ratio: None,
                draft_ratio: None,
                hover: HoverHint::default(),
                hover_tool: None,
                picker: spec.pick_color.then_some(Picker::Clipboard),
                nudge_origin: None,
                scale: 1.,
                format: prefs.color_pair()[0],
                template: prefs.color_template,
                owner,
                selected,
                edge_candidate: None,
                handle_size: prefs.handles,
                marked: None,
                patch: None,
                drag: None,
                pan: None,
                before_drag: None,
                before_candidate: None,
                on_release: None,
                pointer: current,
                tool: Tool::Move,
                style: Style::default(),
                styles: cx
                    .try_global::<LastStyles>()
                    .map(|s| s.0.clone())
                    .unwrap_or_default(),
                entry: None,
                hidden: false,
                notice: String::new(),
                dirty: true,
                magnify: spec.pick_color,
                auto_lens,
                format_shift: false,
                shift_down: false,
            }
        })
    });
    cx.spawn(async move |cx| {
        let result = win.await;
        drop(initial);
        cx.update(|cx| {
            cx.global_mut::<Core>().screenshot_pending = false;
            if let Err(e) = result {
                if spec.joining {
                    crate::collage::resume(cx)
                }
                crate::report(format!("截图窗口无法打开  {e}"), cx)
            }
        })
    })
    .detach()
}
impl Editor {
    fn load_desktop(&mut self, win: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some((mut frame, _)) = self.partial.take() {
            match frame.pixels(frame.area()) {
                Ok(img) => self.base = Arc::new(img),
                Err(err) => {
                    win.remove_window();
                    cx.defer(move |cx| crate::report(format!("读取桌面失败  {err}"), cx));
                    return false;
                }
            }
        }
        true
    }
    fn base_texture(&self) -> Arc<RenderImage> {
        self.texture.get_or_init(|| texture_ref(&self.base)).clone()
    }
    fn view(&self, win: &Window) -> View {
        let sz = win.viewport_size();
        let (w, h) = (f32::from(sz.width), f32::from(sz.height));
        let (iw, ih) = (self.area().w as f32, self.area().h as f32);
        let scale = if self.owner.is_some() {
            ((w - 70.) / iw).min((h - 210.) / ih).clamp(0.01, 1.)
        } else {
            1. / win.scale_factor()
        };
        let (dx, dy) = if self.owner.is_some() {
            ((w - iw * scale) * 0.5, (h - ih * scale) * 0.5 - 20.)
        } else {
            (0., 0.)
        };
        View {
            dx,
            dy,
            scale,
            w,
            h,
        }
    }
    fn area(&self) -> Rect {
        self.partial
            .as_ref()
            .map_or_else(|| Rect::of(&self.base), |(frame, _)| frame.area())
    }
    fn candidate(&self) -> Rect {
        self.edge_candidate
            .unwrap_or_else(|| self.targets.current(self.pointer, self.area()))
    }
    fn resizable(&self) -> bool {
        self.cut.is_none() && (self.owner.is_none() || self.crop)
    }
    fn local_area(&self) -> Rect {
        let r = self.selected.unwrap_or_else(|| self.candidate());
        Rect::new(0, 0, r.w, r.h)
    }
    fn active_tool(&self) -> Tool {
        self.picked
            .and_then(|i| self.marks.get(i))
            .map_or(self.tool, |m| m.tool)
    }
    fn region_image(&self) -> RgbaImage {
        let r = self.selected.unwrap_or_else(|| self.candidate());
        let mut frame = r.crop(&self.base);
        if let Some(mask) = &self.cut {
            mask.matte.clip(&mut frame, false);
        }
        self.marks.paint(&mut frame);
        if let Some(mask) = &self.cut {
            mask.matte.clip(&mut frame, true);
        }
        frame
    }
    fn document(&self) -> Document {
        self.document_with_pixels(None)
    }
    // The pin and history can share the same crop. Keep a separate clean
    // background only when the annotation layers still need to be editable.
    fn document_with_pixels(&self, pixels: Option<&Arc<RgbaImage>>) -> Document {
        let sel = self.selected.unwrap_or_else(|| self.candidate());
        let framed = self.beauty.as_ref().and_then(|s| s.current());
        if self.cut.is_some() || framed.is_some() {
            let image = framed
                .or_else(|| pixels.cloned())
                .unwrap_or_else(|| Arc::new(self.region_image()));
            return Document {
                meta: Meta {
                    family: self.meta.family,
                    private: self.spec.private,
                    original: None,
                    animation: None,
                },
                base: image,
                marks: Annotations::default(),
            };
        }
        let base = if sel == self.area() {
            self.base.clone()
        } else if let Some(flat) = pixels.filter(|_| self.marks.is_empty()) {
            flat.clone()
        } else {
            Arc::new(sel.crop(&self.base))
        };
        let mut meta = self.meta.clone();
        meta.private = self.spec.private;
        if !self.marks.is_empty() || sel != self.area() {
            meta.original = None
        }
        Document {
            meta,
            base,
            marks: self.marks.clone(),
        }
    }
    // Passive preview never changes the meaning of a click, Tab or wheel.
    fn preview_lens(&self) -> bool {
        self.auto_lens
            && self.selected.is_none()
            && self.drag.is_none()
            && self.picker.is_none()
            && self.entry.is_none()
            && self.panel.is_none()
            && self.quick_read.is_none()
    }
    fn sample(&self, p: Pos) -> [u8; 3] {
        let x = p.0.clamp(0, self.area().w - 1);
        let y = p.1.clamp(0, self.area().h - 1);
        if let Some(r) = self.selected
            && r.contains((x, y))
            && let Some(preview) = &self.marked
        {
            let size = preview.size(0);
            let width = size.width.0 as usize;
            let height = size.height.0 as usize;
            let dx = ((x - r.x) as usize * width) / (r.w as usize);
            let dy = ((y - r.y) as usize * height) / (r.h as usize);
            let i = 4 * (dy * width + dx);
            if let Some(bytes) = preview.as_bytes(0).and_then(|s| s.get(i..i + 4)) {
                return [bytes[2], bytes[1], bytes[0]];
            }
        }
        let [r, g, b, _] = self.base[(x as u32, y as u32)].0;
        [r, g, b]
    }
    fn value(&self) -> String {
        self.format
            .value(self.sample(self.pointer), self.pointer, &self.template)
    }
    fn relative(&self, (x, y): Pos) -> Pos {
        let r = self.selected.unwrap();
        ((x - r.x).clamp(0, r.w - 1), (y - r.y).clamp(0, r.h - 1))
    }
    fn change_rect(&mut self, new: Rect) {
        if self.cut.is_some() {
            return;
        }
        if let Some(r) = new.intersect(self.area())
            && Some(r) != self.selected
        {
            // Keep redactions anchored to their original screen pixels, including
            // keyboard moves, select-all and restoration of the previous area.
            if let Some(old) = self.selected {
                self.marks.translate((old.x - r.x, old.y - r.y));
            }
            self.edge_candidate = None;
            self.selected = Some(r);
            self.dirty = true;
        }
    }
}
