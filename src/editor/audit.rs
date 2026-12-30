//! Review directly over the frozen selection. The inspector uses only box
//! locations and categories. It never displays detected secrets in a list.
use super::*;
use crate::{
    ocr,
    redact::{Candidate, Kind, LIMIT, from_codes, from_text},
};
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicBool, Ordering},
};
const MASK: [u8; 4] = [25, 33, 44, 255];

pub(super) struct Audit {
    cancel: Arc<AtomicBool>,
    job: Option<Task<()>>,
    items: Vec<Candidate>,
    history: VecDeque<Vec<Candidate>>,
    linked: bool,
    outlines: bool,
    top: bool,
    note: String,
    drag: Option<(Pos, Pos)>,
}
impl Drop for Audit {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release)
    }
}
impl Audit {
    fn remember(&mut self) {
        if self.history.len() >= 32 {
            self.history.pop_front();
        }
        self.history.push_back(self.items.clone());
    }
    fn toggle(&mut self, p: Pos, remove: bool) {
        let Some(index) = self.items.iter().rposition(|v| v.area.contains(p)) else {
            return;
        };
        self.remember();
        let candidate = self.items[index].clone();
        if remove {
            self.items.remove(index);
        } else {
            for (i, item) in self.items.iter_mut().enumerate() {
                if i == index || self.linked && item.duplicate_of(&candidate) {
                    item.enabled = !candidate.enabled;
                }
            }
        }
    }
    fn switch(&mut self, kind: Option<Kind>) {
        self.remember();
        let matches = |c: &Candidate| kind.is_none_or(|k| c.kind == k);
        let on = self.items.iter().any(|c| matches(c) && !c.enabled);
        for c in self.items.iter_mut().filter(|c| matches(c)) {
            c.enabled = on;
        }
    }
}
impl Editor {
    pub(super) fn audit_begin(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.close_panel(win, cx);
        self.picked = None;
        let image = self.region_image();
        let lang = cx.global::<Prefs>().ocr_lang;
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let job = cx.spawn(async move |weak, cx| {
            let (candidates, warning) = cx
                .background_executor()
                .spawn(async move {
                    let results = ocr::recognize_with(&image, lang, ocr::Layout::Sparse, &token);
                    if token.load(Ordering::Acquire) {
                        return (Vec::new(), String::new());
                    }
                    let mut items = from_codes(crate::codes::scan(&image, true));
                    let warning = match results {
                        Ok(words) => {
                            items.extend(from_text(&words, &image));
                            String::new()
                        }
                        Err(e) => e.to_string(),
                    };
                    (items, warning)
                })
                .await;
            let _ = weak.update(cx, |s, cx| {
                let Some(review) = &mut s.audit else { return };
                let limited = review.items.len() + candidates.len() >= LIMIT;
                let count = candidates.len();
                review.items.extend(
                    candidates
                        .into_iter()
                        .take(LIMIT.saturating_sub(review.items.len())),
                );
                review.history.clear();
                review.job = None;
                review.note = if limited {
                    "已达候选上限，请缩小选区检查".into()
                } else if !warning.is_empty() {
                    format!("可手动补框　·　{warning}")
                } else if count == 0 {
                    "未发现匹配项，仍可拖选补框".into()
                } else {
                    "自动检测可能漏项，请核对".into()
                };
                cx.notify()
            });
        });
        let v = self.view(win);
        let (_, top, _, height) = v.rect(self.selected.unwrap());
        self.probe = Default::default();
        self.audit = Some(Audit {
            cancel,
            job: Some(job),
            items: vec![],
            history: Default::default(),
            linked: true,
            outlines: false,
            top: top > 144. && top + height > v.h - 156.,
            note: "本地识别中…".into(),
            drag: None,
        });
        cx.notify()
    }
    fn audit_act(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(r) = self.audit.as_mut() else { return };
        match id {
            "quit" => self.audit = None,
            "top" => r.top = !r.top,
            "sync" => r.linked = !r.linked,
            "reveal" => r.outlines = !r.outlines,
            "all" => r.switch(None),
            "undo" => {
                if let Some(previous) = r.history.pop_back() {
                    r.items = previous
                }
            }
            "ok" if r.job.is_none() => {
                let boxes: Vec<_> = r
                    .items
                    .iter()
                    .filter(|c| c.enabled)
                    .map(|c| c.area)
                    .collect();
                if boxes.is_empty() {
                    r.note = "请先选择候选或拖选补框".into()
                } else {
                    self.marks.regions(&boxes, Tool::Mask, Style::new(MASK, 1));
                    self.audit = None;
                    self.picked = None;
                    self.tool = Tool::Move;
                    self.notice = format!("已遮挡 {} 处，Ctrl+Z 整组撤销", boxes.len());
                    self.dirty = true;
                }
            }
            _ => {}
        }
        cx.notify()
    }
    pub(super) fn audit_key(&mut self, k: &Keystroke, cx: &mut Context<Self>) {
        let id = match k.key.as_str() {
            "escape" => "quit",
            "enter" => "ok",
            "tab" => "top",
            "l" => "sync",
            "space" => "reveal",
            "z" if k.modifiers.control => "undo",
            "a" if k.modifiers.control => "all",
            _ => return,
        };
        self.audit_act(id, cx)
    }
    fn audit_down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let at = self.view(w).to_source(e.position);
        if !self.selected.is_some_and(|r| r.contains(at)) {
            return;
        }
        let p = self.relative(at);
        let Some(r) = &mut self.audit else { return };
        if e.button == MouseButton::Right {
            r.toggle(p, true)
        } else {
            r.drag = Some((p, p))
        }
        cx.notify()
    }
    fn audit_move(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        let p = self.relative(self.view(w).to_source(e.position));
        if let Some(r) = &mut self.audit
            && let Some((_, to)) = &mut r.drag
        {
            *to = p;
            cx.notify()
        }
    }
    fn audit_up(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        let p = self.relative(self.view(w).to_source(e.position));
        let Some(r) = &mut self.audit else { return };
        if let Some((start, _)) = r.drag.take() {
            let rect = Rect::from_points(start, p);
            if rect.w <= 3 && rect.h <= 3 {
                r.toggle(start, false)
            } else if r.items.len() < LIMIT {
                r.remember();
                r.items.push(Candidate::manual(rect));
            } else {
                r.note = "已到上限，右键移除一处再补框".into()
            }
            cx.notify()
        }
    }
    fn audit_btn(
        &self,
        id: &'static str,
        glyph: &'static str,
        label: &'static str,
        active: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        chip(id, glyph, label, active).on_click(cx.listener(move |s, _, _, cx| s.audit_act(id, cx)))
    }
    pub(super) fn audit_overlay(&self, v: View, sel: Rect, cx: &mut Context<Self>) -> Div {
        let a = self.audit.as_ref().unwrap();
        let mask = |r: Rect, enabled: bool| {
            let (x, y, w, h) = v.rect(Rect::new(sel.x + r.x, sel.y + r.y, r.w, r.h));
            let layer = div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h));
            if enabled && !a.outlines {
                layer.bg(rgb(0x19212c))
            } else if enabled {
                layer
                    .bg(rgba(0xfb804532))
                    .border_2()
                    .border_color(rgb(0xff8143))
            } else {
                layer
                    .bg(rgba(0xf8b62c13))
                    .border_1()
                    .border_color(rgb(0xe7930c))
            }
        };
        let mut canvas = div()
            .absolute()
            .inset_0()
            .occlude()
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::audit_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::audit_down))
            .on_mouse_move(cx.listener(Self::audit_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::audit_up));
        for c in &a.items {
            canvas = canvas.child(mask(c.area, c.enabled))
        }
        if let Some((start, end)) = a.drag {
            canvas = canvas.child(mask(Rect::from_points(start, end), true))
        }
        let n = a.items.iter().filter(|c| c.enabled).count();
        let waiting = a.job.is_some();
        let width = (v.w - 20.).min(780.);
        let tiny = width < 622.;
        let mut groups = row().gap(px(5.)).flex_wrap();
        for kind in Kind::ALL {
            let count = a.items.iter().filter(|c| c.kind == kind).count();
            if count > 0 {
                let on = a
                    .items
                    .iter()
                    .filter(|c| c.kind == kind && c.enabled)
                    .count();
                groups = groups.child(
                    dynamic(
                        kind.label(),
                        "",
                        format!("{} {on}/{count}", kind.label()),
                        on > 0,
                    )
                    .px(px(7.))
                    .h(px(26.))
                    .text_size(px(12.))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if let Some(a) = &mut s.audit {
                            a.switch(Some(kind));
                            cx.notify()
                        }
                    })),
                );
            }
        }
        let mut sheet = card()
            .occlude()
            .w(px(width))
            .gap(px(7.))
            .p(px(12.))
            .absolute()
            .left(px((v.w - width) / 2.))
            .when(a.top, |d| d.top(px(14.)))
            .when(!a.top, |d| d.bottom(px(14.)))
            .child(
                row()
                    .gap(px(7.))
                    .child(heading("privacy", "检查敏感信息"))
                    .child(muted(format!("已选 {n} 处")))
                    .child(sep())
                    .child(muted(a.note.clone()).flex_1().truncate())
                    .child(self.audit_btn(
                        "top",
                        if a.top { "arrow-down" } else { "arrow-up" },
                        if tiny { "" } else { "移开" },
                        false,
                        cx,
                    ))
                    .child(self.audit_btn("quit", "close", "", false, cx)),
            );
        if !a.items.is_empty() {
            sheet = sheet.child(groups)
        }
        let tools = row()
            .gap(px(4.))
            .child(self.audit_btn(
                "all",
                "check",
                if n > 0 && n == a.items.len() {
                    "全不选"
                } else {
                    "全选"
                },
                false,
                cx,
            ))
            .child(self.audit_btn(
                "sync",
                "link",
                if tiny { "同步" } else { "同步重复项" },
                a.linked,
                cx,
            ))
            .child(self.audit_btn(
                "reveal",
                "eye",
                if a.outlines { "看遮挡" } else { "看原文" },
                a.outlines,
                cx,
            ))
            .child(
                self.audit_btn("undo", "undo", "", false, cx)
                    .opacity(if a.history.is_empty() { 0.45 } else { 1. }),
            )
            .child(spacer())
            .when(!tiny, |d| {
                d.child(muted("单击切换　拖动补框　右键移除").truncate())
            })
            .child(
                self.audit_btn("ok", "mask", "应用遮挡", false, cx)
                    .opacity(if waiting || n == 0 { 0.48 } else { 1. }),
            );
        div()
            .absolute()
            .inset_0()
            .child(canvas)
            .child(sheet.child(tools))
    }
}
