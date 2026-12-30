mod effects;
mod inline;
mod live;
mod menu;
mod motion;
mod outline;
pub mod session;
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

// Keep one row even at the boundary between full and compact toolbars.
// Each button uses 28 px plus a 2 px gap, with 4 px of padding per side.
fn tool_strip(width: f32) -> (usize, f32, f32) {
    for count in [10, 4, 3, 2] {
        let span = count as f32 * 30. + 6.;
        let inset = if width >= 316. { 5. } else { 0. };
        if span + inset * 2. <= width {
            return (count, inset, span + inset);
        }
    }
    (2, 0., 66.)
}

pub struct Pin {
    live: Option<live::View>,
    movie: Option<motion::Movie>,
    reading: inline::Reading,
    probe: crate::codes_view::Probe,
    outline: outline::Outline,
    composited: bool,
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
    center: viewport::Center,
    tile: Option<viewport::Tile>,
    ui_scale: f32,
    placed: bool,
    last_position: Pos,
    tools: bool,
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
    let (_, r) = initial_bounds(1.);
    let mut opts = options(at(r.x as f32, r.y as f32, r.w as f32, r.h as f32), false);
    let composited = d.composited();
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
                placed: false,
                discard: false,
                drag: None,
                ui_scale,
                last_position: (bounds.x, bounds.y),
                tools: false,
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
        d.position(self.id, x, y, w, h);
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
            && let Some(r) = d.bounds(self.id)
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
            self.drag = None;
        }
        self.visibility_movie(show);
        self.tools = false;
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
            desk.position(self.id, x, y, w, h)
        }
        cx.notify()
    }
    fn reframe(&mut self, factor: f32, cx: &mut Context<Self>) {
        let desk = &cx.global::<Core>().desktop;
        let (_, w, h) = self.size_for(factor, desk.size());
        let r = self
            .placed
            .then(|| desk.bounds(self.id))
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
                .anchor(next, viewport::native(at, win), desk.pointer(), screen);
        self.center = center;
        self.thumbnail = None;
        self.move_to(position, zoom, cx);
        self.status = format!("{}%", (self.zoom * 100.).round() as i32);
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
            "text-copy" | "underline" | "highlight" => self.text_action(key, win, cx),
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
                let pos = cx
                    .global::<Core>()
                    .desktop
                    .bounds(id)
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
            "lock" => self.locked = !self.locked,
            "through" if self.pass => self.release(win, cx),
            "through" => {
                let d = &cx.global::<Core>().desktop;
                let sf = win.scale_factor();
                match d.pass_except_handle(id, (40. * sf) as u16, (32. * sf) as u16) {
                    Ok(()) => {
                        self.pass = true;
                        self.tools = false;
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
                    Ok(()) => "已复制".into(),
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
        let sz = win.viewport_size();
        let scale = win.scale_factor();
        let view = self.viewport(win);
        let (texture, frame) = self.pixels_for(view, win);
        let logical = |n: i32| px(n as f32 / scale);
        // An occluding toolbar button consumes the image's hover hitbox.
        // Showing tools based on that hitbox would remove the button from
        // under the pointer and recreate it again on the following frame.
        let inside = win.is_window_hovered() && !self.hidden && !self.pass;
        if self.tools && !inside {
            self.status.clear();
            self.tip.clear();
        }
        self.tools = inside;
        let hover = inside && self.drag.is_none();
        let full = hover || self.reading.active() || self.drag.is_some();
        self.outline.apply(
            &cx.global::<Core>().desktop,
            self.id,
            view,
            full,
            if self.pass { (scale * 40.) as u16 } else { 0 },
            self.composited,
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
                            let pan = view.pannable() && !Self::edge(e.position, w.viewport_size());
                            if !s.pass && s.text_down(e, w, cx) {
                                return;
                            }
                            if e.click_count >= 2 && !e.modifiers.shift && !s.locked && !s.pass {
                                s.run("close", w, cx);
                                return;
                            }
                            if !s.locked && !s.pass {
                                let start = viewport::native(e.position, w);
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
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|s, _, w, cx| s.run("more", w, cx)),
                    ),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.drag = None;
                    s.end_text(cx);
                    cx.notify()
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.drag = None;
                    s.end_text(cx);
                    cx.notify()
                }),
            )
            .child(crate::ui::grabbed_motion(cx.listener(
                move |s, e: &MouseMoveEvent, w, cx| {
                    if s.text_drag(e, w, cx) {
                        return;
                    }
                    if let Some(Drag::Pan((x, y), view)) = s.drag {
                        let now = viewport::native(e.position, w);
                        let center = view.shifted((now.0 - x, now.1 - y));
                        if s.center != center {
                            s.center = center;
                            cx.notify()
                        }
                    } else if let Some(Drag::Window {
                        offset: (dx, dy),
                        screen: (sw, sh),
                        ref mut previous,
                    }) = s.drag
                    {
                        let desk = &cx.global::<Core>().desktop;
                        let (x, y) = desk.pointer();
                        let position = (
                            (x - dx).clamp(0, (sw - 60).max(0)),
                            (y - dy).clamp(0, (sh - 45).max(0)),
                        );
                        if previous.replace(position) == Some(position) {
                            return;
                        }
                        let sf = w.scale_factor();
                        desk.position(
                            s.id,
                            position.0,
                            position.1,
                            (f32::from(sz.width) * sf) as u32,
                            (f32::from(sz.height) * sf) as u32,
                        )
                    }
                },
            )))
            .id("pin-body");
        let edge = if self.locked {
            0xe18a41
        } else if self.pass {
            0x75ecbe
        } else if self.above {
            0x14bd9c
        } else {
            0x71838e
        };
        if !transparent || full {
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .border_1()
                    .border_color(rgb(edge)),
            );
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
            root = self.text_overlay(root, win, cx)
        } else if hover {
            let (count, shift, occupied) = tool_strip(f32::from(sz.width));
            let below = !self.probe.found && self.toolbar_below(view, scale, occupied);
            let mut bar = panel()
                .occlude()
                .absolute()
                .map(|d| {
                    if below {
                        d.bottom(px(shift))
                    } else {
                        d.top(px(shift))
                    }
                })
                .right(px(shift))
                .p(px(3.))
                .justify_end()
                .max_w(sz.width);
            for (key, selected) in [
                ("pen", false),
                ("ocr", false),
                ("select-text", self.reading.active()),
                ("pin", self.above),
                ("lock", self.locked),
                ("through", false),
                ("save-as", false),
                ("more", false),
                ("copy", false),
                ("close", false),
            ] {
                let key = if self.live.is_some() && key == "pen" {
                    "still"
                } else {
                    key
                };
                if count < 10 && !matches!(key, "more" | "copy" | "close" | "pen" | "still") {
                    continue;
                }
                if count < 4 && matches!(key, "pen" | "still") {
                    continue;
                }
                if count < 3 && key == "copy" {
                    continue;
                }
                bar = bar.child(
                    action(
                        key,
                        match key {
                            "select-text" => "text",
                            "still" => "image",
                            _ => key,
                        },
                        "",
                        selected,
                    )
                    .on_hover(Self::hint_for(key, cx))
                    .min_w(px(28.))
                    .h(px(28.))
                    .px(px(4.))
                    .on_click(cx.listener(move |s, _, w, cx| s.run(key, w, cx))),
                )
            }
            root = root.child(bar);
            if self.movie.is_some() {
                root = root.child(self.player_bar(sz, cx));
            }
            if self.live.is_none()
                && f32::from(sz.height) >= if self.movie.is_some() { 120. } else { 76. }
                && (!self.tip().is_empty()
                    || (!text_cursor
                        && f32::from(sz.height) > 100.
                        && (self.movie.is_none() || f32::from(sz.height) > 135.)))
            {
                let tip = if !self.tip().is_empty() {
                    menu::hint(self.tip(), cx)
                } else if self.status.is_empty() {
                    let state = if self.doc.meta.private {
                        "  ·  私密"
                    } else if self.locked {
                        "  ·  已锁定"
                    } else {
                        ""
                    };
                    format!("{}%{state}", (self.zoom * 100.).round() as i32)
                } else {
                    self.status.clone()
                };
                root = root.child(
                    div()
                        .absolute()
                        .left(px(6.))
                        .map(|d| {
                            if below {
                                d.top(px(6.))
                            } else {
                                d.bottom(px(if self.movie.is_some() { 48. } else { 6. }))
                            }
                        })
                        .bg(rgba(0x14212dea))
                        .rounded_md()
                        .text_color(rgb(WHITE))
                        .text_size(px(12.))
                        .px_2()
                        .py_1()
                        .max_w(px((f32::from(sz.width) - 12.).max(42.)))
                        .truncate()
                        .child(tip),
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
        root
    }
}
