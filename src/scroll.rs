//! A small non-activating toolbar outside the selection. Capture work and
//! matching happen off the UI thread. Exactly one pass may be in flight.
mod preview;
mod review;
mod session;
use crate::{
    Core,
    document::{Document, Rect},
    prefs::Prefs,
    ui::*,
};
use anyhow::{Context as _, Result};
use gpui::{prelude::*, *};
use review::Review;
use session::{Config, Mode, Session};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub fn busy(cx: &App) -> bool {
    crate::find_window::<Bar>(cx).is_some()
}
#[derive(Clone, Copy, PartialEq)]
enum Command {
    Auto,
    Manual,
    Pause,
    Undo,
    Reset,
    Rewind,
    Ignore,
    Review,
    Done,
    Quit,
}
struct Bar {
    cfg: Config,
    bounds: Rect,
    private: bool,
    focus: FocusHandle,
    prior_focus: Option<u32>,
    state: Option<Session>,
    in_flight: bool,
    mode: Mode,
    stop: Arc<AtomicBool>,
    queued: Option<Command>,
    confirm: Option<(Command, Instant)>,
    miniature: Option<Arc<RenderImage>>,
    side: Option<preview::Side>,
    dims: Option<(u32, u32)>,
    can_undo: bool,
    message: String,
    review: Option<Review>,
    hover: HoverHint,
}

fn position(bounds: Rect, id: u32, cx: &App) {
    cx.global::<Core>()
        .desktop
        .position(id, bounds.x, bounds.y, bounds.w as u32, bounds.h as u32)
}

pub fn open(
    area: Rect,
    right: bool,
    scale: f32,
    private: bool,
    target: Option<u32>,
    cx: &mut App,
) -> Result<()> {
    let desk = &cx.global::<Core>().desktop;
    let layout = desk.layout();
    anyhow::ensure!(layout.covers(area), "选区包含显示器间的空白，请缩小范围");
    let bounds = layout
        .controls(area, scale, &[516., 448., 400.], 56.)
        .context("请在选区上方或下方留出 64 像素放置长截图工具")?;
    let side_bounds = preview::placement(&layout, area, bounds, scale);
    crate::launcher::suspend(cx);
    let mut opts = options(
        at(
            bounds.x as f32 / scale,
            bounds.y as f32 / scale,
            bounds.w as f32 / scale,
            56.,
        ),
        true,
    );
    opts.focus = false;
    let opened = cx.open_window(opts, move |win, cx| {
        win.set_window_title("采集 · NekoPix");
        let id = native_id(win);
        position(bounds, id, cx);
        win.on_next_frame(move |_, cx| position(bounds, id, cx));
        cx.new(|cx: &mut Context<Bar>| {
            cx.on_release(|s, cx| {
                s.stop.store(true, Ordering::Release);
                if let Some(side) = s.side.take() {
                    side.close(cx);
                }
                if let Some(i) = s.miniature.take() {
                    cx.drop_image(i, None);
                }
                if let Some(mut review) = s.review.take() {
                    review.clear(cx)
                }
            })
            .detach();
            cx.spawn_in(win, async move |weak, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(248))
                    .await;
                loop {
                    if weak.update_in(cx, |s, w, cx| s.poll(w, cx)).is_err() {
                        break;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(109))
                        .await;
                }
            })
            .detach();
            Bar {
                cfg: Config {
                    layout,
                    area,
                    right,
                    target,
                },
                bounds,
                private,
                focus: cx.focus_handle(),
                prior_focus: None,
                state: None,
                in_flight: false,
                mode: Mode::Manual,
                queued: None,
                confirm: None,
                stop: Arc::new(AtomicBool::new(false)),
                dims: None,
                can_undo: false,
                miniature: None,
                side: None,
                message: "准备长截图…".into(),
                review: None,
                hover: Default::default(),
            }
        })
    });
    cx.spawn(async move |cx| {
        let bar = match opened.await {
            Ok(handle) => handle,
            Err(e) => {
                cx.update(|cx| crate::report(format!("无法创建滚动工具条  {e}"), cx));
                return;
            }
        };
        if let Some(bounds) = side_bounds {
            let opened = cx.update(|cx| preview::open(bounds, scale, right, cx));
            if let Ok(window) = opened.await {
                cx.update(|cx| {
                    let mut side = Some(preview::Side { bounds, window });
                    let _ = bar.update(cx, |s, _, cx| {
                        if s.review.is_none()
                            && s.cfg.layout == cx.global::<Core>().desktop.layout()
                        {
                            s.side = side.take();
                            if let Some(state) = &s.state
                                && let Some(side) = &s.side
                            {
                                side.show(preview::Frame::new(&state.strip, bounds), cx);
                            }
                        }
                    });
                    if let Some(orphan) = side {
                        orphan.close(cx);
                    }
                });
            }
        }
    })
    .detach();
    Ok(())
}
impl Bar {
    fn poll(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.in_flight || self.review.is_some() {
            return;
        }
        if let Some((_, since)) = self.confirm
            && since.elapsed() >= Duration::from_secs(4)
        {
            self.confirm = None;
            self.message = "已暂停".into();
            cx.notify()
        }
        if self.mode == Mode::Paused {
            return;
        }
        self.in_flight = true;
        let mut state = self.state.take();
        let cfg = self.cfg.clone();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = stop.clone();
        let mode = self.mode;
        let side_bounds = self.side.as_ref().map(|s| s.bounds);
        cx.spawn_in(w, async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let session = if let Some(mut s) = state.take() {
                        s.mode = mode;
                        s.advance(&stop);
                        s
                    } else {
                        Session::begin(cfg)?
                    };
                    let frame = side_bounds
                        .filter(|_| session.changed)
                        .map(|bounds| preview::Frame::new(&session.strip, bounds));
                    anyhow::Ok((session, frame))
                })
                .await;
            let _ = weak.update_in(cx, |s, win, cx| {
                s.in_flight = false;
                match result {
                    Ok((session, frame)) => {
                        if session.layout_changed {
                            s.relocate(win, cx);
                        } else if let Some(side) = &s.side
                            && let Some(frame) = frame
                        {
                            side.show(frame, cx);
                        }
                        let refresh = session.changed
                            || s.message != session.message
                            || s.mode != session.mode;
                        s.mode = session.mode;
                        s.message = session.message.clone();
                        s.state = Some(session);
                        if refresh {
                            s.refresh_bar(win, cx)
                        }
                    }
                    Err(err) => {
                        s.relocate(win, cx);
                        s.mode = Mode::Paused;
                        s.message = err.to_string();
                        cx.notify()
                    }
                }
                if let Some(cmd) = s.queued.take() {
                    s.execute(cmd, win, cx)
                }
            });
        })
        .detach();
    }
    fn relocate(&mut self, w: &Window, cx: &mut App) {
        if let Some(side) = self.side.take() {
            side.close(cx);
        }
        let d = &cx.global::<Core>().desktop;
        let now = d.layout();
        if now.covers(self.bounds) {
            return;
        }
        let m = d.work_area();
        self.bounds.w = self.bounds.w.min(m.w);
        self.bounds.x = m.x + ((m.w - self.bounds.w) / 2).max(0);
        self.bounds.y = m.y + (m.h - self.bounds.h - 12).max(0);
        position(self.bounds, native_id(w), cx)
    }
    // User edits (undo, crop, rollback) bypass the capture worker.
    fn refresh(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(side) = &self.side
            && let Some(state) = &self.state
        {
            side.show(preview::Frame::new(&state.strip, side.bounds), cx);
        }
        self.refresh_bar(w, cx);
    }
    fn refresh_bar(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.state.as_ref() {
            self.dims = Some(state.strip.dimensions(state.strip.cuts.len()));
            self.can_undo = state.strip.can_rollback();
            if let Some(old) = self.miniature.replace(texture(state.miniature())) {
                let _ = w.drop_image(old);
            }
        }
        cx.notify()
    }
    fn request(&mut self, cmd: Command, w: &mut Window, cx: &mut Context<Self>) {
        self.hover.clear();
        if self.in_flight {
            if self.review.is_some() {
                return;
            }
            self.stop.store(true, Ordering::Release);
            self.queued = Some(cmd);
        } else {
            self.execute(cmd, w, cx)
        }
    }
    fn execute(&mut self, cmd: Command, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(cmd, Command::Reset | Command::Auto | Command::Manual)
            && cx.global::<Core>().desktop.layout() != self.cfg.layout
        {
            self.mode = Mode::Paused;
            self.message = "布局已改变，请保存后重新框选".into();
            self.relocate(w, cx);
            cx.notify();
            return;
        }
        cx.notify();
        self.mode = Mode::Paused;
        if let Some(s) = &mut self.state {
            s.reset_motion()
        }
        let confirmed = self
            .confirm
            .take()
            .is_some_and(|(last, t)| cmd == last && t.elapsed() < Duration::from_secs(4));
        if matches!(cmd, Command::Reset | Command::Quit) && !confirmed && self.state.is_some() {
            self.confirm = Some((cmd, Instant::now()));
            self.message = if cmd == Command::Quit {
                "再点关闭放弃长图"
            } else {
                "再次点击清空重截"
            }
            .into();
            return;
        }
        match cmd {
            Command::Auto => {
                self.mode = Mode::Arm(Instant::now());
                self.message = "将鼠标移进选区".into()
            }
            Command::Manual => {
                self.mode = Mode::Manual;
                self.message = "手动滚动".into();
            }
            Command::Pause => self.message = "已暂停，可手动接管".into(),
            Command::Rewind | Command::Ignore => {
                if let Some(session) = &mut self.state
                    && let Some((_, steps)) = session.strip.reverse.take()
                {
                    if cmd == Command::Rewind {
                        for _ in 0..steps {
                            session.strip.rollback();
                        }
                        session.gain = 0;
                        self.mode = Mode::Manual;
                        self.message = "已回退，可继续滚动".into();
                        self.refresh(w, cx);
                    } else {
                        self.message = "已保留，回到图示位置".into();
                    }
                }
            }
            Command::Undo => {
                if let Some(session) = &mut self.state
                    && session.strip.rollback()
                {
                    session.gain = 0;
                    self.message = "回到图示位置后继续".into();
                    self.refresh(w, cx);
                } else {
                    self.message = "没有更早的步骤".into()
                }
            }
            Command::Reset => {
                if let Some(side) = &self.side {
                    side.hide(cx);
                }
                if let Some(old) = self.miniature.take() {
                    let _ = w.drop_image(old);
                }
                self.can_undo = false;
                self.state = None;
                self.dims = None;
                self.mode = Mode::Manual;
                self.message = "正在重截…".into();
            }
            Command::Quit => w.remove_window(),
            Command::Done => {
                if let Some(session) = self.state.take() {
                    self.in_flight = true;
                    self.message = "正在整理长图…".into();
                    cx.spawn_in(w, async move |weak, cx| {
                        let mut doc = cx
                            .background_executor()
                            .spawn(async move { Document::new(session.strip.finish()) })
                            .await;
                        let _ = weak.update_in(cx, |s, w, cx| {
                            doc.meta.private = s.private;
                            cx.global_mut::<crate::history::History>().capture(
                                &doc.meta,
                                None,
                                Some(doc.flat()),
                            );
                            crate::pin::open(doc, None, cx);
                            w.remove_window()
                        });
                    })
                    .detach()
                }
            }
            Command::Review => {
                if self.state.is_some() {
                    self.review_open(w, cx)
                }
            }
        }
    }
    fn hint(
        title: &'static str,
        cx: &Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        cx.listener(move |s, over: &bool, _, cx| {
            HoverHint::set(s, |s| &mut s.hover, title, String::new(), *over, cx)
        })
    }
    fn button(
        &self,
        id: &'static str,
        glyph: &'static str,
        label: &'static str,
        cmd: Command,
        active: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        action(id, glyph, "", active)
            .size(px(34.))
            .px_0()
            .on_hover(Self::hint(label, cx))
            .on_click(cx.listener(move |s, _, w, cx| s.request(cmd, w, cx)))
    }
}
impl Render for Bar {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.review.is_some() {
            return self.review_ui(w, cx);
        }
        let width = f32::from(w.viewport_size().width);
        let direction = if self.cfg.right {
            "arrow-right"
        } else {
            "arrow-down"
        };
        let auto = self.mode.automatic();
        let paused = self.mode == Mode::Paused;
        let title = match self.dims {
            Some((x, y)) => format!("{x} × {y}"),
            None => "滚动截图".to_owned(),
        };
        let mut bar = row()
            .size_full()
            .bg(tone(WHITE))
            .border_1()
            .border_color(tone(HAIR))
            .px(px(9.))
            .gap(px(4.))
            .text_size(px(13.))
            .text_color(tone(INK))
            .font_family(crate::ui::font(cx));
        if width >= 500.
            && let Some(img_data) = &self.miniature
        {
            bar = bar.child(
                div()
                    .id("thumbnail")
                    .flex_none()
                    .w(px(58.))
                    .h(px(38.))
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(tone(HOVER))
                    .cursor_pointer()
                    .child(
                        img(img_data.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    )
                    .on_hover(Self::hint("预览和裁剪长图", cx))
                    .on_click(cx.listener(|s, _, w, cx| s.request(Command::Review, w, cx))),
            )
        }
        let hint = self.hover.state.as_ref().map(|&(title, _)| title);
        if let Some(session) = &self.state
            && let Some((amount, _)) = session.strip.reverse
        {
            let end = session.strip.height();
            return bar
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pl(px(6.))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .truncate()
                                .child(format!("回滚 {amount} px，移除末段？")),
                        )
                        .child(
                            muted(
                                hint.map(str::to_owned).unwrap_or_else(|| {
                                    format!("原图 {} – {} px", end - amount, end)
                                }),
                            )
                            .truncate(),
                        ),
                )
                .child(self.button("cancel", "close", "保留原图", Command::Ignore, false, cx))
                .child(self.button("ok", "undo", "回退并继续", Command::Rewind, false, cx));
        }
        let alert = self.confirm.is_some();

        bar.child(
            div()
                .flex_1()
                .min_w_0()
                .pl(px(6.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    row()
                        .gap(px(4.))
                        .child(icon(direction, TEAL, 15.))
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .when(self.private, |d| d.child(icon("privacy", TEAL, 14.))),
                )
                .child(
                    muted(if alert {
                        self.message.clone()
                    } else {
                        hint.unwrap_or(&self.message).to_owned()
                    })
                    .when(!alert && hint.is_some(), |d| d.text_color(tone(TEAL)))
                    .when(alert, |d| d.text_color(tone(0xb64135)))
                    .truncate(),
                ),
        )
        .child(sep())
        .child(self.button(
            "auto",
            if self.cfg.right {
                "horizontal-scroll"
            } else {
                "scroll"
            },
            if auto {
                "暂停自动滚动"
            } else {
                "自动滚动"
            },
            if auto { Command::Pause } else { Command::Auto },
            auto,
            cx,
        ))
        .child(if paused || auto {
            self.button("manual", "play", "手动滚动", Command::Manual, false, cx)
        } else {
            self.button("pause", "pause", "暂停采集", Command::Pause, false, cx)
        })
        .child(
            self.button("back", "undo", "回退一段", Command::Undo, false, cx)
                .opacity(if self.can_undo { 1. } else { 0.43 }),
        )
        .child(self.button(
            "restart",
            "refresh",
            "清空并重新截图",
            Command::Reset,
            self.confirm.is_some_and(|p| p.0 == Command::Reset),
            cx,
        ))
        .child(self.button("edit", "crop", "预览和裁剪长图", Command::Review, false, cx))
        .child(self.button("ok", "check", "完成并贴到桌面", Command::Done, false, cx))
        .child(self.button(
            "close",
            "close",
            "放弃长图",
            Command::Quit,
            self.confirm.is_some_and(|p| p.0 == Command::Quit),
            cx,
        ))
    }
}
