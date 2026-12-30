//! Select real OCR text on a floating image. Do geometry in source pixels,
//! including when the image is letterboxed in a tiny pin.
use super::*;
use crate::{
    annotations::{Style, Tool},
    ocr::{Job, Language, text::TextMap},
};

struct EarlyDrag {
    begin: Pos,
    latest: Option<Pos>,
    double: bool,
    held: bool,
}
impl EarlyDrag {
    fn selects(&self) -> bool {
        self.double || self.latest.is_some_and(|end| self.begin != end)
    }
}
#[derive(Default)]
pub(super) struct Reading {
    // A passive job or cached map alone must never put the pin in text mode.
    manual: bool,
    language: Option<Language>,
    early: Option<EarlyDrag>,
    select_all: bool,
    copy: bool,
    decoration: Option<(&'static str, WindowHandle<Pin>)>,
    quick: bool,
    job: Option<Job>,
    map: Option<TextMap>,
}
impl Reading {
    pub(super) fn can_select(&self) -> bool {
        self.map.is_some()
    }
    pub(super) fn active(&self) -> bool {
        self.manual || self.selected()
    }
    fn selected(&self) -> bool {
        self.map.as_ref().and_then(TextMap::selected).is_some()
    }
    fn exit(&mut self) {
        let mut map = self.map.take();
        if let Some(map) = &mut map {
            map.clear();
        }
        *self = Self {
            language: self.language,
            map,
            ..Default::default()
        };
    }
}
impl Pin {
    fn flat_source(&self) -> &Document {
        self.baseline.as_ref().unwrap_or(&self.doc)
    }
    fn read_pos(&self, at: Point<Pixels>, win: &Window) -> Pos {
        let r = Rect::of(&self.doc.base);
        self.effects.inverse(
            self.viewport(win).pixel(viewport::native(at, win)),
            (r.w, r.h),
        )
    }
    fn automatic_language(&self, cx: &App) -> Option<Language> {
        let prefs = cx.global::<Prefs>();
        (prefs.auto_pin_ocr
            && !self.doc.meta.private
            && !self.hidden
            && !self.discard
            && self.movie.is_none()
            && self.live.is_none())
        .then_some(prefs.ocr_lang)
    }
    pub(super) fn schedule_text(&mut self, cx: &mut Context<Self>) {
        if self.reading.manual {
            return;
        }
        let language = self.automatic_language(cx);
        // Keep the attempted language even on failure so a missing engine
        // isn't launched again on every mouse movement.
        if self.reading.language == language {
            return;
        }
        self.reading = Reading {
            language,
            ..Default::default()
        };
        let Some(lang) = language else { return };
        self.reading.job = Some(Job::passive(
            lang,
            cx,
            move |s, cx| {
                if s.automatic_language(cx) != Some(lang) {
                    return None;
                }
                let doc = s.flat_source();
                Some((doc.base.clone(), doc.marks.snapshot()))
            },
            move |s, map, cx| {
                s.reading.job = None;
                if s.automatic_language(cx) == Some(lang) {
                    s.reading.map = map;
                    cx.notify()
                }
            },
        ));
    }
    pub(super) fn edge(at: Point<Pixels>, view: Size<Pixels>) -> bool {
        // Keep a narrow drag target even on tightly cropped text.
        let edge = px(6.);
        at.x < edge || at.y < edge || at.x >= view.width - edge || at.y >= view.height - edge
    }
    pub(super) fn text_hit(&self, at: Point<Pixels>, win: &Window) -> bool {
        !self.pass
            && !self.hidden
            && !win.modifiers().shift
            && self.drag.is_none()
            && (self.reading.manual || !Self::edge(at, win.viewport_size()))
            && self
                .reading
                .map
                .as_ref()
                .is_some_and(|map| map.hit(self.read_pos(at, win)).is_some())
    }
    pub(super) fn read_text(&mut self, quick: bool, cx: &mut Context<Self>) {
        let lang = cx.global::<Prefs>().ocr_lang;
        if !quick && self.reading.manual {
            self.reading.exit();
            cx.notify();
            return;
        }
        if !quick && self.reading.language == Some(lang) && self.reading.map.is_some() {
            self.reading.manual = true;
            cx.notify();
            return;
        }
        self.status.clear();
        self.reading = Reading {
            manual: true,
            quick,
            language: Some(lang),
            ..Default::default()
        };
        let pixels = self.flat_source().flat();
        let fmt = cx.global::<Prefs>().quick_format;
        self.reading.job = Some(Job::pin(pixels, lang, cx, move |s, result, cx| {
            s.reading.job = None;
            match result {
                Err(e) => {
                    if e.to_string() != crate::ocr::EMPTY {
                        s.status = e.to_string();
                    }
                }
                Ok(result) if quick => {
                    s.status = match crate::copy_text(fmt.apply(&result.text), cx) {
                        Ok(_) => "已复制识别文字".to_string(),
                        Err(e) => e.to_string(),
                    };
                }
                Ok(result) => {
                    let mut map = TextMap::new(&result);
                    if s.reading.select_all {
                        map.all()
                    } else if let Some(drag) = s.reading.early.take()
                        && map.start_pin(drag.begin, drag.double)
                    {
                        if let Some(last) = drag.latest {
                            map.drag(last)
                        }
                        if !drag.held {
                            map.end()
                        }
                    }
                    if let Some((key, owner)) = s.reading.decoration.take() {
                        let copy = s.reading.copy;
                        cx.defer(move |cx| {
                            let _ = owner.update(cx, |pin, w, cx| {
                                if pin
                                    .reading
                                    .map
                                    .as_ref()
                                    .and_then(TextMap::selected)
                                    .is_none()
                                {
                                    return;
                                }
                                pin.text_action(key, w, cx);
                                if copy && !pin.reading.active() {
                                    pin.run("copy", w, cx)
                                }
                            });
                        });
                    } else if s.reading.copy
                        && let Some(text) = map.selected()
                        && let Err(e) = crate::copy_text(text.to_owned(), cx)
                    {
                        s.status = e.to_string();
                    }
                    s.reading.map = Some(map);
                }
            }
            if s.reading.map.is_none() {
                s.reading = Reading {
                    language: (!quick).then_some(lang),
                    ..Default::default()
                };
            }
            cx.notify()
        }));
        cx.notify();
    }
    pub(super) fn text_down(
        &mut self,
        event: &MouseDownEvent,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.reading.manual && self.reading.map.is_none() {
            return false;
        }
        if event.modifiers.shift
            || (!self.reading.manual && Self::edge(event.position, w.viewport_size()))
        {
            if self.reading.selected() {
                self.reading.exit();
                cx.notify();
            }
            return false;
        }
        let p = self.read_pos(event.position, w);
        if self.reading.job.is_some() && !self.reading.quick {
            self.reading.select_all = false;
            self.reading.copy = false;
            self.reading.decoration = None;
            self.reading.early = Some(EarlyDrag {
                begin: p,
                latest: None,
                double: event.click_count > 1,
                held: true,
            });
            cx.notify();
            return true;
        }
        if let Some(map) = self.reading.map.as_mut() {
            let hit = map.start_pin(p, event.click_count > 1);
            cx.notify();
            if hit {
                return true;
            }
        }
        self.reading.manual && event.click_count > 1
    }
    pub(super) fn text_drag(&mut self, at: Point<Pixels>, w: &Window, cx: &mut Context<Self>) {
        // Called only for a held left button or its final release.
        if self.reading.job.is_some() && self.reading.early.as_ref().is_some_and(|d| d.held) {
            let p = self.read_pos(at, w);
            if let Some(d) = &mut self.reading.early {
                d.latest = Some(p);
            }
        } else if self.reading.map.as_ref().is_some_and(TextMap::dragging) {
            let p = self.read_pos(at, w);
            if let Some(map) = self.reading.map.as_mut() {
                map.drag(p);
            }
            cx.notify()
        }
    }
    pub(super) fn end_text(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = &mut self.reading.early {
            d.held = false
        }
        if let Some(map) = self.reading.map.as_mut()
            && map.dragging()
        {
            map.end();
            cx.notify()
        }
    }
    pub(super) fn read_key(
        &mut self,
        k: &Keystroke,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.reading.active() {
            return false;
        }
        match k.key.as_str() {
            "escape" if self.reading.manual => self.reading.exit(),
            "a" if k.modifiers.control => {
                if self.reading.job.is_some() && !self.reading.quick {
                    self.reading.select_all = true;
                    self.reading.early = None;
                    self.reading.copy = false;
                    self.reading.decoration = None;
                }
                if let Some(map) = &mut self.reading.map {
                    map.all();
                }
            }
            "c" if k.modifiers.control && !k.modifiers.shift => {
                if self.reading.job.is_some()
                    && (self.reading.select_all
                        || self.reading.early.as_ref().is_some_and(EarlyDrag::selects))
                {
                    self.reading.copy = true
                } else if self.reading.selected() {
                    self.text_action("text-copy", w, cx)
                } else {
                    return false;
                }
            }
            "h" | "u"
                if k.modifiers.control
                    && self.reading.job.is_some()
                    && (self.reading.select_all
                        || self.reading.early.as_ref().is_some_and(EarlyDrag::selects)) =>
            {
                if let Some(owner) = w.window_handle().downcast::<Pin>() {
                    self.reading.decoration = Some((
                        if k.key == "h" {
                            "highlight"
                        } else {
                            "underline"
                        },
                        owner,
                    ));
                    self.reading.copy = false
                }
            }
            "h" if k.modifiers.control => self.text_action("highlight", w, cx),
            "u" if k.modifiers.control => self.text_action("underline", w, cx),
            _ => return false,
        }
        cx.notify();
        true
    }
    pub(super) fn text_action(&mut self, key: &str, win: &mut Window, cx: &mut Context<Self>) {
        let Some(map) = self.reading.map.as_ref() else {
            return;
        };
        if key == "text-copy" {
            if let Some(text) = map.selected()
                && let Err(e) = crate::copy_text(text.into(), cx)
            {
                self.status = e.to_string();
            }
            cx.notify();
            return;
        }
        let size = Rect::of(&self.flat_source().base);
        let mut regions = vec![];
        let highlighter = key == "highlight";
        for r in map.boxes() {
            let patch = if highlighter {
                Rect::new(r.x - 1, r.y - 1, r.w + 2, r.h + 2)
            } else {
                let h = (r.h / 10).clamp(2, 8);
                Rect::new(r.x, (r.y + r.h + 1).min(size.h - h), r.w, h)
            };
            if let Some(rect) = patch.intersect(size) {
                regions.push(self.effects.project(rect, (size.w, size.h)))
            }
        }
        if regions.is_empty() {
            return;
        }
        let color = if highlighter {
            [255, 214, 27, 90]
        } else {
            [232, 64, 62, 255]
        };
        let style = Style {
            color,
            filled: true,
            ..Default::default()
        };
        let mut document = self.doc.clone();
        document.meta.original = None;
        document.marks.regions(&regions, Tool::Rect, style);
        self.replace(document, win, cx);
        self.status = "已添加标注，按空格可编辑或撤销".into();
        cx.notify()
    }
    pub(super) fn text_overlay(&self, mut root: Stateful<Div>, w: &Window) -> Stateful<Div> {
        let size = Rect::of(&self.flat_source().base);
        let fit = self.viewport(w);
        let logical = |value: i32| px(value as f32 / w.scale_factor());
        if let Some(map) = &self.reading.map {
            for r in map.boxes() {
                let r = self.effects.project(r, (size.w, size.h));
                let Some(rect) = fit.project(r).intersect(fit.window) else {
                    continue;
                };
                root = root.child(
                    div()
                        .absolute()
                        .left(logical(rect.x))
                        .top(logical(rect.y))
                        .w(logical(rect.w))
                        .h(logical(rect.h))
                        .bg(rgba(0x0ac6ad52))
                        .border_b_1()
                        .border_color(rgb(TEAL)),
                )
            }
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::{Language, Reading, TextMap};
    use crate::ocr::{OcrResult, Word};

    #[test]
    fn passive_cache_stays_out_of_the_way_until_text_is_selected() {
        let result = OcrResult {
            text: "设备".into(),
            words: vec![Word {
                line: 0,
                rect: (25, 10, 40, 18),
                text: "设备".into(),
            }],
        };
        let mut reading = Reading {
            language: Some(Language::Mixed),
            map: Some(TextMap::new(&result)),
            ..Default::default()
        };
        assert!(!reading.active());
        assert!(!reading.map.as_mut().unwrap().start((12, 45), false));
        assert!(!reading.active());
        let map = reading.map.as_mut().unwrap();
        assert!(map.start_pin((30, 20), false));
        map.drag((30, 20));
        map.end();
        assert!(!reading.active());
        let map = reading.map.as_mut().unwrap();
        assert!(map.start_pin((30, 20), false));
        map.drag((52, 20));
        map.end();
        assert_eq!(map.selected(), Some("设备"));
        assert!(reading.active() && reading.selected());
        reading.exit();
        assert!(!reading.active() && !reading.selected());
        assert_eq!(reading.language, Some(Language::Mixed));
        assert!(reading.map.as_ref().unwrap().hit((30, 20)).is_some());
    }
}
