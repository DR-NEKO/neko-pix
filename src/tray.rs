//! A menu exported on the user's session bus. Desktop integration is
//! optional: the hotkeys, socket and launcher do not depend on this service.
use crate::{Capture, Command, media::Control};
use async_channel::Sender;
use ksni::{
    MenuItem, Tray,
    blocking::TrayMethods,
    menu::{StandardItem, SubMenu},
};
use std::sync::OnceLock;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Recording {
    Idle,
    Preparing,
    Live,
    Paused,
    Working,
}

static STATE: OnceLock<Sender<Recording>> = OnceLock::new();

/// Keep only the newest state. D-Bus calls never block the GPUI thread.
pub fn recording(state: Recording) {
    if let Some(sender) = STATE.get() {
        let _ = sender.force_send(state);
    }
}

struct Indicator {
    events: Sender<Command>,
    state: Recording,
}

impl Indicator {
    fn send(&self, command: Command) {
        let _ = self.events.try_send(command);
    }

    fn item(text: &str, command: Command) -> MenuItem<Self> {
        StandardItem {
            label: text.to_owned(),
            activate: Box::new(move |tray: &mut Self| tray.send(command.clone())),
            ..Default::default()
        }
        .into()
    }

    fn group(label: &str, submenu: Vec<MenuItem<Self>>) -> MenuItem<Self> {
        SubMenu {
            label: label.to_owned(),
            submenu,
            ..Default::default()
        }
        .into()
    }

    fn capture(label: &str, spec: Capture) -> MenuItem<Self> {
        // Let the compositor finish dismissing the popup before we read X11.
        // The drag gesture path also waits when the home window is hidden.
        Self::item(
            label,
            Command::Custom(Capture {
                gesture: true,
                ..spec
            }),
        )
    }

    fn recording_menu(&self) -> Vec<MenuItem<Self>> {
        let status = StandardItem {
            label: self.state.description().to_owned(),
            enabled: false,
            ..Default::default()
        };
        let mut menu = vec![status.into()];
        if self.state == Recording::Preparing {
            menu.push(Self::item("取消启动", Command::Control(Control::Discard)));
        }
        if let Some((label, control)) = self.state.toggle() {
            menu.extend([
                Self::item(label, Command::Control(control)),
                Self::item("停止录屏", Command::Control(Control::Stop)),
                MenuItem::Separator,
                Self::item("重新录制…", Command::Control(Control::Restart)),
                Self::item("放弃录屏…", Command::Control(Control::Discard)),
            ]);
        }
        menu
    }
}

impl Recording {
    fn description(self) -> &'static str {
        match self {
            Self::Idle => "截图、贴图与录屏",
            Self::Preparing => "准备录屏",
            Self::Live => "正在录屏",
            Self::Paused => "录屏已暂停",
            Self::Working => "正在处理录屏…",
        }
    }

    fn toggle(self) -> Option<(&'static str, Control)> {
        match self {
            Self::Live => Some(("暂停录屏", Control::Pause)),
            Self::Paused => Some(("继续录屏", Control::Resume)),
            _ => None,
        }
    }
}

// A theme can be missing the icon when running the standalone binary. On
// GNOME 42 a failed IconName lookup can also suppress the pixmap fallback.
fn pixmaps(logo: image::RgbaImage) -> Vec<ksni::Icon> {
    let logo = image::DynamicImage::ImageRgba8(logo);
    [22, 32, 64]
        .into_iter()
        .map(|n| {
            let small = logo
                .resize(n, n, image::imageops::FilterType::CatmullRom)
                .into_rgba8();
            let mut square = image::RgbaImage::new(n, n);
            image::imageops::replace(
                &mut square,
                &small,
                i64::from((n - small.width()) / 2),
                i64::from((n - small.height()) / 2),
            );
            let mut data = square.into_raw();
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel.rotate_right(1); // RGBA -> network-order ARGB
            }
            ksni::Icon {
                width: n as i32,
                height: n as i32,
                data,
            }
        })
        .collect()
}

impl Tray for Indicator {
    fn id(&self) -> String {
        "neko-pix".to_owned()
    }
    fn title(&self) -> String {
        "NekoPix".to_owned()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.title(),
            description: self.state.description().to_owned(),
            ..Default::default()
        }
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        static ICONS: OnceLock<Vec<ksni::Icon>> = OnceLock::new();
        ICONS.get_or_init(|| pixmaps(crate::ui::logo())).clone()
    }
    fn activate(&mut self, _: i32, _: i32) {
        if self.state == Recording::Idle {
            self.send(Command::Capture)
        } else if let Some((_, control)) = self.state.toggle() {
            self.send(Command::Control(control))
        }
    }
    fn secondary_activate(&mut self, _: i32, _: i32) {
        if self.state == Recording::Idle {
            self.send(Command::Pin(None))
        }
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        if self.state != Recording::Idle {
            return self.recording_menu();
        }
        // GNOME expands submenus inline. Keep the full menu (including an
        // expanded group) within the work area of common 720p displays.
        use MenuItem::Separator;
        vec![
            Self::capture("区域截图", Capture::default()),
            Self::item("贴剪贴板内容", Command::Pin(None)),
            Self::item("录屏选项", Command::Record(crate::media::Request::studio())),
            Self::capture("屏幕取色", Capture::color_picker()),
            Separator,
            Self::group(
                "更多截图",
                vec![
                    Self::capture(
                        "延时 3 秒截图",
                        Capture {
                            delay: 3,
                            ..Default::default()
                        },
                    ),
                    Self::capture(
                        "私密截图",
                        Capture {
                            private: true,
                            ..Default::default()
                        },
                    ),
                    Self::capture(
                        "重截上次选区",
                        Capture {
                            repeat: true,
                            ..Default::default()
                        },
                    ),
                    Self::capture(
                        "当前屏幕",
                        Capture {
                            screen: true,
                            ..Default::default()
                        },
                    ),
                ],
            ),
            Self::item("贴图管理", Command::Library(true)),
            Self::item("截图历史", Command::Library(false)),
            Self::group(
                "贴图操作",
                vec![
                    Self::item("恢复上张贴图", Command::Restore),
                    Self::item("公式贴图", Command::Formula(None)),
                    Self::item("隐藏或显示全部贴图", Command::Toggle),
                    Self::item("解除全部穿透", Command::Release),
                ],
            ),
            Self::group(
                "实用工具",
                vec![
                    Self::item("拼图", Command::Collage(vec![])),
                    Self::item("剪贴板文字转二维码", Command::Qr),
                    Self::item("组合动作", Command::Actions),
                    Self::item("找回录屏", Command::Recover),
                ],
            ),
            Separator,
            Self::item("显示主面板", Command::Show),
            Self::item(
                "显示或隐藏悬浮条",
                Command::Launcher(crate::launcher::Action::Toggle),
            ),
            Self::item("偏好设置", Command::Settings),
            Self::item("退出 NekoPix", Command::Quit),
        ]
    }
}

pub fn start(events: Sender<Command>) {
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
        return;
    }
    let (tx, rx) = async_channel::bounded(1);
    if STATE.set(tx).is_err() {
        return;
    }
    // The shell's panel may connect after us during login. ksni re-registers
    // on watcher changes, and leaves the rest of the app usable in its absence.
    std::thread::spawn(move || {
        let mut state = Recording::Idle;
        let tray = Indicator { events, state };
        let handle = match tray.assume_sni_available(true).spawn() {
            Ok(handle) => handle,
            Err(e) => return log::debug!("托盘服务不可用  {e}"),
        };
        while let Ok(next) = rx.recv_blocking() {
            if state != next {
                if handle.update(|tray| tray.state = next).is_none() {
                    break;
                }
                state = next;
            }
        }
    });
}
