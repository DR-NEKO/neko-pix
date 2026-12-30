//! Passive probes expose only a presence badge. No payload leaves the
//! document until the user opens the results and asks for a copy.
use crate::{
    annotations::Annotations,
    codes::{self, Code},
    copy_text,
    document::Rect,
    prefs::Prefs,
    ui::*,
};
use gpui::{prelude::*, *};
use image::RgbaImage;
use std::{sync::Arc, time::Duration};

#[derive(Default)]
pub struct Probe {
    task: Option<Task<()>>,
    pub found: bool,
}
impl Probe {
    pub fn schedule<T: 'static>(
        &mut self,
        base: &Arc<RgbaImage>,
        area: Rect,
        marks: &Annotations,
        matte: Option<&crate::cutout::Matte>,
        state: fn(&mut T) -> &mut Probe,
        cx: &mut Context<T>,
    ) {
        if !cx.global::<Prefs>().auto_qr {
            *self = Self::default();
            return;
        }
        if self.task.is_some() || area.w.min(area.h) < 45 || area.w.max(area.h) > 12000 {
            return;
        }
        let base = base.clone();
        let layers = marks.snapshot();
        let matte = matte.cloned();
        self.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(460))
                .await;
            let found = cx
                .background_executor()
                .spawn(async move {
                    if matte.is_none() && layers.is_empty() && area == Rect::of(&base) {
                        return !codes::scan(&base, false).is_empty();
                    }
                    let mut frame = area.crop(&base);
                    if let Some(mask) = &matte {
                        mask.clip(&mut frame, false)
                    }
                    layers.paint(&mut frame);
                    if let Some(mask) = &matte {
                        mask.clip(&mut frame, true)
                    }
                    !codes::scan(&frame, false).is_empty()
                })
                .await;
            if found {
                let _ = this.update(cx, |s, cx| {
                    state(s).found = true;
                    cx.notify()
                });
            }
        }));
    }
}

pub struct Closed;
pub struct Sheet {
    focus: FocusHandle,
    standalone: bool,
    entries: Option<Vec<Code>>,
    index: usize,
    message: String,
}
impl EventEmitter<Closed> for Sheet {}
impl Sheet {
    pub fn new(
        source: Arc<RgbaImage>,
        standalone: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if standalone {
            float_while_active(w, cx)
        }
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        cx.spawn(async move |weak, cx| {
            let entries = cx
                .background_executor()
                .spawn(async move { codes::scan(&source, true) })
                .await;
            let _ = weak.update(cx, |s, cx| {
                s.entries = Some(entries);
                cx.notify()
            });
        })
        .detach();
        Self {
            focus,
            standalone,
            entries: None,
            index: 0,
            message: String::new(),
        }
    }
    fn close(&self, win: &mut Window, cx: &mut Context<Self>) {
        if self.standalone {
            win.remove_window()
        } else {
            cx.emit(Closed)
        }
    }
    fn count(&self) -> usize {
        self.entries.as_ref().map_or(0, Vec::len)
    }
    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.index = (self.index as isize + by).rem_euclid(self.count().max(1) as isize) as usize;
        self.message.clear();
        cx.notify()
    }
    fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some(entry) = self
            .entries
            .as_ref()
            .and_then(|items| items.get(self.index))
        {
            self.message = match copy_text(entry.value.clone(), cx) {
                Ok(()) => "已复制内容".into(),
                Err(err) => err.to_string(),
            };
            cx.notify()
        }
    }
    fn key(&mut self, event: &KeyDownEvent, win: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let k = &event.keystroke;
        match k.key.as_str() {
            "escape" => self.close(win, cx),
            "left" => self.step(-1, cx),
            "right" => self.step(1, cx),
            "c" if k.modifiers.control => self.copy(cx),
            "enter" => self.copy(cx),
            _ => {}
        }
    }
}
fn readable(raw: &str) -> String {
    // Expose control and bidi formatting marks that could disguise a URI.
    raw.chars().fold(String::new(), |mut out, c| {
        if (c.is_control() && c != '\n' && c != '\t')
            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200e}'|'\u{200f}')
        {
            out.extend(c.escape_unicode());
        } else {
            out.push(c)
        }
        out
    })
}
impl Render for Sheet {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.count();
        let entry = self.entries.as_ref().and_then(|v| v.get(self.index));
        let mut head = heading("scan", "二维码与条码").child(spacer());
        if n > 1 {
            head = head
                .child(
                    action("prev", "back", "", false)
                        .on_click(cx.listener(|s, _, _, cx| s.step(-1, cx))),
                )
                .child(muted(format!("{}/{}", self.index + 1, n)))
                .child(
                    action("next", "arrow-right", "", false)
                        .on_click(cx.listener(|s, _, _, cx| s.step(1, cx))),
                );
        }
        let head = head.child(
            action("exit", "close", "", false).on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
        );
        let mut result = div()
            .id("payload")
            .overflow_y_scroll()
            .min_h_0()
            .flex_1()
            .p(px(13.))
            .text_size(px(14.))
            .line_height(px(22.))
            .bg(tone(0xf4f7f9))
            .rounded(px(8.));
        let info = if let Some(code) = entry {
            let literal = readable(&code.value);
            let has_control = literal != code.value;
            result = result.child(div().whitespace_normal().child(literal));
            if has_control {
                format!("{}  ·  含控制字符，复制会保留原文", code.kind)
            } else {
                format!("{}  ·  {} 个字符", code.kind, code.value.chars().count())
            }
        } else if self.entries.is_none() {
            result = result.child(muted("正在本地识别…"));
            "本机离线处理".to_string()
        } else {
            result = result.child("未检测到清晰的条码。请让图案和周围的留白完整入框，再试一次。");
            "可识别 QR、Data Matrix、Code 128、EAN、UPC 等".to_string()
        };
        let status = if self.message.is_empty() {
            "仅显示内容，不自动打开链接".to_string()
        } else {
            self.message.clone()
        };
        let box_width = (f32::from(w.viewport_size().width) - 16.).clamp(200., 486.);
        let box_height = (f32::from(w.viewport_size().height) - 16.).clamp(180., 310.);
        let inner = card()
            .when(self.standalone, |d| {
                d.size_full().rounded_none().shadow_none()
            })
            .when(!self.standalone, |d| d.w(px(box_width)).h(px(box_height)))
            .child(head)
            .child(muted(info))
            .child(result)
            .child(
                row()
                    .gap(px(6.))
                    .child(muted(status).flex_1().truncate())
                    .child(
                        action("cancel", "", "返回", false)
                            .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
                    )
                    .when(n > 0, |d| {
                        d.child(
                            action("copy", "copy", "复制内容", false)
                                .on_click(cx.listener(|s, _, _, cx| s.copy(cx))),
                        )
                    }),
            );
        div()
            .absolute()
            .inset_0()
            .occlude()
            .font_family(crate::ui::font(cx))
            .flex()
            .items_center()
            .justify_center()
            .when(!self.standalone, |d| d.bg(rgba(0x10233255)))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(inner)
    }
}
pub fn open(source: Arc<RgbaImage>, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(486.), px(310.)), cx);
    cx.open_window(options(bounds, false), move |win, cx| {
        win.set_window_title("二维码与条码 · NekoPix");
        place(win, cx, 486., 310.);
        cx.new(move |cx| Sheet::new(source, true, win, cx))
    })
    .detach_and_log_err(cx);
}
