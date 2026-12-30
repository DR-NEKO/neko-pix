//! Live pins and past output share one browser. The selected pin order is
//! significant: the first checked item is the reference for alignment.
mod view;
use crate::{
    Capture, Command, Core,
    document::{Pos, Rect},
    history::{History, Kind, Record},
    pin::{
        self, Pin,
        session::{self, Groups},
    },
    prefs::Prefs,
    ui::*,
};
use anyhow::{Context as _, Result, ensure};
use gpui::{prelude::*, *};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
const PER_PAGE: usize = 5;
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Pins,
    Images,
    Areas,
    Closed,
    Stars,
}
impl Page {
    fn includes(self, r: &Record) -> bool {
        match self {
            Self::Pins => false,
            Self::Images => r.kind == Kind::Image,
            Self::Areas => r.kind == Kind::Area,
            Self::Closed => r.kind == Kind::Closed,
            Self::Stars => r.favorite,
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Sheet {
    Clear,
    Delete(u32),
    Groups,
    Create,
    Align,
}
pub struct Library {
    focus: FocusHandle,
    page: Page,
    index: usize,
    checked: Vec<u32>,
    sheet: Option<Sheet>,
    fields: Fields,
    message: String,
    thumbs: HashMap<u64, Arc<RenderImage>>,
    waiting: HashSet<u64>,
}
pub fn open(pins: bool, cx: &mut App) {
    let page = if pins { Page::Pins } else { Page::Images };
    if let Some(existing) = crate::find_window::<Library>(cx) {
        let _ = existing.update(cx, |s, w, cx| {
            s.select(page, w, cx);
            w.activate_window();
            cx.global::<Core>().desktop.above(native_id(w), true)
        });
        return;
    }
    let display = cx.active_display().map(|d| d.id());
    let mut opts = options(
        Bounds::centered(display, size(px(754.), px(576.)), cx),
        false,
    );
    opts.window_min_size = Some(size(px(620.), px(394.)));
    opts.display_id = display;
    let win = cx.open_window(opts, move |w, cx| {
        w.set_window_title("贴图与历史 · NekoPix");
        place(w, cx, 754., 576.);
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        cx.new(|cx: &mut Context<Library>| {
            float_while_active(w, cx);
            cx.on_release(|s, cx| {
                for (_, img) in s.thumbs.drain() {
                    cx.drop_image(img, None)
                }
            })
            .detach();
            Library {
                focus,
                page,
                index: 0,
                checked: vec![],
                sheet: None,
                fields: Fields::default(),
                message: String::new(),
                thumbs: HashMap::new(),
                waiting: HashSet::new(),
            }
        })
    });
    cx.spawn(async move |cx| {
        if let Err(e) = win.await {
            cx.update(|cx| crate::report(format!("无法打开贴图与历史  {e}"), cx))
        }
    })
    .detach();
}
fn pin_by_id(id: u32, cx: &App) -> Option<WindowHandle<Pin>> {
    session::all(cx)
        .into_iter()
        .find(|w| w.read(cx).is_ok_and(|p| p.id == id))
}
fn positions(rects: &[Rect], mode: &str) -> Vec<Pos> {
    let mut out = Vec::new();
    let Some(&r) = rects.first() else { return out };
    let (mut x, mut y) = (r.x, r.y);
    for rect in rects {
        out.push(match mode {
            "left" => (r.x, rect.y),
            "top" => (rect.x, r.y),
            "right" => (r.x + r.w - rect.w, rect.y),
            "bottom" => (rect.x, r.y + r.h - rect.h),
            "row" => {
                let p = (x, r.y);
                x += rect.w + 10;
                p
            }
            "column" => {
                let p = (r.x, y);
                y += rect.h + 10;
                p
            }
            _ => (rect.x, rect.y),
        });
    }
    out
}
impl Library {
    fn reset(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.sheet = None;
        self.fields = Fields::default();
        self.message.clear();
        self.focus.focus(w, cx);
        cx.notify();
    }
    fn select(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        self.reset(w, cx);
        self.page = page;
        self.index = 0;
        self.checked.clear();
    }
    fn open_sheet(&mut self, sheet: Sheet, w: &mut Window, cx: &mut Context<Self>) {
        self.reset(w, cx);
        self.sheet = Some(sheet);
        if sheet == Sheet::Create {
            self.fields = Fields::new([String::new()], cx);
            self.fields.focus(0, w, cx);
        }
    }
    fn group(&mut self, name: String, w: &mut Window, cx: &mut Context<Self>) {
        if self.checked.is_empty() {
            session::switch(name.clone(), cx)
        } else {
            for id in &self.checked {
                if let Some(handle) = pin_by_id(*id, cx) {
                    let _ = handle.update(cx, |p, w, cx| {
                        p.group = name.clone();
                        p.visible(true, w, cx);
                        cx.notify();
                    });
                }
            }
            cx.global_mut::<Groups>().current = name.clone();
        }
        self.reset(w, cx);
        self.message = format!("当前分组  {name}");
    }
    fn confirm(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        match self.sheet {
            Some(Sheet::Create) => {
                let name = self.fields.text(0, cx);
                if let Err(e) = cx.global_mut::<Groups>().add(&name) {
                    self.message = e.to_string();
                    cx.notify();
                    return;
                }
                self.group(name, w, cx);
                return;
            }
            Some(Sheet::Delete(id)) => {
                if let Some(handle) = pin_by_id(id, cx) {
                    let _ = handle.update(cx, |p, w, cx| p.destroy(w, cx));
                }
            }
            Some(Sheet::Clear) => {
                cx.global_mut::<History>().clear();
            }
            _ => return,
        }
        self.reset(w, cx)
    }
    fn batch(&mut self, key: &str, cx: &mut Context<Self>) -> Result<()> {
        self.message.clear();
        let handles = self
            .checked
            .iter()
            .filter_map(|id| pin_by_id(*id, cx))
            .collect::<Vec<_>>();
        if key == "collage" {
            return crate::collage::pins(handles, cx);
        }
        let mut selected = vec![];
        let mut rects = vec![];
        for handle in handles {
            let p = handle.read(cx)?;
            if let Some(rect) = p.content_bounds(&cx.global::<Core>().desktop) {
                rects.push(rect);
                selected.push(handle);
            }
        }
        ensure!(!selected.is_empty(), "请先选择贴图");
        let arranged = positions(&rects, key);
        let min_x = rects.iter().map(|r| r.x).min().unwrap();
        let min_y = rects.iter().map(|r| r.y).min().unwrap();
        let max_x = rects.iter().map(|r| r.x + r.w).max().unwrap();
        let max_y = rects.iter().map(|r| r.y + r.h).max().unwrap();
        let (sw, sh) = cx.global::<Core>().desktop.size();
        let dx = match key {
            "west" => -16,
            "east" => 16,
            _ => 0,
        }
        .clamp(-min_x, (sw - max_x).max(-min_x));
        let dy = match key {
            "north" => -16,
            "south" => 16,
            _ => 0,
        }
        .clamp(-min_y, (sh - max_y).max(-min_y));
        let show = selected.iter().all(|w| w.read(cx).is_ok_and(|p| p.hidden));
        let anchor = (rects[0].x, rects[0].y);
        let len = selected.len();
        if key == "save" {
            let opts = cx.global::<Prefs>().for_action(crate::routes::Route::Pin);
            let jobs = selected
                .iter()
                .filter_map(|w| w.read(cx).ok().map(|p| p.doc.clone()))
                .collect::<Vec<_>>();
            self.message = "正在保存…".into();
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        let mut count = 0;
                        let mut error = String::new();
                        for doc in jobs {
                            match opts.save(&doc.flat(), doc.base.dimensions()) {
                                Ok(_) => count += 1,
                                Err(e) => error = e.to_string(),
                            }
                        }
                        format!("已保存 {count} / {len}  {error}")
                    })
                    .await;
                let _ = this.update(cx, |s, cx| {
                    s.message = result;
                    cx.notify()
                });
            })
            .detach();
            return Ok(());
        }
        for (i, handle) in selected.into_iter().enumerate() {
            handle.update(cx, |p, w, cx| match key {
                "hide" => p.visible(show, w, cx),
                "close" => w.remove_window(),
                "release" => p.release(w, cx),
                _ if p.locked => (),
                "plus" | "minus" => {
                    let factor = if key == "plus" { 1.1 } else { 1. / 1.1 };
                    let adjust = |origin: i32, x: i32| {
                        origin + ((x - origin) as f32 * factor).round() as i32
                    };
                    p.move_to(
                        (adjust(anchor.0, rects[i].x), adjust(anchor.1, rects[i].y)),
                        p.zoom * factor,
                        cx,
                    )
                }
                "west" | "east" | "north" | "south" => {
                    p.move_to((rects[i].x + dx, rects[i].y + dy), p.zoom, cx)
                }
                _ => p.move_to(arranged[i], p.zoom, cx),
            })?;
        }
        self.sheet = None;
        Ok(())
    }
    fn apply(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Err(e) = self.batch(key, cx) {
            self.message = e.to_string();
        }
        cx.notify();
    }
    fn item(&mut self, id: u64, key: &str, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        self.message.clear();
        match key {
            "star" => cx.global_mut::<History>().favorite(id),
            "forget" => cx.global_mut::<History>().remove(id),
            "collage" => {
                crate::collage::push("历史图片", cx.global::<History>().pixels(id)?, false, cx)?;
                w.remove_window()
            }
            "pin" => {
                let doc = cx.global::<History>().document(id)?;
                pin::open(doc, None, cx);
                w.remove_window()
            }
            "copy" => {
                let pixels = cx.global::<History>().pixels(id)?;
                crate::copy_image(pixels.as_ref().clone(), cx)?;
                self.message = "已复制图片".into();
            }
            "save" => crate::save_as::open(cx.global::<History>().pixels(id)?.as_ref().clone(), cx),
            "ocr" => crate::ocr_view::open(cx.global::<History>().pixels(id)?.as_ref().clone(), cx),
            "capture" => {
                let area = cx
                    .global::<History>()
                    .entries
                    .iter()
                    .find(|r| r.id == id)
                    .and_then(|r| r.area)
                    .context("没有记录选区")?;
                cx.global::<Core>()
                    .commands
                    .try_send(Command::Custom(Capture {
                        initial: Some(area),
                        ..Default::default()
                    }))?;
            }
            _ => {}
        }
        Ok(())
    }
    fn clicked(&mut self, id: u64, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        if let Err(e) = self.item(id, key, w, cx) {
            self.message = format!("{e:#}")
        }
        cx.notify()
    }
    fn check(&mut self, id: u32, cx: &mut Context<Self>) {
        if self.checked.contains(&id) {
            self.checked.retain(|&v| v != id)
        } else {
            self.checked.push(id)
        }
        self.message.clear();
        cx.notify()
    }
    fn thumbs(&mut self, rows: &[Record], cx: &mut Context<Self>) {
        let needed = rows.iter().map(|r| r.id).collect::<HashSet<_>>();
        self.thumbs.retain(|key, img| {
            if needed.contains(key) {
                true
            } else {
                cx.drop_image(img.clone(), None);
                false
            }
        });
        self.waiting.retain(|key| needed.contains(key));
        for row in rows {
            let id = row.id;
            if row.kind == Kind::Area || self.thumbs.contains_key(&id) || !self.waiting.insert(id) {
                continue;
            }
            let r = row.clone();
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { r.thumbnail().map(texture) })
                    .await;
                let _ = this.update(cx, |s, cx| {
                    if !s.waiting.contains(&id) {
                        return;
                    }
                    if let Ok(img) = result {
                        s.thumbs.insert(id, img);
                    }
                    cx.notify()
                });
            })
            .detach();
        }
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if self.sheet.is_some() {
            if self.fields.composing(cx) {
                return;
            }
            match k.key.as_str() {
                "escape" => self.reset(w, cx),
                "enter" => self.confirm(w, cx),
                _ => {}
            }
            return;
        }
        match k.key.as_str() {
            "escape" if !self.checked.is_empty() => self.checked.clear(),
            "escape" => w.remove_window(),
            "a" if k.modifiers.control && self.page == Page::Pins => {
                self.checked = session::all(cx)
                    .iter()
                    .filter_map(|w| w.read(cx).ok().map(|p| p.id))
                    .collect()
            }
            "j" if k.modifiers.control && !self.checked.is_empty() => self.apply("collage", cx),
            "s" if k.modifiers.control && !self.checked.is_empty() => self.apply("save", cx),
            "left" if !self.checked.is_empty() => self.apply("west", cx),
            "up" if !self.checked.is_empty() => self.apply("north", cx),
            "down" if !self.checked.is_empty() => self.apply("south", cx),
            "right" if !self.checked.is_empty() => self.apply("east", cx),
            "left" | "pageup" => self.index = self.index.saturating_sub(1),
            "right" | "pagedown" => self.index += 1,
            "1" => self.select(Page::Pins, w, cx),
            "2" => self.select(Page::Images, w, cx),
            "3" => self.select(Page::Areas, w, cx),
            "4" => self.select(Page::Closed, w, cx),
            "5" => self.select(Page::Stars, w, cx),
            _ => return,
        }
        cx.notify()
    }
}
#[cfg(test)]
mod tests {
    use super::{Rect, positions};
    #[test]
    fn first_pin_is_anchor_for_alignment_and_spacing() {
        let rects = [
            Rect::new(33, 42, 100, 66),
            Rect::new(268, 131, 111, 83),
            Rect::new(818, 488, 198, 90),
        ];
        assert_eq!(positions(&rects, "row"), [(33, 42), (143, 42), (264, 42)]);
        assert_eq!(
            positions(&rects, "right"),
            [(33, 42), (22, 131), (-65, 488)]
        );
        assert_eq!(
            positions(&rects, "column"),
            [(33, 42), (33, 118), (33, 211)]
        )
    }
}
