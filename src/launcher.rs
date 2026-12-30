//! A small non-activating X11 palette. Hide the native window before
//! capturing pixels, even when a shortcut was used from another application.
use crate::{
    Capture, Command, Core,
    document::{Pos, Rect},
    prefs::{self, Prefs},
    ui::*,
};
use gpui::{prelude::*, *};
use serde::{Deserialize, Serialize};
use std::{fs, time::Duration};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
use x11rb::protocol::xproto::Rectangle;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Entry {
    Area,
    Clipboard,
    Movie,
    Last,
    Screen,
    Private,
    Undo,
    Toggle,
    Manager,
    History,
    Collage,
    Formula,
    Qr,
    PickColor,
    One,
    Two,
    Three,
    Four,
}
impl Entry {
    pub const ALL: [Self; 18] = [
        Self::Area,
        Self::Clipboard,
        Self::Movie,
        Self::Last,
        Self::Screen,
        Self::Private,
        Self::Undo,
        Self::Toggle,
        Self::Manager,
        Self::History,
        Self::Collage,
        Self::Formula,
        Self::Qr,
        Self::PickColor,
        Self::One,
        Self::Two,
        Self::Three,
        Self::Four,
    ];
    pub fn display(self) -> (&'static str, &'static str) {
        match self {
            Self::Area => ("capture", "截图"),
            Self::Clipboard => ("pin", "贴图"),
            Self::Movie => ("video", "录屏"),
            Self::Last => ("restore", "重截"),
            Self::Screen => ("desktop", "当前屏"),
            Self::Private => ("privacy", "私密"),
            Self::Undo => ("undo", "恢复"),
            Self::Toggle => ("eye", "显隐"),
            Self::Manager => ("layers", "管理"),
            Self::History => ("history", "历史"),
            Self::Collage => ("combine", "拼图"),
            Self::Formula => ("formula", "公式"),
            Self::Qr => ("qr", "二维码"),
            Self::PickColor => ("eyedropper", "取色"),
            Self::One => ("play", "动作1"),
            Self::Two => ("play", "动作2"),
            Self::Three => ("play", "动作3"),
            Self::Four => ("play", "动作4"),
        }
    }
    pub fn profile(self) -> Option<usize> {
        (self as usize)
            .checked_sub(Self::One as usize)
            .filter(|&n| n < crate::workflow::COUNT)
    }
    pub fn label(self, profiles: &crate::workflow::Profiles, cells: usize) -> String {
        let Some(i) = self.profile() else {
            return self.display().1.to_owned();
        };
        let name = profiles[i].name.trim();
        if name.is_empty() {
            return self.display().1.to_owned();
        }
        if name.width() <= cells {
            return name.to_owned();
        }
        let mut text = String::new();
        for part in name.graphemes(true) {
            if text.width() + part.width() + 1 > cells {
                break;
            }
            text.push_str(part)
        }
        text.push('…');
        text
    }
    fn command(self) -> Command {
        match self {
            Self::Area => Command::Capture,
            Self::Clipboard => Command::Pin(None),
            Self::Movie => Command::Record(crate::media::Request::studio()),
            Self::Last | Self::Screen | Self::Private => Command::Custom(Capture {
                repeat: self == Self::Last,
                screen: self == Self::Screen,
                private: self == Self::Private,
                ..Default::default()
            }),
            Self::Undo => Command::Restore,
            Self::Toggle => Command::Toggle,
            Self::Manager => Command::Library(true),
            Self::History => Command::Library(false),
            Self::Collage => Command::Collage(Vec::new()),
            Self::Formula => Command::Formula(None),
            Self::Qr => Command::Qr,
            Self::PickColor => Command::Custom(Capture::color_picker()),
            Self::One | Self::Two | Self::Three | Self::Four => {
                Command::Workflow(crate::workflow::Request::slot(self.profile().unwrap()))
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub compact: bool,
    pub entries: [Entry; 3],
}
impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            compact: false,
            entries: [Entry::Area, Entry::Clipboard, Entry::Movie],
        }
    }
}
impl Config {
    pub fn assign(&mut self, slot: usize, entry: Entry) {
        if let Some(prev) = self.entries.iter().position(|v| *v == entry) {
            self.entries.swap(slot, prev);
        } else {
            self.entries[slot] = entry
        }
    }
    fn width(self, profiles: &crate::workflow::Profiles) -> f32 {
        if self.compact {
            return 86.;
        }
        112. + self
            .entries
            .iter()
            .map(|k| {
                39. + if k.profile().is_some() {
                    k.label(profiles, 10).width() as f32 * 8.
                } else {
                    k.display().1.chars().count() as f32 * 13.
                }
            })
            .sum::<f32>()
    }
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum Action {
    Show,
    Hide,
    Toggle,
    Reset,
    Configure,
    Compact,
}
impl Action {
    pub fn parse(args: &[String]) -> anyhow::Result<Self> {
        anyhow::ensure!(args.len() <= 1, "悬浮条只接受一项操作");
        Ok(match args.first().map(String::as_str).unwrap_or("toggle") {
            "show" => Self::Show,
            "hide" => Self::Hide,
            "toggle" => Self::Toggle,
            "reset" => Self::Reset,
            "settings" => Self::Configure,
            "compact" => Self::Compact,
            _ => anyhow::bail!("请选择 show、hide、toggle、reset、compact 或 settings"),
        })
    }
}
pub fn run(action: Action, cx: &mut App) {
    if matches!(action, Action::Configure) {
        crate::settings::quick(cx);
        return;
    }
    if matches!(action, Action::Reset) {
        let _ = fs::remove_file(position_file());
        if let Some(handle) = crate::find_window::<Bar>(cx) {
            let _ = handle.update(cx, |s, _, _| s.place = None);
        }
    }
    if let Err(e) = prefs::update(cx, |options| {
        let cfg = &mut options.launcher;
        match action {
            Action::Show | Action::Reset => cfg.enabled = true,
            Action::Hide => cfg.enabled = false,
            Action::Toggle => cfg.enabled = !cfg.enabled,
            Action::Compact => {
                cfg.enabled = true;
                cfg.compact = !cfg.compact;
            }
            _ => {}
        }
    }) {
        crate::report(format!("无法应用悬浮条设置  {e}"), cx)
    } else if matches!(action, Action::Reset | Action::Show) {
        sync(cx)
    }
}
fn position_file() -> std::path::PathBuf {
    crate::config_dir().join("launcher-position.json")
}
fn clamp(area: Rect, (x, y): Pos, (w, h): Pos) -> Pos {
    (
        x.clamp(area.x, area.x + (area.w - w).max(0)),
        y.clamp(area.y, area.y + (area.h - h).max(0)),
    )
}
pub(crate) fn shape(w: i32, h: i32) -> Vec<Rectangle> {
    let r = (h as f64 * 0.28).min(13.).min(w as f64 / 2.);
    (0..h)
        .map(|y| {
            let d = (r - (y.min(h - 1 - y) as f64 + 0.5)).max(0.);
            let x = (r - (r * r - d * d).sqrt()).round() as i32;
            Rectangle {
                x: x as i16,
                y: y as i16,
                width: (w - x * 2).max(1) as u16,
                height: 1,
            }
        })
        .collect()
}
struct Opening;
impl Global for Opening {}
struct Bar {
    id: u32,
    place: Option<Pos>,
    size: Pos,
    drag: Option<Pos>,
    hidden: bool,
}
impl Bar {
    fn arrange(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let cfg = cx.global::<Prefs>().launcher;
        let d = &cx.global::<Core>().desktop;
        let s = w.scale_factor();
        self.size = (
            (cfg.width(&cx.global::<Prefs>().profiles) * s).round() as i32,
            (46. * s).round() as i32,
        );
        let area = d.work_area();
        let pos = clamp(
            area,
            self.place.unwrap_or((
                area.x + area.w - self.size.0 - (24. * s) as i32,
                area.y + area.h - self.size.1 - (42. * s) as i32,
            )),
            self.size,
        );
        self.place = Some(pos);
        d.position(
            self.id,
            pos.0,
            pos.1,
            self.size.0 as u32,
            self.size.1 as u32,
        );
        d.above(self.id, true);
        let _ = d.outline(self.id, Some(&shape(self.size.0, self.size.1)), 0);
        cx.notify();
    }
    fn move_bar(&mut self, _: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.track(cx);
    }
    fn track(&mut self, cx: &App) {
        let Some((x, y)) = self.drag else { return };
        let d = &cx.global::<Core>().desktop;
        let (mx, my) = d.pointer();
        let pos = clamp(d.work_area(), (mx - x, my - y), self.size);
        if self.place != Some(pos) {
            self.place = Some(pos);
            d.position(
                self.id,
                pos.0,
                pos.1,
                self.size.0 as u32,
                self.size.1 as u32,
            );
        }
    }
    fn finish(&mut self) {
        if self.drag.take().is_some()
            && let Some(pos) = self.place
            && let Ok(bytes) = serde_json::to_vec(&pos)
        {
            let _ = prefs::atomic_write(&position_file(), &bytes);
        }
    }
    fn suspend(&mut self, cx: &mut Context<Self>) -> bool {
        if self.hidden {
            return false;
        }
        self.finish();
        let desk = &cx.global::<Core>().desktop;
        if desk.visible(self.id, false).is_err() {
            return false;
        }
        self.hidden = true;
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                let done = weak.update(cx, |s, cx| {
                    if crate::editor::busy(cx) {
                        return false;
                    }
                    if cx.global::<Prefs>().launcher.enabled {
                        let desk = &cx.global::<Core>().desktop;
                        let _ = desk.visible(s.id, true);
                        desk.above(s.id, true);
                        s.hidden = false;
                        cx.notify();
                    }
                    true
                });
                if !matches!(done, Ok(false)) {
                    break;
                }
            }
        })
        .detach();
        true
    }
    fn dispatch(cmd: Command, cx: &mut App) {
        let _ = cx.global::<Core>().commands.try_send(cmd);
    }
}
pub fn suspend(cx: &mut App) -> bool {
    crate::find_window::<Bar>(cx)
        .is_some_and(|bar| bar.update(cx, |s, _, cx| s.suspend(cx)).unwrap_or(false))
}
pub fn sync(cx: &mut App) {
    let cfg = cx.global::<Prefs>().launcher;
    if let Some(bar) = crate::find_window::<Bar>(cx) {
        let _ = bar.update(cx, |s, w, cx| {
            if cfg.enabled {
                s.arrange(w, cx)
            } else {
                w.remove_window()
            }
        });
        return;
    }
    if !cfg.enabled || cx.has_global::<Opening>() {
        return;
    }
    cx.set_global(Opening);
    // A tray/CLI request can enable the bar mid-recording. Avoid even one
    // mapped frame of it while capturing, including during paused segments.
    if crate::editor::busy(cx) {
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                if cx.update(|cx| {
                    if crate::editor::busy(cx) && cx.global::<Prefs>().launcher.enabled {
                        return false;
                    }
                    cx.remove_global::<Opening>();
                    sync(cx);
                    true
                }) {
                    break;
                }
            }
        })
        .detach();
        return;
    }
    let mut opts = options(
        at(0., 0., cfg.width(&cx.global::<Prefs>().profiles), 46.),
        true,
    );
    opts.focus = false;
    let open = cx.open_window(opts, move |w, cx| {
        w.set_window_title("悬浮条 · NekoPix");
        let id = native_id(w);
        cx.new(|cx: &mut Context<Bar>| {
            let place = fs::read(position_file())
                .ok()
                .and_then(|s| serde_json::from_slice(&s).ok());
            let mut bar = Bar {
                id,
                place,
                size: (0, 0),
                drag: None,
                hidden: false,
            };
            bar.arrange(w, cx);
            bar
        })
    });
    cx.spawn(async move |cx| {
        let opened = open.await;
        cx.update(|cx| {
            cx.remove_global::<Opening>();
            if let Err(error) = opened {
                crate::report(format!("无法显示悬浮条  {error}"), cx);
                return;
            }
            sync(cx);
            if crate::editor::busy(cx) {
                suspend(cx);
            }
        })
    })
    .detach();
}
impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cfg = cx.global::<Prefs>().launcher;
        let grip = div()
            .id("grip")
            .w(px(17.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::OpenHand)
            .child(icon("grip", MUTED, 15.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if let Some((x, y)) = s.place {
                        let (mx, my) = cx.global::<Core>().desktop.pointer();
                        s.drag = Some((mx - x, my - y));
                    }
                    cx.stop_propagation();
                }),
            );
        let mut root = row()
            .size_full()
            .border_1()
            .rounded(px(13.))
            .bg(tone(WHITE))
            .border_color(tone(0xc7d3dd))
            .font_family(crate::ui::font(cx))
            .px(px(4.))
            .gap(px(2.))
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                Self::dispatch(Command::Launcher(Action::Compact), cx)
            })
            .child(grabbed_motion(cx.listener(Self::move_bar)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.track(cx);
                    s.finish()
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.track(cx);
                    s.finish()
                }),
            )
            .on_drop(crate::cards::files::dropped)
            .child(grip);
        for (i, entry) in cfg.entries.into_iter().enumerate() {
            if i > 0 && cfg.compact {
                break;
            }
            let glyph = entry.display().0;
            let text = entry.label(&cx.global::<Prefs>().profiles, 10);
            root = root.child(
                action(["ok", "second", "third"][i], glyph, "", false)
                    .when(!cfg.compact, |d| d.child(text))
                    .px(px(if cfg.compact { 5. } else { 8. }))
                    .on_click(move |_, _, cx| Self::dispatch(entry.command(), cx)),
            );
        }
        root = root.child(spacer());
        if !cfg.compact {
            root = root.child(sep()).child(
                action("settings", "settings", "", false)
                    .min_w(px(27.))
                    .px(px(4.))
                    .on_click(|_, _, cx| Self::dispatch(Command::Launcher(Action::Configure), cx)),
            );
        }
        let (glyph, op) = if cfg.compact {
            ("expand", Action::Compact)
        } else {
            ("hide", Action::Hide)
        };
        root.child(
            action("fold", glyph, "", false)
                .min_w(px(if cfg.compact { 20. } else { 27. }))
                .px(px(2.))
                .on_click(move |_, _, cx| Self::dispatch(Command::Launcher(op), cx)),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::{Config, Entry, Rect, clamp, shape};
    #[test]
    fn geometry_stays_on_work_area_and_handles_replug() {
        let area = Rect::new(12, 40, 800, 520);
        assert_eq!(clamp(area, (-52, 5000), (324, 46)), (12, 514));
        assert_eq!(clamp(area, (2000, 4), (900, 650)), (12, 40));
        let rows = shape(327, 46);
        assert_eq!(rows[0].width, rows[45].width);
        assert_eq!(rows[22].width, 327);
        assert!(rows[0].width < 327 && rows[0].x > 0)
    }
    #[test]
    fn profile_names_replace_slot_numbers_without_splitting_graphemes() {
        let mut p = crate::workflow::defaults();
        assert_eq!(Entry::One.label(&p, 8), "截图归档");
        p[0].name = "A\u{301}贴图并加入拼图".into();
        assert_eq!(Entry::One.label(&p, 6), "A\u{301}贴图…");
        assert_eq!(Entry::Movie.label(&p, 8), "录屏");
        assert_eq!(Entry::Four.profile(), Some(3));
    }
    #[test]
    fn assigning_an_existing_button_is_a_swap() {
        let mut c = Config::default();
        c.assign(1, Entry::Area);
        assert_eq!(c.entries, [Entry::Clipboard, Entry::Area, Entry::Movie]);
    }
    #[test]
    fn color_picker_command_matches_cli_and_survives_ipc() {
        let cmd = crate::parse(&["pick-color".into()]).unwrap().unwrap();
        let bytes = serde_json::to_vec(&cmd).unwrap();
        assert_eq!(
            bytes,
            serde_json::to_vec(&Entry::PickColor.command()).unwrap()
        );
        assert!(matches!(
            serde_json::from_slice(&bytes).unwrap(),
            super::Command::Custom(super::Capture {
                pick_color: true,
                pointer: Some(false),
                ..
            })
        ));
        assert!(crate::parse(&["pick-color".into(), "--cursor".into()]).is_err());
        assert_eq!(Entry::PickColor.profile(), None);
    }
}
