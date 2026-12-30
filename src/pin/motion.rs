use super::stream::{LAST, Reply, Request, Sample};
use super::*;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const SPEED: [f32; 7] = [0.25, 0.5, 0.75, 1., 1.5, 2., 4.];
pub(super) struct Movie {
    tx: Request,
    serial: u64,
    index: usize,
    target: Option<usize>,
    count: Option<usize>,
    ready: bool,
    playing: bool,
    speed: usize,
    delay: u32,
    deadline: Option<Instant>,
    timer: Option<Task<()>>,
}
impl Movie {
    fn stop(&mut self) {
        self.playing = false;
        self.timer = None;
        self.deadline = None;
        self.serial += 1;
        self.target = None;
    }
    fn seek(&mut self, index: usize) {
        self.serial += 1;
        self.target = Some(index);
        let _ = self.tx.0.force_send((self.serial, index));
    }
    fn next(&self, forward: bool) -> usize {
        let current = self.target.unwrap_or(self.index);
        if forward {
            if current == LAST || self.count == Some(current + 1) {
                0
            } else {
                current + 1
            }
        } else if current == 0 || current == LAST {
            self.count.map_or(LAST, |n| n - 1)
        } else {
            current - 1
        }
    }
    pub(super) fn active(&self) -> bool {
        self.playing && self.ready
    }
}
impl Pin {
    pub(super) fn init_movie(
        path: Option<PathBuf>,
        size: (u32, u32),
        win: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Movie> {
        let (tx, rx) = super::stream::start(path?, size)
            .map_err(|e| log::warn!("无法启动动图  {e}"))
            .ok()?;
        cx.spawn_in(win, async move |weak, cx| {
            while let Ok(answer) = rx.recv().await {
                let more = weak.update_in(cx, |s, w, cx| {
                    let Some(m) = &mut s.movie else { return false };
                    match answer {
                        Reply::Done(message) => {
                            s.movie = None;
                            if let Some(text) = message {
                                s.status = text;
                            }
                            cx.notify();
                            return false;
                        }
                        Reply::Frame {
                            serial,
                            frame,
                            count,
                        } => {
                            m.count = count.or(m.count);
                            if serial != m.serial && (serial != 0 || m.target.is_some()) {
                                return true;
                            }
                            m.ready = true;
                            m.target = None;
                            // A prepared frame may arrive early. Keep it off the
                            // canvas until the current frame's deadline. User
                            // steps cancel this timer immediately.
                            let left = m
                                .deadline
                                .take()
                                .map(|d| d.saturating_duration_since(Instant::now()))
                                .unwrap_or_default();
                            if !left.is_zero() && m.playing {
                                m.timer = Some(cx.spawn_in(w, async move |weak, cx| {
                                    cx.background_executor().timer(left).await;
                                    let _ = weak.update_in(cx, |s, w, cx| {
                                        if s.movie
                                            .as_ref()
                                            .is_some_and(|m| m.playing && m.serial == serial)
                                        {
                                            s.show_frame(frame, w, cx)
                                        }
                                    });
                                }));
                            } else {
                                s.show_frame(frame, w, cx)
                            }
                        }
                    }
                    true
                });
                if !matches!(more, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
        Some(Movie {
            tx,
            serial: 0,
            index: 0,
            target: None,
            count: None,
            ready: false,
            playing: true,
            speed: 3,
            delay: 100,
            deadline: None,
            timer: None,
        })
    }
    fn show_frame(&mut self, frame: Sample, win: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = &mut self.movie else { return };
        m.index = frame.index;
        m.delay = frame.delay;
        if m.playing && !self.hidden {
            let ms = (m.delay as f32 / SPEED[m.speed]).round().max(16.) as u64;
            m.deadline = Some(Instant::now() + Duration::from_millis(ms));
            m.seek(m.next(true));
        }
        let mut src = self.doc.clone();
        src.base = frame.image;
        src.marks = Default::default();
        let doc = if self.effects != Default::default() {
            let transformed = self.effects.apply(&src);
            self.baseline = Some(src);
            transformed
        } else {
            src
        };
        self.display(doc, win, cx);
    }
    pub(super) fn visibility_movie(&mut self, show: bool) {
        if let Some(m) = &mut self.movie
            && m.active()
        {
            m.stop();
            m.playing = true;
            if show {
                m.seek(m.next(true))
            }
        }
    }
    pub(super) fn freeze(&mut self) {
        if let Some(m) = &mut self.movie
            && m.playing
        {
            m.stop()
        }
    }
    pub(super) fn motion_key(&mut self, k: &Keystroke, cx: &mut Context<Self>) -> bool {
        if self.movie.is_none()
            || k.modifiers.control
            || k.modifiers.alt
            || k.modifiers.shift
            || self.reading.active()
        {
            return false;
        }
        self.motion_action(
            match k.key.as_str() {
                "enter" | "k" => "playback",
                "left" => "previous",
                "right" => "next",
                "up" => "faster",
                "down" => "slower",
                "home" => "begin",
                _ => return false,
            },
            cx,
        );
        true
    }
    fn motion_action(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(m) = &mut self.movie else { return };
        self.status.clear();
        match key {
            "playback" => {
                if m.playing {
                    m.stop()
                } else {
                    m.playing = true;
                    if m.ready {
                        m.seek(m.next(true))
                    }
                }
            }
            "previous" | "next" | "begin" => {
                let next = if key == "begin" {
                    0
                } else if m.playing {
                    if key == "next" {
                        m.index + 1
                    } else {
                        m.index.checked_sub(1).unwrap_or(LAST)
                    }
                } else {
                    m.next(key == "next")
                };
                m.stop();
                m.seek(next)
            }
            "rate" | "faster" | "slower" => {
                m.speed = match key {
                    "rate" => (m.speed + 1) % SPEED.len(),
                    "faster" => (m.speed + 1).min(SPEED.len() - 1),
                    _ => m.speed.saturating_sub(1),
                };
                if m.active() {
                    m.stop();
                    m.playing = true;
                    m.seek(m.next(true))
                }
            }
            _ => {}
        }
        cx.notify()
    }
    pub(super) fn player_bar(&self, sz: Size<Pixels>, cx: &Context<Self>) -> Div {
        let Some(m) = &self.movie else { return div() };
        let (width, height) = (f32::from(sz.width), f32::from(sz.height));
        let mut bar = panel()
            .absolute()
            .left(px(5.))
            .bottom(px(5.))
            .h(px(36.))
            .p(px(3.))
            .gap(px(2.))
            .occlude();
        if height < 78. {
            bar = bar.bottom_0().h(px(30.))
        }
        let btn = |id: &'static str, icon: &'static str| {
            action(id, icon, "", id == "playback")
                .h(px(28.))
                .min_w(px(28.))
                .w(px(28.))
                .px_0()
                .on_hover(Self::hint_for(id, cx))
                .on_click(cx.listener(move |s, _, _, cx| s.motion_action(id, cx)))
        };
        if width >= 112. {
            bar = bar.child(btn("previous", "prev-frame"))
        }
        bar = bar.child(btn("playback", if m.playing { "pause" } else { "play" }));
        if width >= 112. {
            bar = bar.child(btn("next", "next-frame"))
        }
        if width >= 170. {
            bar = bar.child(
                dynamic("rate", "", format!("{}×", SPEED[m.speed]), false)
                    .h(px(26.))
                    .min_w(px(48.))
                    .px(px(4.))
                    .on_hover(Self::hint_for("rate", cx))
                    .on_click(cx.listener(|s, _, _, cx| s.motion_action("rate", cx))),
            )
        }
        if width >= 253. {
            let time = m.count.map_or_else(
                || format!("第 {} 帧", m.index + 1),
                |n| format!("{} / {} 帧", m.index + 1, n),
            );
            bar = bar.child(muted(time).px(px(6.)).max_w(px(80.)).truncate())
        }
        if width >= 298. {
            bar = bar.child(sep()).child(
                action("save-frame", "save", "", false)
                    .min_w(px(28.))
                    .px(px(4.))
                    .h(px(27.))
                    .on_hover(Self::hint_for("save-frame", cx))
                    .on_click(cx.listener(|s, _, w, cx| s.run("save-as", w, cx))),
            );
        }
        bar
    }
}
