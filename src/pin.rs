mod effects;
mod inline;
mod live;
pub(crate) mod menu;
mod motion;
mod outline;
mod reduction;
pub mod session;
mod shadow;
mod stream;
mod viewport;
use crate::{
    Core, copy_image_ref,
    document::{Document, Pos, Rect},
    editor,
    history::History,
    ocr_view,
    prefs::Prefs,
    ui::*,
};
use gpui::{prelude::*, *};
use std::sync::Arc;
use viewport::{View, dimensions};

#[derive(Clone, Copy)]
enum Drag {
    Window {
        offset: Pos,
        screen: Pos,
        previous: Option<Pos>,
    },
    Pan(Pos, View),
}

// A tall, unmarked capture already owns the original pixels. Build the
// overview directly from them, keeping the full-resolution outline.
fn preview_for(doc: &Document, outline: &mut outline::Outline) -> Arc<RenderImage> {
    let pixels = doc.flat();
    outline.update(&pixels, doc.marks.is_empty());
    match Arc::try_unwrap(pixels) {
        Ok(rendered) => texture(rendered),
        Err(original) => texture_ref(&original),
    }
}

// All dimensions below are in logical pixels. Keep the badge clear of
// the right-aligned scan button and the bottom movie controls.
fn badge_width(width: f32, height: f32, movie: bool, scan: bool) -> Option<f32> {
    let space = width - 10. - if scan { 40. } else { 0. };
    (height >= if movie { 116. } else { 72. } && space >= 50.).then_some(space)
}

fn badge(text: String, width: f32) -> Div {
    div()
        .absolute()
        .bg(rgba(0x14212dea))
        .rounded(px(6.))
        .text_color(rgb(WHITE))
        .text_size(px(12.))
        .line_height(px(16.))
        .px(px(6.))
        .py(px(3.))
        .max_w(px(width))
        .truncate()
        .child(text)
}

// Redraw only pins with visible controls. Plain Ctrl+1 on a clean
// desktop should never have to wait for an unrelated pin to repaint.
pub fn prepare_capture(cx: &mut App) -> bool {
    let mut changed = menu::close(cx);
    for pin in session::all(cx) {
        if pin.read(cx).is_ok_and(|p| {
            !p.hidden
                && (p.margin != 0
                    || p.probe.found
                    || p.reading.active()
                    || (p.hovered
                        && (!p.status.is_empty() || p.live.is_some() || p.movie.is_some())))
        }) {
            let _ = pin.update(cx, |_, _, cx| cx.notify());
            changed = true;
        }
    }
    changed
}

pub struct Pin {
    live: Option<live::View>,
    movie: Option<motion::Movie>,
    reading: inline::Reading,
    probe: crate::codes_view::Probe,
    outline: outline::Outline,
    composited: bool,
    margin: i32,
    pub doc: Document,
    pub preview: Arc<RenderImage>,
    focus: FocusHandle,
    pub id: u32,
    pub group: String,
    pub above: bool,
    pub locked: bool,
    pub pass: bool,
    pub hidden: bool,
    pub persist: bool,
    pub opacity: i32,
    pub zoom: f32,
    discard: bool,
    printing: bool,
    drag: Option<Drag>,
    last_tap: Option<std::time::Instant>,
    center: viewport::Center,
    tile: Option<viewport::Tile>,
    reduction: Option<reduction::Reduction>,
    ui_scale: f32,
    placed: bool,
    last_position: Pos,
    hovered: bool,
    zoom_timer: Option<Task<()>>,
    pub status: String,
    tip: HoverHint,
    baseline: Option<Document>,
    effects: effects::Effects,
    thumbnail: Option<f32>,
}
pub fn from_image(path: &std::path::Path, image: image::RgbaImage) -> Document {
    let mut doc = Document::new(image);
    doc.meta.original = Some(path.display().to_string().into());
    doc.meta.animation = stream::candidate(path);
    doc
}
pub fn open(doc: Document, position: Option<Pos>, cx: &mut App) {
    open_in(doc, position, None, cx)
}
fn open_in(doc: Document, position: Option<Pos>, saved: Option<session::Saved>, cx: &mut App) {
    launch(doc, position, saved, None, None, cx)
}
pub fn tracked(
    doc: Document,
    position: Option<Pos>,
    cx: &mut App,
) -> async_channel::Receiver<anyhow::Result<()>> {
    let (tx, rx) = async_channel::bounded(1);
    launch(doc, position, None, Some(tx), None, cx);
    rx
}
pub use live::window_pin;
fn launch(
    mut doc: Document,
    position: Option<Pos>,
    saved: Option<session::Saved>,
    result: Option<async_channel::Sender<anyhow::Result<()>>>,
    feed: Option<crate::xdesktop::live::Feed>,
    cx: &mut App,
) {
    let d = &cx.global::<Core>().desktop;
    let (sw, sh) = d.size();
    let (iw, ih) = doc.base.dimensions();
    let screens = d.monitors();
    let placement = if screens.len() > 1 && position.is_none() {
        d.work_area()
    } else {
        Rect::new(0, 0, sw, sh)
    };
    let initial = (placement.w as f32 * 0.85 / iw as f32)
        .min(placement.h as f32 * 0.85 / ih as f32)
        .min(1.);
    let zoom = saved.as_ref().map_or(initial, |s| s.zoom);
    let center = saved
        .as_ref()
        .and_then(|s| s.center)
        .unwrap_or(viewport::MIDDLE);
    let restored = saved.is_some();
    let initial_bounds = move |scale| {
        let (zoom, w, h) = dimensions((iw, ih), zoom, (sw, sh), scale);
        let (w, h) = (w as i32, h as i32);
        let (x, y) = match position {
            Some((x, y)) if !restored => {
                // Anchor a new capture to its original pixels, excluding the
                // space needed for tools around a small image.
                let v = View::new((iw, ih), zoom, (w, h), center).visible();
                (x - v.x, y - v.y)
            }
            Some(pos) => pos,
            None => (
                placement.x + (placement.w - w) / 2,
                placement.y + (placement.h - h) / 2,
            ),
        };
        (
            zoom,
            session::fit(Rect::new(x, y, w, h), &screens, (sw, sh)),
        )
    };
    // X11 exposes the full root in logical pixels. Creating a physical-sized
    // window as logical pixels briefly installs the wrong shape on HiDPI.
    let scale = cx.primary_display().map_or(1., |screen| {
        sw as f32 / f32::from(screen.bounds().size.width).max(1.)
    });
    let (_, r) = initial_bounds(scale);
    let composited = d.composited();
    let r = shadow::expand(r, shadow::margin(cx.global::<Prefs>(), composited, scale));
    let mut opts = options(
        at(
            r.x as f32 / scale,
            r.y as f32 / scale,
            r.w as f32 / scale,
            r.h as f32 / scale,
        ),
        false,
    );
    if composited {
        opts.window_background = WindowBackgroundAppearance::Transparent
    }
    opts.window_min_size = Some(size(px(90.), px(48.)));
    let group = saved.as_ref().map_or_else(
        || cx.global::<session::Groups>().current.clone(),
        |s| s.group.clone(),
    );
    let above = saved.as_ref().is_none_or(|s| s.above);
    let locked = saved.as_ref().is_some_and(|s| s.locked);
    let hidden = saved.as_ref().is_some_and(|s| s.hidden);
    let opacity = saved.as_ref().map_or(100, |s| s.opacity.clamp(15, 100));
    let movie = doc.meta.animation.take();
    let fallback = feed.is_none().then(|| doc.clone());
    let opened = cx.open_window(opts, move |win, cx| {
        let ui_scale = win.scale_factor();
        let (zoom, bounds) = initial_bounds(ui_scale);
        win.set_window_title(if feed.is_some() {
            "窗口贴图 · NekoPix"
        } else {
            "贴图 · NekoPix"
        });
        let id = native_id(win);
        let d = &cx.global::<Core>().desktop;
        d.undecorate(id);
        cx.new(|cx: &mut Context<Pin>| {
            let focus = cx.focus_handle();
            focus.focus(win, cx);
            // Loading a long strip can take longer than the first key press.
            // Never restore stale fit-to-screen bounds over that first zoom.
            let weak = cx.weak_entity();
            win.on_next_frame(move |_, cx| {
                let Some(entity) = weak.upgrade() else { return };
                entity.update(cx, |pin, cx| {
                    pin.place(cx);
                    let desk = &cx.global::<Core>().desktop;
                    if pin.opacity != 100 {
                        desk.opacity(id, pin.opacity as u32);
                    }
                    if pin.hidden {
                        let _ = desk.visible(id, false);
                    }
                });
            });
            cx.on_release(|p, cx| {
                p.reading = Default::default();
                if let Some(tile) = p.tile.take() {
                    cx.drop_image(tile.texture, None);
                }
                if let Some(image) = p.reduction.take().and_then(|cache| cache.texture) {
                    cx.drop_image(image, None);
                }
                cx.drop_image(p.preview.clone(), None);
                if !p.discard && p.live.is_none() && !cx.global::<session::Groups>().quitting {
                    cx.global_mut::<History>().closed(&p.doc);
                    cx.refresh_windows()
                }
            })
            .detach();
            let mut outline = outline::Outline::default();
            let preview = preview_for(&doc, &mut outline);
            let movie = Pin::init_movie(movie, doc.base.dimensions(), win, cx);
            let live = feed.map(|feed| Pin::init_live(feed, win, cx));
            Pin {
                persist: live.is_none(),
                live,
                printing: false,
                movie,
                outline,
                composited,
                margin: shadow::margin(cx.global::<Prefs>(), composited, ui_scale),
                probe: Default::default(),
                reading: Default::default(),
                preview,
                doc,
                focus,
                id,
                above,
                locked,
                pass: false,
                hidden,
                group,
                opacity,
                zoom,
                center,
                tile: None,
                reduction: None,
                placed: false,
                discard: false,
                drag: None,
                last_tap: None,
                ui_scale,
                last_position: (bounds.x, bounds.y),
                hovered: false,
                zoom_timer: None,
                status: String::new(),
                tip: Default::default(),
                baseline: None,
                effects: Default::default(),
                thumbnail: None,
            }
        })
    });
    cx.spawn(async move |cx| {
        if let Err(e) = opened.await {
            if let Some(done) = result {
                let _ = done.try_send(Err(anyhow::anyhow!("贴图打开失败  {e}")));
            } else {
                cx.update(|cx| {
                    if let Some(doc) = fallback {
                        cx.global_mut::<History>().closed(&doc);
                    }
                    crate::report(format!("贴图打开失败  {e}"), cx);
                })
            }
        } else {
            if let Some(done) = result {
                let _ = done.try_send(Ok(()));
            }
            cx.update(|cx| cx.refresh_windows())
        }
    })
    .detach()
}
impl Pin {
    fn size_for(&self, zoom: f32, screen: Pos) -> (f32, u32, u32) {
        dimensions(self.doc.base.dimensions(), zoom, screen, self.ui_scale)
    }
    fn place(&mut self, cx: &App) {
        let d = &cx.global::<Core>().desktop;
        let (x, y) = self.last_position;
        let (_, w, h) = self.size_for(self.zoom, d.size());
        self.place_content(d, Rect::new(x, y, w as i32, h as i32));
        d.above(self.id, self.above && !self.printing);
        self.placed = true;
    }
    fn hint_for(
        key: &'static str,
        cx: &Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        cx.listener(move |s, over: &bool, _, cx| {
            HoverHint::set(s, |p| &mut p.tip, key, String::new(), *over, cx)
        })
    }
    fn tip(&self) -> &'static str {
        self.tip.state.as_ref().map_or("", |s| s.0)
    }
    pub fn visible(&mut self, show: bool, win: &mut Window, cx: &mut Context<Self>) {
        if self.hidden != show {
            return;
        }
        let d = &cx.global::<Core>().desktop;
        if !show
            && self.placed
            && let Some(r) = self.content_bounds(d)
        {
            self.last_position = (r.x, r.y);
        }
        if let Err(e) = d.visible(self.id, show) {
            self.status = format!("切换可见性失败  {e}");
            cx.notify();
            return;
        }
        self.hidden = !show;
        if !show {
            self.placed = false;
            self.reading = Default::default();
            self.clear_tile(win);
            self.clear_reduction(win);
            self.drag = None;
            self.last_tap = None;
        }
        self.visibility_movie(show);
        self.hovered = false;
        self.tip.clear();
        if show {
            let (x, y) = self.last_position;
            let (_, w, h) = self.size_for(self.zoom, d.size());
            let rect = session::fit(Rect::new(x, y, w as i32, h as i32), &d.monitors(), d.size());
            self.last_position = (rect.x, rect.y);
            let weak = cx.weak_entity();
            win.on_next_frame(move |_, cx| {
                if let Some(pin) = weak.upgrade() {
                    pin.update(cx, |p, cx| p.place(cx));
                }
            })
        }
        cx.notify()
    }
    pub fn move_to(&mut self, position: Pos, factor: f32, cx: &mut Context<Self>) {
        let desk = &cx.global::<Core>().desktop;
        let (sw, sh) = desk.size();
        let (zoom, w, h) = self.size_for(factor, (sw, sh));
        self.zoom = zoom;
        let (x, y) = (
            position.0.clamp(0, (sw - w as i32).max(0)),
            position.1.clamp(0, (sh - h as i32).max(0)),
        );
        self.last_position = (x, y);
        if !self.hidden {
            self.place_content(desk, Rect::new(x, y, w as i32, h as i32))
        }
        cx.notify()
    }
    fn reframe(&mut self, factor: f32, cx: &mut Context<Self>) {
        let desk = &cx.global::<Core>().desktop;
        let (_, w, h) = self.size_for(factor, desk.size());
        let r = self
            .placed
            .then(|| self.content_bounds(desk))
            .flatten()
            .unwrap_or_else(|| {
                let (_, old_w, old_h) = self.size_for(self.zoom, desk.size());
                let (x, y) = self.last_position;
                Rect::new(x, y, old_w as i32, old_h as i32)
            });
        let center = (r.x + (r.w - w as i32) / 2, r.y + (r.h - h as i32) / 2);
        self.move_to(center, factor, cx)
    }
    fn display(&mut self, doc: Document, win: &mut Window, cx: &mut Context<Self>) {
        let resize = doc.base.dimensions() != self.doc.base.dimensions();
        self.clear_tile(win);
        self.clear_reduction(win);
        let preview = preview_for(&doc, &mut self.outline);
        let previous = std::mem::replace(&mut self.preview, preview);
        let _ = win.drop_image(previous);
        self.probe = Default::default();
        self.doc = doc;
        if resize {
            self.reframe(self.zoom, cx)
        }
        cx.notify()
    }
    pub fn replace(&mut self, doc: Document, win: &mut Window, cx: &mut Context<Self>) {
        self.fix_live(win);
        self.movie = None;
        self.baseline = None;
        self.reading = Default::default();
        self.effects = Default::default();
        if self.doc.base.dimensions() != doc.base.dimensions() {
            self.center = viewport::MIDDLE;
        }
        self.display(doc, win, cx)
    }
    pub fn destroy(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.discard = true;
        cx.global_mut::<History>().destroy(self.doc.meta.family);
        win.remove_window()
    }

    pub fn release(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        if !self.pass {
            return;
        }
        let d = &cx.global::<Core>().desktop;
        match d.passthrough(native_id(win), false) {
            Ok(()) => {
                self.pass = false;
                d.opacity(native_id(win), self.opacity as u32);
                self.status.clear();
            }
            Err(e) => self.status = e.to_string(),
        }
        cx.notify();
    }
    fn zoom_to(
        &mut self,
        factor: f32,
        at: Point<Pixels>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.locked || self.pass {
            return;
        }
        let desk = &cx.global::<Core>().desktop;
        let screen = desk.size();
        let src = self.doc.base.dimensions();
        let (zoom, width, height) = self.size_for(factor, screen);
        let next = View::new(src, zoom, (width as i32, height as i32), self.center);
        let (position, center) =
            self.viewport(win)
                .anchor(next, self.local_pixel(at, win), desk.pointer(), screen);
        self.center = center;
        self.thumbnail = None;
        self.move_to(position, zoom, cx);
        self.status = format!("{}%", (self.zoom * 100.).round() as i32);
        let label = self.status.clone();
        self.zoom_timer = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1000))
                .await;
            let _ = weak.update(cx, |pin, cx| {
                if pin.status == label {
                    pin.status.clear();
                    cx.notify();
                }
            });
        }));
        cx.notify()
    }
    pub fn run(&mut self, key: &str, win: &mut Window, cx: &mut Context<Self>) {
        let id = native_id(win);
        self.status.clear();
        self.tip.clear();
        if self.live.is_some() {
            match key {
                "still" | "pen" | "select-text" | "quick-text" => self.fix_live(win),
                "private" | "persist" => {
                    self.status = "实时画面不写入历史".into();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        if matches!(
            key,
            "pen"
                | "ocr"
                | "select-text"
                | "quick-text"
                | "scan"
                | "print"
                | "save-as"
                | "save"
                | "more"
        ) {
            self.freeze();
        }
        let previous = self.effects;
        if self.effects.adjust(key) {
            self.freeze();
            self.center = previous.transfer(self.center, self.effects);
            let src = self.baseline.get_or_insert_with(|| self.doc.clone());
            let doc = self.effects.apply(src);
            if self.effects == Default::default() {
                self.baseline = None
            }
            self.display(doc, win, cx);
            return;
        }
        match key {
            "select-text" | "quick-text" => self.read_text(key == "quick-text", cx),
            "more" => menu::open(self, win, cx),
            "print" => {
                if self.printing {
                    return;
                }
                self.printing = true;
                // A centered preview would otherwise be hidden under a
                // large floating pin. Only suspend this pin's topmost hint.
                if self.above {
                    cx.global::<Core>().desktop.above(self.id, false);
                }
                let task = crate::paper::preview(self.doc.flat(), cx);
                cx.spawn(async move |weak, cx| {
                    task.await;
                    let _ = weak.update(cx, |p, cx| {
                        p.printing = false;
                        if p.above && !p.hidden {
                            cx.global::<Core>().desktop.above(p.id, true)
                        }
                        cx.notify()
                    });
                })
                .detach();
            }
            "scan" => crate::codes_view::open(self.doc.flat(), cx),
            "original" => {
                if let Some(value) = self.doc.meta.original.as_ref() {
                    self.status = match crate::copy_text(value.to_string(), cx) {
                        Ok(()) => "已复制原文".to_owned(),
                        Err(e) => e.to_string(),
                    };
                } else {
                    self.status = "此贴图没有可复制的原文".into()
                }
            }
            "minimize" if !self.locked => {
                let zoom = self.thumbnail.take().unwrap_or_else(|| {
                    self.thumbnail = Some(self.zoom);
                    (160. / self.doc.base.width().max(self.doc.base.height()) as f32).min(self.zoom)
                });
                self.reframe(zoom, cx);
            }
            "normal" if !self.locked => {
                self.thumbnail = None;
                self.reframe(1., cx)
            }
            "duplicate" => {
                let pos = self
                    .content_bounds(&cx.global::<Core>().desktop)
                    .map(|r| (r.x + 26, r.y + 26));
                let mut instance = self.doc.clone();
                instance.meta.family = crate::document::unique_id();
                open(instance, pos, cx);
            }
            "hide" => self.visible(false, win, cx),
            "private" => {
                self.reading = Default::default();
                self.doc.meta.private = !self.doc.meta.private;
                if self.doc.meta.private {
                    cx.global_mut::<History>().destroy(self.doc.meta.family);
                }
                if let Some(doc) = self.baseline.as_mut() {
                    doc.meta.private = self.doc.meta.private
                }
                self.status = if self.doc.meta.private {
                    "私密贴图 · 不保留历史"
                } else {
                    "已退出私密模式"
                }
                .into()
            }
            "persist" => self.persist = !self.persist,
            "destroy" => self.destroy(win, cx),
            "close" => win.remove_window(),
            "pin" => {
                self.above = !self.above;
                cx.global::<Core>()
                    .desktop
                    .above(id, self.above && !self.printing)
            }
            "lock" => {
                self.locked = !self.locked;
                self.drag = None;
                self.last_tap = None;
            }
            "through" if self.pass => self.release(win, cx),
            "through" => {
                let d = &cx.global::<Core>().desktop;
                let sf = win.scale_factor();
                match self.pass_input(d, sf) {
                    Ok(()) => {
                        self.pass = true;
                        self.drag = None;
                        self.last_tap = None;
                        self.hovered = false;
                        d.opacity(id, 55);
                    }
                    Err(e) => self.status = format!("穿透失败 {e}"),
                }
            }
            "collage" => {
                self.status =
                    match crate::collage::push("贴图", self.doc.flat(), self.doc.meta.private, cx)
                    {
                        Ok(()) => "已加入拼图".into(),
                        Err(e) => e.to_string(),
                    }
            }
            "copy" => {
                self.status = match copy_image_ref(&self.doc.flat(), cx) {
                    Ok(()) => String::new(),
                    Err(e) => e.to_string(),
                }
            }
            "save-as" => crate::save_as::open(self.doc.render(), cx),
            "save" => {
                let source = self.doc.flat();
                let output = cx.global::<Prefs>().for_action(crate::routes::Route::Pin);
                self.status = "正在保存…".into();
                cx.spawn(async move |this, cx| {
                    let saved = cx
                        .background_executor()
                        .spawn(async move { output.save(&source, source.dimensions()) })
                        .await;
                    let _ = this.update(cx, |s, cx| {
                        s.status = match saved {
                            Ok(path) => format!(
                                "已保存  {}",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            ),
                            Err(e) => format!("保存失败  {e}"),
                        };
                        cx.notify()
                    });
                })
                .detach()
            }
            "ocr" => ocr_view::open(self.doc.render(), cx),
            "pen" => {
                if let Some(handle) = win.window_handle().downcast::<Self>() {
                    editor::edit(self.doc.clone(), handle, cx)
                }
            }
            _ => {}
        }
        cx.notify()
    }
    fn drag_to(&mut self, at: Point<Pixels>, win: &Window, cx: &mut Context<Self>) {
        let now = self.local_pixel(at, win);
        match self.drag {
            None => self.text_drag(at, win, cx),
            Some(Drag::Pan((x, y), view)) => {
                let center = view.shifted((now.0 - x, now.1 - y));
                if self.center != center {
                    self.center = center;
                    self.last_tap = None;
                    cx.notify()
                }
            }
            Some(Drag::Window {
                offset,
                screen: (sw, sh),
                ref mut previous,
            }) => {
                // A plain click must not follow any pointer motion that
                // already happened after its button release.
                if previous.is_none() && now == offset {
                    return;
                }
                let desk = &cx.global::<Core>().desktop;
                let (x, y) = desk.pointer();
                let position = (
                    (x - offset.0).clamp(0, (sw - 60).max(0)),
                    (y - offset.1).clamp(0, (sh - 45).max(0)),
                );
                if previous.replace(position) == Some(position) {
                    return;
                }
                self.last_tap = None;
                self.last_position = position;
                let size = win.viewport_size();
                let sf = win.scale_factor();
                desk.position(
                    self.id,
                    position.0 - self.margin,
                    position.1 - self.margin,
                    (f32::from(size.width) * sf).round() as u32,
                    (f32::from(size.height) * sf).round() as u32,
                );
            }
        }
    }
    fn finish_drag(&mut self, e: &MouseUpEvent, win: &mut Window, cx: &mut Context<Self>) {
        // Motion events can be coalesced before the final button release.
        self.drag_to(e.position, win, cx);
        let tap = match self.drag.take() {
            Some(Drag::Window { previous, .. }) => previous.is_none(),
            Some(Drag::Pan(start, _)) => self.local_pixel(e.position, win) == start,
            None => false,
        };
        self.end_text(cx);
        // GPUI counts presses in local coordinates across windows. Moving
        // a pin keeps the pointer at the same local position, so require two
        // completed, stationary clicks on this pin before closing it.
        let previous = self.last_tap.take();
        if tap && !e.modifiers.shift && !self.locked && !self.pass {
            if e.click_count >= 2
                && previous.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(500))
            {
                self.run("close", win, cx);
                return;
            }
            self.last_tap = Some(std::time::Instant::now());
        }
        cx.notify();
    }
    fn scroll(&mut self, e: &ScrollEvent, win: &mut Window, cx: &mut Context<Self>) {
        let amt = f32::from(e.delta.pixel_delta(px(18.)).y);
        if amt.abs() < 0.01 || self.pass {
            return;
        }
        if e.modifiers.control {
            self.opacity = (self.opacity + if amt > 0. { 5 } else { -5 }).clamp(15, 100);
            cx.global::<Core>()
                .desktop
                .opacity(native_id(win), self.opacity as u32);
            self.status = format!("不透明度 {}%", self.opacity);
            cx.notify()
        } else {
            let step = if e.modifiers.alt { 1.01 } else { 1.1 };
            self.zoom_to(
                if amt > 0. {
                    self.zoom * step
                } else {
                    self.zoom / step
                },
                e.position,
                win,
                cx,
            )
        }
    }
    fn key(&mut self, e: &KeyDownEvent, win: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if e.is_held && !matches!(k.key.as_str(), "[" | "]" | "left" | "right" | "up" | "down") {
            return;
        }
        if self.live_key(k, win, cx) || self.read_key(k, win, cx) || self.motion_key(k, cx) {
            return;
        }
        let op = match k.key.as_str() {
            "escape" if self.pass => "through",
            "escape" => "close",
            "[" => "minus",
            "]" => "plus",
            "menu" => "more",
            _ => match crate::shortcuts::Scope::Pin.dispatch(k, cx.global::<Prefs>()) {
                Some(op) => op,
                None => return,
            },
        };
        self.run(op, win, cx)
    }
}

impl Render for Pin {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_shadow(win, cx);
        self.schedule_text(cx);
        let text_cursor = self.text_hit(win.mouse_position(), win);
        if self.live.is_none()
            && !self.hidden
            && !self.movie.as_ref().is_some_and(motion::Movie::active)
        {
            self.probe.schedule(
                &self.doc.base,
                Rect::of(&self.doc.base),
                &self.doc.marks,
                None,
                |s| &mut s.probe,
                cx,
            );
        }
        let sz = self.content_size(win);
        let scale = win.scale_factor();
        let view = self.viewport(win);
        let reduced = if self.hidden {
            None
        } else {
            self.reduced((view.image.w as u32, view.image.h as u32), win, cx)
        };
        let (texture, frame) = if let Some(texture) = reduced {
            (texture, view.image)
        } else {
            self.pixels_for(view, win)
        };
        let logical = |n: i32| px(n as f32 / scale);
        let capturing = cx.global::<Core>().screenshot_pending;
        let inside = !capturing && win.is_window_hovered() && !self.hidden && !self.pass;
        if self.hovered && !inside {
            self.status.clear();
            self.tip.clear();
        }
        self.hovered = inside;
        let hover = inside && self.drag.is_none();
        let controls = self.live.is_some()
            || self.movie.is_some()
            || !self.status.is_empty()
            || self.probe.found;
        let full = !capturing && ((hover && controls) || self.drag.is_some());
        self.outline.apply(
            &cx.global::<Core>().desktop,
            self.id,
            view,
            full,
            if self.pass { (scale * 40.) as u16 } else { 0 },
            (self.composited, self.margin),
        );
        let transparent = self.outline.alpha() || view.visible() != view.window;
        let mut root = div()
            .relative()
            .size_full()
            .when(!transparent || !self.composited, |d| d.bg(rgb(0x27323a)))
            .font_family(crate::ui::font(cx))
            .overflow_hidden()
            .on_drop(crate::cards::files::dropped)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_modifiers_changed(cx.listener(|s, _, _, cx| {
                if s.reading.can_select() && s.drag.is_none() {
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(Self::scroll))
            .child(
                div()
                    .relative()
                    .size_full()
                    .child(
                        img(texture)
                            .absolute()
                            .left(logical(frame.x))
                            .top(logical(frame.y))
                            .w(logical(frame.w))
                            .h(logical(frame.h))
                            .object_fit(ObjectFit::Fill),
                    )
                    .when(
                        (view.pannable() || win.modifiers().shift) && !self.locked,
                        |d| d.cursor(CursorStyle::OpenHand),
                    )
                    .when(text_cursor, |d| d.cursor(CursorStyle::IBeam))
                    .when(self.drag.is_some(), |d| d.cursor(CursorStyle::ClosedHand))
                    .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, w, cx| {
                        if e.pressed_button.is_none() && s.text_hit(e.position, w) != text_cursor {
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, e: &MouseDownEvent, w, cx| {
                            let view = s.viewport(w);
                            let pan = view.pannable() && !s.on_edge(e.position, w);
                            s.status.clear();
                            if !s.pass && s.text_down(e, w, cx) {
                                s.last_tap = None;
                                return;
                            }
                            if e.modifiers.shift {
                                s.last_tap = None;
                            }
                            if !s.locked && !s.pass {
                                let start = s.local_pixel(e.position, w);
                                s.drag = Some(if pan {
                                    Drag::Pan(start, view)
                                } else {
                                    Drag::Window {
                                        offset: start,
                                        screen: cx.global::<Core>().desktop.size(),
                                        previous: None,
                                    }
                                });
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(|s, e: &MouseDownEvent, w, cx| {
                            s.zoom_to(1., e.position, w, cx)
                        }),
                    )
                    // Let the WM finish activating an unfocused pin before
                    // its popup takes focus. A press still owns an X11 grab.
                    .on_mouse_up(
                        MouseButton::Right,
                        cx.listener(|s, _, w, cx| s.run("more", w, cx)),
                    ),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(Self::finish_drag))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::finish_drag))
            .child(crate::ui::grabbed_motion(cx.listener(
                |s, e: &MouseMoveEvent, w, cx| s.drag_to(e.position, w, cx),
            )))
            .id("pin-body");
        // A static pin stays unobstructed, including when hovered or
        // waiting for OCR. Its commands live in the context menu.
        if capturing {
            return self.framed(root, view, scale, cx);
        }
        if self.pass {
            root = root.child(
                row()
                    .id("restore")
                    .occlude()
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(40.))
                    .h(px(32.))
                    .rounded_br_md()
                    .bg(rgb(TEAL))
                    .text_color(rgb(WHITE))
                    .text_size(px(13.))
                    .gap_1()
                    .justify_center()
                    .cursor_pointer()
                    .child(icon("through", WHITE, 16.))
                    .on_click(cx.listener(|s, _, w, cx| s.release(w, cx))),
            )
        } else if self.reading.active() {
            root = self.text_overlay(root, win)
        } else if hover {
            if self.movie.is_some() {
                root = root.child(self.player_bar(sz, cx));
            }
            if self.live.is_none()
                && (!self.tip().is_empty() || !self.status.is_empty())
                && let Some(width) = badge_width(
                    sz.width.into(),
                    sz.height.into(),
                    self.movie.is_some(),
                    self.probe.found && self.movie.is_none(),
                )
            {
                let tip = if !self.tip().is_empty() {
                    let hint = menu::hint(self.tip(), cx);
                    if width < 136. {
                        hint.split("  ").next().unwrap_or(&hint).to_owned()
                    } else {
                        hint
                    }
                } else {
                    self.status.clone()
                };
                root = root.child(
                    badge(tip, width)
                        .left(px(5.))
                        .bottom(px(if self.movie.is_some() { 48. } else { 5. })),
                );
            }
        }
        if let Some(live) = &self.live
            && !self.pass
            && !self.hidden
            && self.drag.is_none()
            && (live.state != crate::xdesktop::live::State::Playing || hover)
        {
            root = root.child(self.live_banner(live, sz, cx));
        }
        if !self.reading.active()
            && self.live.is_none()
            && self.movie.is_none()
            && self.probe.found
            && !self.pass
            && !self.hidden
            && self.drag.is_none()
        {
            root = root.child(
                action("scan", "scan", "", true)
                    .occlude()
                    .absolute()
                    .right(px(6.))
                    .bottom(px(6.))
                    .h(px(26.))
                    .on_hover(Self::hint_for("scan", cx))
                    .on_click(cx.listener(|s, _, w, cx| s.run("scan", w, cx))),
            )
        }
        self.framed(root, view, scale, cx)
    }
}

#[cfg(test)]
mod overlay_tests {
    use super::{badge_width, dimensions};

    #[test]
    fn compact_status_fits_at_each_scale() {
        for scale in [1., 1.5, 2.] {
            let (_, w, h) = dimensions((24, 24), 1., (1920, 1080), scale);
            let (width, height) = (w as f32 / scale, h as f32 / scale);
            assert_eq!((width, height), (144., 96.));
            assert_eq!(badge_width(width, height, false, false), Some(134.));
            assert_eq!(badge_width(width, height, false, true), Some(94.));
            assert!(badge_width(width, height, true, false).is_none());
        }
    }
}
