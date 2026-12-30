use super::runner::{self, Batch};
use crate::{Core, ui::*};
use gpui::{prelude::*, *};
use std::time::Duration;

pub enum Note {
    Working,
    Finished(String),
    Problem(String, Box<Batch>),
}
struct Feedback {
    note: Note,
    stamp: u64,
}
struct Pending(Option<Note>);
impl Global for Pending {}
pub fn refresh(cx: &mut App) {
    if let Some(h) = crate::find_window::<Feedback>(cx) {
        let _ = h.update(cx, |_, _, cx| cx.notify());
    }
}
pub fn dismiss(cx: &mut App) -> bool {
    if cx.has_global::<Pending>() {
        cx.global_mut::<Pending>().0 = None;
    }
    crate::find_window::<Feedback>(cx)
        .is_some_and(|h| h.update(cx, |_, w, _| w.remove_window()).is_ok())
}
pub fn show(note: Note, cx: &mut App) {
    if cx.has_global::<Pending>() {
        cx.global_mut::<Pending>().0 = Some(note);
        return;
    }
    if let Some(h) = crate::find_window::<Feedback>(cx) {
        let _ = h.update(cx, |s, w, cx| s.replace(note, w, cx));
        return;
    }
    cx.set_global(Pending(Some(note)));
    let mut opts = options(at(0., 0., 464., 58.), true);
    opts.focus = false;
    let opened = cx.open_window(opts, |w, cx| {
        w.set_window_title("组合动作 · NekoPix");
        cx.new(|cx: &mut Context<Feedback>| {
            let mut s = Feedback {
                note: Note::Working,
                stamp: 0,
            };
            let next = cx.global_mut::<Pending>().0.take();
            if let Some(note) = next {
                s.replace(note, w, cx)
            } else {
                w.remove_window();
            }
            s
        })
    });
    cx.spawn(async move |cx| {
        let result = opened.await;
        cx.update(|cx| {
            let queued = cx.remove_global::<Pending>().0;
            if let Err(e) = result {
                crate::report(format!("无法显示操作结果  {e}"), cx)
            } else if let Some(note) = queued {
                show(note, cx)
            }
        })
    })
    .detach();
}
impl Feedback {
    fn replace(&mut self, note: Note, w: &mut Window, cx: &mut Context<Self>) {
        self.note = note;
        self.stamp += 1;
        let stamp = self.stamp;
        let d = &cx.global::<Core>().desktop;
        let area = d.work_area();
        let scale = w.scale_factor();
        let width = ((if matches!(self.note, Note::Problem(..)) {
            560.
        } else {
            464.
        }) * scale)
            .round() as i32;
        let width = width.min(area.w);
        let height = ((if matches!(self.note, Note::Problem(..)) {
            98.
        } else {
            58.
        }) * scale)
            .round() as i32;
        let id = native_id(w);
        d.position(
            id,
            area.x + (area.w - width) / 2,
            area.y + area.h - height - (62. * scale) as i32,
            width as u32,
            height as u32,
        );
        d.above(id, true);
        let _ = d.outline(id, Some(&crate::launcher::shape(width, height)), 0);
        if matches!(self.note, Note::Finished(_)) {
            cx.spawn_in(w, async move |weak, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(1800))
                    .await;
                let _ = weak.update_in(cx, |s, w, _| {
                    if s.stamp == stamp {
                        w.remove_window()
                    }
                });
            })
            .detach()
        }
        cx.notify()
    }
}
impl Render for Feedback {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line = row()
            .size_full()
            .p(px(10.))
            .gap(px(9.))
            .bg(tone(WHITE))
            .text_color(tone(INK))
            .font_family(crate::ui::font(cx))
            .text_size(px(13.))
            .border_1()
            .rounded(px(13.))
            .border_color(tone(HAIR));
        match &self.note {
            Note::Working => line
                .child(icon("timer", TEAL, 18.))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .child(runner::status(cx).unwrap_or("正在处理…").to_owned()),
                )
                .child(
                    action("stop", "stop", "停止", false).on_click(|_, _, cx| runner::cancel(cx)),
                ),
            Note::Finished(msg) => line
                .child(icon("check", TEAL, 20.))
                .child(div().flex_1().min_w_0().truncate().child(msg.clone()))
                .child(action("close", "close", "", false).on_click(|_, w, _| w.remove_window())),
            Note::Problem(msg, job) => line
                .child(icon("help", 0xba493c, 20.))
                .child(
                    div()
                        .flex_col()
                        .flex()
                        .gap(px(4.))
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .child(muted(job.title()).truncate())
                        .child(div().text_color(tone(0xb74236)).child(msg.clone())),
                )
                .child(action("ok", "refresh", "重试", false).on_click(cx.listener(
                    |s, _, w, cx| {
                        if let Note::Problem(_, batch) =
                            std::mem::replace(&mut s.note, Note::Working)
                        {
                            w.remove_window();
                            cx.defer(move |cx| {
                                if let Err(e) = runner::start(*batch, cx) {
                                    crate::report(e.to_string(), cx)
                                }
                            })
                        }
                    },
                )))
                .child(action("close", "close", "", false).on_click(|_, w, _| w.remove_window())),
        }
    }
}
