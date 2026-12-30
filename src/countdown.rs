//! A non-activating countdown lets the user open menus in another application.
//! Close the popup before reading any screen pixels, even on “capture now”.
use crate::{Capture, Core, ui::*};
use gpui::{prelude::*, *};
use std::time::{Duration, Instant};

pub struct Countdown {
    spec: Capture,
    deadline: Instant,
    finished: bool,
}
pub fn cancel(cx: &mut App) -> bool {
    if let Some(handle) = crate::find_window::<Countdown>(cx) {
        let _ = handle.update(cx, |view, win, cx| view.finish(false, win, cx));
        return true;
    }
    false
}
pub fn open(spec: Capture, cx: &mut App) {
    let area = cx.global::<Core>().desktop.work_area();
    let mut opts = options(at(0., 0., 286., 52.), true);
    opts.focus = false;
    let deadline = Instant::now() + Duration::from_secs(spec.delay.into());
    let opened = cx.open_window(opts, move |win, cx| {
        win.set_window_title("定时截图 · NekoPix");
        let id = native_id(win);
        let scale = win.scale_factor();
        let (width, height) = ((286. * scale).round() as i32, (52. * scale).round() as i32);
        let position = move |cx: &App| {
            cx.global::<Core>().desktop.position(
                id,
                area.x + (area.w - width - 18).max(0),
                area.y + 18,
                width as u32,
                height as u32,
            )
        };
        position(cx);
        win.on_next_frame(move |_, cx| position(cx));
        cx.new(|cx: &mut Context<Countdown>| {
            cx.on_release(|view, cx| {
                if !view.finished {
                    cx.global_mut::<Core>().screenshot_pending = false;
                }
            })
            .detach();
            cx.spawn_in(win, async move |weak, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(65))
                        .await;
                    let again = weak.update_in(cx, |view, win, cx| {
                        if view.finished {
                            return false;
                        }
                        if Instant::now() >= view.deadline {
                            view.finish(true, win, cx);
                            false
                        } else {
                            cx.notify();
                            true
                        }
                    });
                    if !matches!(again, Ok(true)) {
                        break;
                    }
                }
            })
            .detach();
            Countdown {
                spec,
                deadline,
                finished: false,
            }
        })
    });
    cx.spawn(async move |cx| {
        if let Err(e) = opened.await {
            cx.update(|cx| {
                cx.global_mut::<Core>().screenshot_pending = false;
                crate::report(format!("无法启动定时截图  {e}"), cx);
            });
        }
    })
    .detach()
}
impl Countdown {
    fn finish(&mut self, take: bool, win: &mut Window, cx: &mut Context<Self>) {
        if self.finished {
            return;
        }
        self.finished = true;
        win.remove_window();
        if take {
            crate::capture_after_hide(self.spec, true, cx)
        } else {
            cx.global_mut::<Core>().screenshot_pending = false
        }
    }
}
impl Render for Countdown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let left = self
            .deadline
            .saturating_duration_since(Instant::now())
            .as_secs_f32();
        surface(cx)
            .justify_center()
            .px(px(8.))
            .child(
                row()
                    .gap(px(6.))
                    .child(icon("timer", TEAL, 18.))
                    .child(format!("{:.0} 秒后截图", left.ceil()))
                    .child(spacer())
                    .child(
                        action("cancel", "", "取消", false)
                            .on_click(cx.listener(|s, _, w, cx| s.finish(false, w, cx))),
                    )
                    .child(
                        action("ok", "capture", "立即截", false)
                            .on_click(cx.listener(|s, _, w, cx| s.finish(true, w, cx))),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .h(px(3.))
                    .bg(tone(TEAL))
                    .w(relative((left / self.spec.delay as f32).clamp(0., 1.))),
            )
    }
}
