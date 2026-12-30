//! The control strip stays entirely outside the captured area. With no room,
//! it unmaps before recording and returns only once the encoder has stopped.
mod cli;
mod controls;
mod review;
mod setup;
use crate::{
    Core,
    document::Rect,
    record::{self, Edit, Movie, Plan, Session},
    ui::*,
};
use anyhow::{Context as _, Result, ensure};
pub use cli::Request;
use gpui::{prelude::*, *};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Video,
    Setup,
    Down,
    Right,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Control {
    Pause,
    Resume,
    Toggle,
    Stop,
    Review,
    Restart,
    Discard,
    Quit,
}
#[derive(PartialEq, Eq)]
enum Phase {
    Checking,
    Count(Instant),
    Starting(Instant),
    Live,
    Paused,
    Working,
    Saved,
    Failed,
}
struct Opening;
impl Global for Opening {}
struct Bar {
    area: Rect,
    bounds: Rect,
    private: bool,
    invisible: bool,
    hide: bool,
    plan: Plan,
    phase: Phase,
    session: Option<Box<Session>>,
    hotkeys: Option<crate::xdesktop::Hotkeys>,
    fallback: bool,
    hover: HoverHint,
    message: String,
    confirm: Option<Control>,
    queued: Option<Control>,
    source: Option<PathBuf>,
    last: Option<PathBuf>,
    output: crate::export::Options,
    hardware_retry: bool,
    last_clock: u64,
}
fn active(cx: &App) -> bool {
    cx.has_global::<Opening>()
        || crate::find_window::<Bar>(cx)
            .and_then(|win| win.read(cx).ok())
            .is_some_and(|s| !matches!(s.phase, Phase::Saved | Phase::Failed))
}
pub fn busy(cx: &App) -> bool {
    crate::scroll::busy(cx) || active(cx)
}
fn place(area: Rect, layout: &crate::xdesktop::layout::Layout, scale: f32) -> Option<Rect> {
    layout.controls(area, scale, &[460.], 56.)
}

pub fn request(spec: Request, recover: bool, cx: &mut App) {
    if crate::editor::busy(cx) {
        return;
    }
    if let Some(win) = crate::find_window::<crate::home::Home>(cx) {
        let _ = win.update(cx, |_, w, _| w.remove_window());
    }
    let size = cx.global::<Core>().desktop.size();
    let area = spec.area.unwrap_or_else(|| Rect::new(0, 0, size.0, size.1));
    let scale = 1.0;
    let result = if spec.setup {
        setup::open(area, spec.private, spec.plan, recover, cx)
    } else {
        launch(area, scale, spec.private, spec.plan, cx)
    };
    if let Err(e) = result {
        crate::report(e.to_string(), cx)
    }
}
pub fn start(
    area: Rect,
    mode: Mode,
    scale: f32,
    private: bool,
    target: Option<u32>,
    cx: &mut App,
) -> Result<()> {
    ensure!(area.w >= 16 && area.h >= 16, "请框选至少 16 × 16 像素");
    ensure!(!busy(cx), "已有进行中的任务");
    match mode {
        Mode::Down | Mode::Right => {
            crate::scroll::open(area, mode == Mode::Right, scale, private, target, cx)
        }
        Mode::Setup => setup::open(area, private, Request::studio().plan, false, cx),
        Mode::Video => launch(area, scale, private, Plan::default(), cx),
    }
}
pub fn intercept(cmd: &crate::Command, cx: &mut App) -> bool {
    use crate::Command as C;
    if !active(cx) {
        return false;
    }
    let op = match cmd {
        C::Control(op) => *op,
        C::Quit => Control::Quit,
        C::Show | C::Record(_) => Control::Pause,
        C::Capture => Control::Toggle,
        C::Cancel => Control::Discard,
        C::Launcher(crate::launcher::Action::Configure) => return true,
        C::Launcher(_) | C::RemovedModel(_) | C::Background => return false,
        _ => return true,
    };
    if let Some(handle) = crate::find_window::<Bar>(cx) {
        let _ = handle.update(cx, |s, w, cx| s.command(op, w, cx));
    }
    true
}
fn position(bounds: Rect, id: u32, cx: &App) {
    cx.global::<Core>()
        .desktop
        .position(id, bounds.x, bounds.y, bounds.w as u32, bounds.h as u32);
}
fn bar_position(area: Rect, desktop: &crate::xdesktop::Desktop, scale: f32) -> (Rect, bool) {
    let placement = place(area, &desktop.layout(), scale);
    let hide = placement.is_none();
    let bounds = placement.unwrap_or_else(|| {
        let d = desktop.work_area();
        let width = ((460. * scale) as i32).min(d.w);
        let height = ((56. * scale) as i32).min(d.h);
        Rect::new(
            d.x + (d.w - width) / 2,
            d.y + d.h - height - (16. * scale) as i32,
            width,
            height,
        )
    });
    (bounds, hide)
}
fn launch(area: Rect, scale: f32, private: bool, mut plan: Plan, cx: &mut App) -> Result<()> {
    ensure!(!busy(cx), "已有进行中的任务");
    ensure!(area.w >= 16 && area.h >= 16, "请框选至少 16 × 16 像素");
    let desktop = &cx.global::<Core>().desktop;
    let size = desktop.size();
    record::check_area(area, size)?;
    plan.validate()?;
    // A private capture must not publish an unattended quick export.
    if private {
        plan.edit = true
    }
    let (bounds, _) = bar_position(area, desktop, scale);
    let output = cx
        .global::<crate::prefs::Prefs>()
        .for_action(crate::routes::Route::Movie);
    let commands = cx.global::<Core>().commands.clone();
    let hotkeys = crate::xdesktop::hotkeys(["f8".into(), "f9".into()], move |n| {
        let _ = commands.try_send(crate::Command::Control(if n == 0 {
            Control::Toggle
        } else {
            Control::Stop
        }));
    })
    .ok();
    let fallback = hotkeys.is_none();

    if let Some(old) = crate::find_window::<Bar>(cx) {
        let _ = old.update(cx, |_, w, _| w.remove_window());
    }
    crate::launcher::suspend(cx);
    crate::workflow::hide_feedback(cx);
    let mut opts = options(
        at(
            bounds.x as f32 / scale,
            bounds.y as f32 / scale,
            bounds.w as f32 / scale,
            bounds.h as f32 / scale,
        ),
        true,
    );
    opts.focus = false;
    cx.set_global(Opening);
    let opened = cx.open_window(opts, move |w, cx| {
        w.set_window_title("采集 · NekoPix");
        let id = native_id(w);
        let (bounds, hide) = bar_position(area, &cx.global::<Core>().desktop, w.scale_factor());
        if hide {
            plan.delay = plan.delay.max(3);
        }
        position(bounds, id, cx);
        w.on_next_frame(move |_, cx| position(bounds, id, cx));
        cx.new(|cx: &mut Context<Bar>| {
            use crate::tray::Recording;
            crate::tray::recording(Recording::Preparing);
            cx.observe_self(|s, _| {
                crate::tray::recording(match s.phase {
                    Phase::Checking | Phase::Count(_) | Phase::Starting(_) => Recording::Preparing,
                    Phase::Live => Recording::Live,
                    Phase::Paused => Recording::Paused,
                    Phase::Working => Recording::Working,
                    Phase::Saved | Phase::Failed => Recording::Idle,
                })
            })
            .detach();
            cx.on_release(|_, _| crate::tray::recording(Recording::Idle))
                .detach();
            let mut s = Bar {
                area,
                bounds,
                plan,
                private,
                hide,
                invisible: false,
                phase: Phase::Checking,
                session: None,
                hotkeys,
                fallback,
                hover: Default::default(),
                confirm: None,
                queued: None,
                message: "准备录屏…".into(),
                source: None,
                last: None,
                output,
                hardware_retry: false,
                last_clock: u64::MAX,
            };
            s.preflight(w, cx);
            cx.spawn_in(w, async move |weak, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(94))
                        .await;
                    if !matches!(weak.update_in(cx, |s, w, cx| s.tick(w, cx)), Ok(true)) {
                        break;
                    }
                }
            })
            .detach();
            s
        })
    });
    cx.spawn(async move |cx| {
        let result = opened.await;
        cx.update(|cx| {
            cx.remove_global::<Opening>();
            if let Err(e) = result {
                crate::report(format!("无法创建录屏控制条  {e}"), cx)
            }
        })
    })
    .detach();
    Ok(())
}
impl Bar {
    fn preflight(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let mut plan = self.plan.clone();
        let area = self.area;
        cx.spawn_in(w, async move |this, cx| {
            let checked = cx
                .background_executor()
                .spawn(async move {
                    record::runtime::check().context("媒体工具不完整，请打开录屏选项修复")?;
                    if plan.mic.is_some() || plan.system.is_some() || plan.camera.is_some() {
                        record::Devices::list().resolve(&mut plan)?;
                        record::runtime::check_inputs(&plan)?;
                    }
                    if plan.engine == record::Engine::Jetson {
                        ensure!(plan.use_hardware(area), "当前范围或设备不支持板载编码")
                    }
                    Ok::<_, anyhow::Error>(plan)
                })
                .await;
            let _ = this.update_in(cx, |s, w, cx| {
                if s.phase != Phase::Checking {
                    return;
                }
                match checked {
                    Ok(plan) => {
                        s.plan = plan;
                        s.countdown(cx)
                    }
                    Err(e) => s.fail(e, w, cx),
                }
            });
        })
        .detach()
    }
    fn countdown(&mut self, cx: &mut Context<Self>) {
        self.phase = Phase::Count(Instant::now() + Duration::from_secs(u64::from(self.plan.delay)));
        self.last_clock = u64::MAX;
        self.message = "准备中…".into();
        self.confirm = None;
        cx.notify();
    }
    fn show(&mut self, visible: bool, w: &mut Window, cx: &App) -> Result<()> {
        if self.invisible == visible {
            cx.global::<Core>().desktop.visible(native_id(w), visible)?;
            self.invisible = !visible;
            if visible {
                position(self.bounds, native_id(w), cx);
            }
        }
        Ok(())
    }
    fn fail(&mut self, e: anyhow::Error, w: &mut Window, cx: &mut Context<Self>) {
        let _ = self.show(true, w, cx);
        self.hotkeys = None;
        self.session.take();
        self.phase = Phase::Failed;
        self.message = format!("{e:#}");
        eprintln!("录屏  {}", self.message);
        cx.global_mut::<Core>().info = self.message.clone();
        cx.notify()
    }
    fn tick(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Err(e) = self.advance(w, cx) {
            self.fail(e, w, cx)
        }
        !matches!(self.phase, Phase::Saved | Phase::Failed)
    }
    fn advance(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        match self.phase {
            Phase::Count(end) => {
                let left = end
                    .saturating_duration_since(Instant::now())
                    .as_millis()
                    .div_ceil(1000) as u64;
                if self.last_clock != left {
                    self.last_clock = left;
                    let hints = if self.fallback {
                        "F8 / F9 占用 · 启动 NekoPix 暂停"
                    } else {
                        "F8 暂停   F9 停止"
                    };
                    self.message = format!("{left} 秒后开始　{hints}");
                    cx.notify()
                }
                if left == 0 {
                    self.show(!self.hide, w, cx)?;
                    self.phase = Phase::Starting(Instant::now() + Duration::from_millis(155));
                }
            }
            Phase::Starting(end) if Instant::now() >= end => {
                if let Some(s) = self.session.as_mut() {
                    s.resume()?;
                } else {
                    let result = Session::start(self.area, self.plan.clone(), self.private);
                    let session = if result.is_err()
                        && self.plan.engine == record::Engine::Auto
                        && self.plan.use_hardware(self.area)
                    {
                        self.hardware_retry = true;
                        self.plan.engine = record::Engine::Software;
                        Session::start(self.area, self.plan.clone(), self.private)?
                    } else {
                        result?
                    };
                    self.session = Some(Box::new(session));
                }
                self.phase = Phase::Live;
                self.last_clock = u64::MAX;
                self.summary(cx);
            }
            Phase::Live => {
                let Some(session) = self.session.as_mut() else {
                    return Ok(());
                };
                if let Err(e) = session.running() {
                    let retry = session.hardware()
                        && self.plan.engine == record::Engine::Auto
                        && !self.hardware_retry
                        && !session.has_data();
                    if !session.has_data() {
                        self.session.take().unwrap().discard();
                        if retry {
                            self.hardware_retry = true;
                            self.plan.engine = record::Engine::Software;
                            self.phase = Phase::Starting(Instant::now());
                            self.message = "板载编码不可用 · 切换到软件".into();
                            cx.notify();
                            return Ok(());
                        }
                    } else {
                        self.session.take();
                    }
                    return Err(e);
                }
                self.summary(cx);
            }
            _ => {}
        }
        Ok(())
    }
    fn summary(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session.as_ref() else {
            return;
        };
        let sec = s.elapsed().as_secs();
        if self.phase == Phase::Live && self.last_clock == sec {
            return;
        }
        self.last_clock = sec;
        let label = if self.phase == Phase::Paused {
            "已暂停"
        } else {
            self.plan.audio_label()
        };
        let hw = if s.hardware() {
            " · NV"
        } else if self.hardware_retry {
            " · CPU"
        } else {
            ""
        };
        self.message = format!("{:02}:{:02}  {label}{hw}", sec / 60, sec % 60);
        cx.notify();
    }
    fn command(&mut self, op: Control, w: &mut Window, cx: &mut Context<Self>) {
        self.hover.clear();
        use Control::*;
        if self.phase == Phase::Working {
            if matches!(op, Quit | Stop | Review | Resume | Toggle) {
                self.queued = Some(op);
            }
            return;
        }
        if op == Quit {
            if let Some(session) = self.session.take() {
                self.phase = Phase::Working;
                self.message = "保留录屏并退出…".into();
                cx.spawn(async move |_, cx| {
                    let _ = cx
                        .background_executor()
                        .spawn(async move {
                            let mut session = session;
                            session.pause()
                        })
                        .await;
                    cx.update(|cx| cx.quit());
                })
                .detach();
            } else {
                cx.quit()
            }
            return;
        }
        if matches!(
            self.phase,
            Phase::Starting(_) | Phase::Checking | Phase::Count(_)
        ) {
            if let Some(s) = self.session.as_ref() {
                self.phase = Phase::Paused;
                self.last_clock = s.elapsed().as_secs();
                let _ = self.show(true, w, cx);
                self.summary(cx);
            } else {
                w.remove_window();
            }
            return;
        }
        if matches!(op, Discard | Restart) && self.confirm == Some(op) {
            self.confirm = None;
            if let Some(s) = self.session.take() {
                s.discard();
            }
            if op == Discard {
                self.hotkeys = None;
                w.remove_window();
            } else {
                self.countdown(cx)
            }
            return;
        }
        if matches!(op, Resume | Toggle) && self.phase == Phase::Paused {
            self.confirm = None;
            if let Err(e) = self.show(!self.hide, w, cx) {
                self.fail(e, w, cx);
                return;
            }
            self.phase = Phase::Starting(Instant::now() + Duration::from_millis(190));
            self.message = "继续录制…".into();
            cx.notify();
            return;
        }
        if op == Resume && self.phase == Phase::Live {
            return;
        }
        if op == Pause && self.phase == Phase::Paused {
            return;
        }
        if !matches!(self.phase, Phase::Live | Phase::Paused) {
            return;
        }
        let Some(mut s) = self.session.take() else {
            return;
        };
        self.phase = Phase::Working;
        self.message = "正在封装…".into();
        self.confirm = None;
        cx.notify();
        if matches!(op, Stop | Review) {
            let review = self.plan.edit || op == Review;
            self.hotkeys = None;
            let output = self.output.clone();
            cx.spawn_in(w, async move |weak, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        let movie = Arc::new(s.finish()?);
                        let quick = (!review).then(|| {
                            Edit::original(movie.duration).export(
                                &movie,
                                &output,
                                Default::default(),
                            )
                        });
                        Ok::<_, anyhow::Error>((movie, quick))
                    })
                    .await;
                let _ = weak.update_in(cx, |bar, w, cx| {
                    let _ = bar.show(true, w, cx);
                    match result {
                        Err(e) => bar.fail(e, w, cx),
                        Ok((movie, Some(Ok(path)))) => {
                            movie.discard();
                            bar.saved(path, cx);
                        }
                        Ok((movie, result)) => {
                            let error = result
                                .and_then(|r| r.err())
                                .map(|e| format!("导出失败，源片已保留  {e}"));
                            review::open(movie, error, cx);
                            w.remove_window();
                        }
                    }
                    if bar.queued.take() == Some(Quit) {
                        cx.quit()
                    }
                });
            })
            .detach();
        } else {
            cx.spawn_in(w, async move |weak, cx| {
                let (s, result) = cx
                    .background_executor()
                    .spawn(async move {
                        let result = s.pause();
                        (s, result)
                    })
                    .await;
                let _ = weak.update_in(cx, |bar, w, cx| {
                    let _ = bar.show(true, w, cx);
                    match result {
                        Ok(()) => {
                            bar.session = Some(s);
                            bar.phase = Phase::Paused;
                            bar.summary(cx);
                            if matches!(op, Discard | Restart) {
                                bar.confirm = Some(op)
                            }
                        }
                        Err(e) => bar.fail(e, w, cx),
                    }
                    if let Some(next) = bar.queued.take() {
                        bar.command(next, w, cx);
                    }
                });
            })
            .detach();
        }
    }
    fn saved(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.message = format!(
            "已保存 {}",
            path.extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_uppercase()
        );
        cx.global_mut::<Core>().info = format!("已保存  {}", path.display());
        self.phase = Phase::Saved;
        self.source.get_or_insert_with(|| path.clone());
        self.last = Some(path);
        cx.notify()
    }
}
fn open_folder(path: PathBuf) {
    if let Ok(mut child) = std::process::Command::new("xdg-open").arg(path).spawn() {
        std::thread::spawn(move || child.wait());
    }
}
fn copy_file(path: &std::path::Path, cx: &mut App) -> Result<()> {
    ensure!(path.is_file(), "文件已移动或删除");
    cx.global_mut::<Core>().clip.set().file_list(&[path])?;
    cx.global_mut::<Core>().clipboard_version += 1;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::{Rect, place};
    #[test]
    fn controls_are_entirely_outside_sampled_area() {
        for area in [
            Rect::new(0, 0, 900, 640),
            Rect::new(0, 100, 1024, 668),
            Rect::new(490, 0, 500, 768),
        ] {
            let bar = place(
                area,
                &crate::xdesktop::layout::Layout::single(1024, 768),
                1.,
            )
            .unwrap();
            assert!(area.intersect(bar).is_none());
            assert_eq!(bar.intersect(Rect::new(0, 0, 1024, 768)), Some(bar))
        }
        assert!(
            place(
                Rect::new(0, 0, 1024, 768),
                &crate::xdesktop::layout::Layout::single(1024, 768),
                1.
            )
            .is_none()
        );
    }
}
