//! The recording studio never opens a microphone or a camera during setup.
//! An explicit start is required even after refreshing a missing device.
use super::*;
use record::{Corner, Devices, Draft, Engine, Source};
#[derive(PartialEq, Eq, Clone, Copy)]
enum Page {
    Capture,
    Camera,
    Hints,
    Drafts,
}
struct Studio {
    focus: FocusHandle,
    area: Rect,
    original: Rect,
    private: bool,
    plan: Plan,
    devices: Devices,
    drafts: Vec<Draft>,
    note: String,
    tool_error: Option<String>,
    loading: bool,
    checking: bool,
    listing: bool,
    open_first: bool,
    page: Page,
    confirm: Option<usize>,
    install: bool,
    hints: crate::xdesktop::hints::Support,
}
pub(super) fn open(
    area: Rect,
    private: bool,
    mut plan: Plan,
    recover: bool,
    cx: &mut App,
) -> Result<()> {
    if private {
        plan.edit = true
    }
    if let Some(studio) = crate::find_window::<Studio>(cx) {
        studio.update(cx, |s, w, cx| {
            s.area = area;
            s.original = area;
            s.private = private;
            s.plan = plan;
            s.page = if recover { Page::Drafts } else { Page::Capture };
            s.refresh(w, cx);
            w.activate_window();
            cx.notify()
        })?;
        return Ok(());
    }
    let opts = options(Bounds::centered(None, size(px(600.), px(535.)), cx), false);
    let opened = cx.open_window(opts, move |w, cx| {
        w.set_window_title("录屏工作台 · NekoPix");
        crate::ui::place(w, cx, 600., 535.);
        cx.new(|cx: &mut Context<Studio>| {
            let focus = cx.focus_handle();
            focus.focus(w, cx);
            float_while_active(w, cx);
            let mut studio = Studio {
                focus,
                area,
                original: area,
                private,
                plan,
                devices: Devices::default(),
                drafts: vec![],
                note: String::new(),
                tool_error: None,
                loading: false,
                checking: false,
                listing: false,
                open_first: false,
                confirm: None,
                install: false,
                hints: cx.global::<Core>().desktop.hint_support(),
                page: if recover { Page::Drafts } else { Page::Capture },
            };
            studio.refresh(w, cx);
            studio
        })
    });
    cx.spawn(async move |cx| {
        if let Err(e) = opened.await {
            cx.update(|cx| crate::report(format!("无法打开录屏工作台  {e}"), cx))
        }
    })
    .detach();
    Ok(())
}
fn line(glyph: &'static str, label: &'static str) -> Div {
    row().flex_none().w_full().gap(px(6.)).h(px(40.)).child(
        row()
            .gap(px(8.))
            .w(px(108.))
            .flex_none()
            .child(icon(glyph, MUTED, 17.))
            .child(label),
    )
}
fn toggle(state: bool) -> Div {
    row()
        .w(px(32.))
        .h(px(18.))
        .px(px(3.))
        .rounded_full()
        .flex_none()
        .when(state, |d| d.justify_end())
        .bg(tone(if state { 0x08796c } else { 0xb1bfc9 }))
        .child(div().size(px(12.)).rounded_full().bg(rgb(WHITE)))
}
impl Studio {
    fn refresh(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.listing {
            return;
        }
        self.confirm = None;
        self.install = false;
        self.open_first = false;
        self.note.clear();
        self.listing = true;
        // Drafts are local. Do not make opening one wait on audio daemons,
        // GStreamer plugin discovery or the capture capability checks.
        cx.spawn_in(w, async move |weak, cx| {
            let drafts = cx
                .background_executor()
                .spawn(async { Draft::list() })
                .await;
            let _ = weak.update_in(cx, |s, w, cx| {
                s.listing = false;
                match drafts {
                    Ok(d) => s.drafts = d,
                    Err(e) => {
                        s.drafts.clear();
                        s.note = format!("无法读取录屏草稿  {e}")
                    }
                }
                if std::mem::take(&mut s.open_first)
                    && s.page == Page::Drafts
                    && !s.drafts.is_empty()
                {
                    s.recover(0, w, cx)
                }
                cx.notify()
            });
        })
        .detach();
        if !self.checking {
            self.checking = true;
            cx.spawn(async move |weak, cx| {
                let (devices, check) = cx
                    .background_executor()
                    .spawn(async { (Devices::list(), record::runtime::check()) })
                    .await;
                let _ = weak.update(cx, |s, cx| {
                    s.checking = false;
                    s.devices = devices;
                    s.tool_error = check.err().map(|e| e.to_string());
                    cx.notify()
                });
            })
            .detach();
        }
        cx.notify()
    }
    fn install(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.checking {
            return;
        }
        if !self.install {
            self.install = true;
            self.note = "从 Ubuntu 源下载 FFmpeg 至用户目录，不修改系统。".into();
            cx.notify();
            return;
        }
        self.install = false;
        self.loading = true;
        self.note = "正在准备独立媒体工具…".into();
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async { record::runtime::install() })
                .await;
            let _ = weak.update(cx, |s, cx| {
                s.loading = false;
                match result {
                    Ok(message) => {
                        s.tool_error = None;
                        s.note = message
                    }
                    Err(e) => {
                        s.tool_error = Some(e.to_string());
                        s.note.clear();
                    }
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn start(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.checking || self.tool_error.is_some() {
            return;
        }
        let mut plan = self.plan.clone();
        let result = self
            .devices
            .resolve(&mut plan)
            .and_then(|()| launch(self.area, w.scale_factor(), self.private, plan, cx));
        match result {
            Ok(()) => w.remove_window(),
            Err(e) => {
                self.note = e.to_string();
                cx.notify()
            }
        }
    }
    fn recover(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.listing {
            return;
        }
        let Some(d) = self.drafts.get(index).cloned() else {
            return;
        };
        self.loading = true;
        self.note = "正在核验和整合录制片段…".into();
        self.confirm = None;
        cx.notify();
        cx.spawn_in(w, async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { d.recover() })
                .await;
            let _ = weak.update_in(cx, |s, w, cx| {
                s.loading = false;
                match result {
                    Ok(movie) => {
                        review::open(Arc::new(movie), None, cx);
                        w.remove_window();
                    }
                    Err(e) => {
                        s.note = e.to_string();
                        cx.notify()
                    }
                }
            });
        })
        .detach();
    }
    fn devices(&self, index: usize) -> (&[Source], &Option<String>, &'static str, &'static str) {
        match index {
            0 => (
                &self.devices.system,
                &self.plan.system,
                "speaker",
                "系统声音",
            ),
            1 => (&self.devices.mic, &self.plan.mic, "mic", "麦克风"),
            _ => (&self.devices.cameras, &self.plan.camera, "video", "摄像头"),
        }
    }
    fn choose(&mut self, index: usize, next: bool, cx: &mut Context<Self>) {
        let (group, selected, _, name) = self.devices(index);
        let item = selected
            .as_ref()
            .and_then(|id| group.iter().position(|s| s.id == *id));
        let wanted = if selected.is_some() && !next {
            None
        } else if group.is_empty() {
            self.note = format!("未检测到{name}，请检查设备和权限后刷新");
            cx.notify();
            return;
        } else {
            let i = item.map_or(0, |i| (i + 1) % group.len());
            Some(group[i].id.clone())
        };
        match index {
            0 => self.plan.system = wanted,
            1 => self.plan.mic = wanted,
            _ => self.plan.camera = wanted,
        }
        self.note.clear();
        cx.notify()
    }
    fn device(&self, index: usize, cx: &Context<Self>) -> Div {
        let (group, selected, glyph, name) = self.devices(index);
        let label = if group.is_empty() {
            "未找到设备".to_owned()
        } else if let Some(id) = selected {
            group
                .iter()
                .find(|s| id.is_empty() || s.id == *id)
                .map_or("请重新选择".into(), |s| s.label.clone())
        } else {
            "关闭".into()
        };
        let enabled = selected.is_some();
        line(glyph, name)
            .child(
                row()
                    .id(("device", index))
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .gap(px(12.))
                    .cursor_pointer()
                    .child(toggle(enabled))
                    .child(
                        div()
                            .truncate()
                            .flex_1()
                            .text_color(tone(if enabled { INK } else { MUTED }))
                            .child(label),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| s.choose(index, false, cx))),
            )
            .when(group.len() > 1, |d| {
                d.child(
                    dynamic(("next", index), "refresh", "切换设备", false)
                        .on_click(cx.listener(move |s, _, _, cx| s.choose(index, true, cx))),
                )
            })
    }
    fn main_panel(&self, cx: &Context<Self>) -> Div {
        let (width, height) = cx.global::<Core>().desktop.size();
        let screen = Rect::new(0, 0, width, height);
        let area = self.area;
        let cursor = self.plan.cursor;
        let mut fps = line("play", "帧率");
        for n in [12, 24, 30, 60] {
            fps = fps.child(
                dynamic(
                    ("fps", n as usize),
                    "",
                    format!("{n} fps"),
                    self.plan.fps == n,
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.plan.fps = n;
                    cx.notify()
                })),
            )
        }
        let mut delay = line("timer", "倒计时");
        for (n, name) in [(0, "无"), (3, "3 秒"), (5, "5 秒"), (10, "10 秒")] {
            delay = delay.child(
                dynamic(("delay", n as usize), "", name, self.plan.delay == n).on_click(
                    cx.listener(move |s, _, _, cx| {
                        s.plan.delay = n;
                        cx.notify()
                    }),
                ),
            )
        }
        let mut engine = line("layers", "视频编码");
        let hw = self.plan.use_hardware(area);
        for (index, (kind, label)) in [
            (Engine::Auto, if hw { "自动 · NV" } else { "自动" }),
            (Engine::Software, "CPU"),
            (Engine::Jetson, "Jetson 硬编"),
        ]
        .into_iter()
        .enumerate()
        {
            if kind == Engine::Jetson && !record::jetson() {
                continue;
            }
            engine = engine.child(
                dynamic(("engine", index), "", label, self.plan.engine == kind).on_click(
                    cx.listener(move |s, _, _, cx| {
                        let mut check = s.plan.clone();
                        check.engine = kind;
                        if kind == Engine::Jetson && !check.use_hardware(s.area) {
                            s.note = "板载编码需偶数宽高、至少 160 × 128 且关闭摄像头".into()
                        } else {
                            s.plan.engine = kind;
                            s.note.clear()
                        }
                        cx.notify()
                    }),
                ),
            )
        }
        let range = row()
            .flex_none()
            .h(px(58.))
            .px(px(14.))
            .gap(px(10.))
            .rounded(px(10.))
            .bg(tone(GREEN))
            .child(icon("capture", TEAL, 21.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                        "{}    {} × {} px",
                        if area == screen {
                            "整个桌面"
                        } else {
                            "固定选区"
                        },
                        area.w,
                        area.h
                    )))
                    .child(muted("录制实时桌面，其他窗口遮挡也会入镜").truncate()),
            )
            .when(self.original != screen, |d| {
                d.child(
                    chip(
                        "area",
                        "",
                        if area == screen {
                            "原选区"
                        } else {
                            "全屏"
                        },
                        false,
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.area = if s.area == screen { s.original } else { screen };
                        cx.notify()
                    })),
                )
            })
            .child(
                chip("reselect", "cursor", "重新框选", false).on_click(cx.listener(
                    |s, _, w, cx| {
                        w.remove_window();
                        crate::editor::record_area(
                            Request {
                                area: Some(s.area),
                                private: s.private,
                                plan: s.plan.clone(),
                                setup: true,
                            },
                            cx,
                        );
                    },
                )),
            );
        let cursor_button = row()
            .id("cursor")
            .gap(px(6.))
            .cursor_pointer()
            .child(toggle(cursor))
            .child("光标")
            .on_click(cx.listener(|s, _, _, cx| {
                s.plan.cursor = !s.plan.cursor;
                cx.notify()
            }));
        let settings = flat()
            .flex_none()
            .px(px(14.))
            .py(px(5.))
            .child(fps)
            .child(delay.child(spacer()).child(cursor_button))
            .child(engine)
            .child(div().h(px(1.)).bg(tone(HAIR)).my(px(5.)))
            .child(self.device(0, cx))
            .child(self.device(1, cx))
            .child(
                line("save", "录制结束")
                    .child(
                        dynamic("edit-yes", "cut", "回放剪辑", self.plan.edit).on_click(
                            cx.listener(|s, _, _, cx| {
                                s.plan.edit = true;
                                cx.notify()
                            }),
                        ),
                    )
                    .child(
                        dynamic("edit-no", "download", "直接保存 MP4", !self.plan.edit).on_click(
                            cx.listener(|s, _, _, cx| {
                                if s.private {
                                    s.note = "私密录制请在回放中手动导出".into();
                                } else {
                                    s.plan.edit = false;
                                }
                                cx.notify()
                            }),
                        ),
                    ),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(range)
            .child(settings)
    }
    fn input_hints(&self, cx: &Context<Self>) -> Div {
        let mut preview = row()
            .h(px(106.))
            .flex_none()
            .px(px(22.))
            .gap(px(15.))
            .rounded(px(12.))
            .bg(rgb(0x152939))
            .text_color(rgb(0xdce7ef));
        for (name, color) in [
            ("左键", 0x24e6b9),
            ("中键", 0xffbe32),
            ("右键", 0xff5b77),
            ("滚轮", 0x66b0ff),
        ] {
            preview = preview.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .size(px(30.))
                            .rounded_full()
                            .border_2()
                            .border_color(rgb(color))
                            .flex()
                            .justify_center()
                            .items_center()
                            .child(icon(
                                if name == "滚轮" { "move" } else { "cursor" },
                                WHITE,
                                16.,
                            )),
                    )
                    .child(name)
                    .opacity(if self.plan.clicks { 1. } else { 0.56 }),
            );
        }
        preview = preview
            .child(spacer())
            .child(div().w(px(1.)).h(px(56.)).bg(rgb(0x3c5364)))
            .child(spacer())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .opacity(if self.plan.modifiers { 1. } else { 0.56 })
                    .child(
                        row()
                            .h(px(34.))
                            .rounded(px(8.))
                            .border_b_2()
                            .border_color(rgb(0x29d7b1))
                            .bg(rgb(0x0f2333))
                            .px(px(16.))
                            .text_size(px(16.))
                            .child("Ctrl  +  Shift"),
                    )
                    .child("组合键示例"),
            )
            .child(spacer());
        let mut controls = flat().px(px(16.)).py(px(4.));
        for (i, (id, glyph, name, explain, on, enabled)) in [
            (
                "clicks",
                "cursor",
                "点击波纹",
                "点击和滚轮用不同颜色标出，不拦截操作。",
                self.plan.clicks,
                self.hints.clicks,
            ),
            (
                "mods",
                "keyboard",
                "修饰键组合",
                "只显示 Ctrl、Alt、Shift 和 Super，忽略正文按键。",
                self.plan.modifiers,
                self.hints.modifiers && self.area.w >= 272 && self.area.h >= 58,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if i > 0 {
                controls = controls.child(div().h(px(1.)).bg(tone(HAIR)))
            }
            let hint = if !enabled && i == 1 && self.hints.modifiers {
                "需要至少 272 × 58 像素，请扩大选区。"
            } else if !enabled {
                "当前显示环境不支持此提示。"
            } else {
                explain
            };
            controls = controls.child(
                row()
                    .id(id)
                    .h(px(69.))
                    .gap(px(12.))
                    .child(icon(glyph, if enabled { TEAL } else { MUTED }, 19.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(name)
                            .child(muted(hint)),
                    )
                    .child(spacer())
                    .child(toggle(on))
                    .when(!enabled && !on, |d| d.opacity(0.6))
                    .when(enabled || on, |d| {
                        d.cursor_pointer().on_click(cx.listener(move |s, _, _, cx| {
                            if i == 0 {
                                s.plan.clicks = !s.plan.clicks;
                            } else {
                                s.plan.modifiers = !s.plan.modifiers;
                            }
                            s.note.clear();
                            cx.notify();
                        }))
                    }),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(preview)
            .child(controls)
            .child(
                row()
                    .gap(px(8.))
                    .px(px(6.))
                    .child(icon("privacy", TEAL, 16.))
                    .child(muted("仅本次录制生效。指针离开录制范围后隐藏组合键。")),
            )
    }
    fn camera(&self, cx: &Context<Self>) -> Div {
        let mut corners = line("move", "放置位置");
        for (i, corner) in [
            Corner::TopLeft,
            Corner::TopRight,
            Corner::BottomLeft,
            Corner::BottomRight,
        ]
        .into_iter()
        .enumerate()
        {
            corners = corners.child(
                dynamic(
                    ("corner", i),
                    "",
                    corner.label(),
                    self.plan.corner == corner,
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.plan.corner = corner;
                    cx.notify()
                })),
            );
        }
        let mut sizes = line("size", "画中画尺寸");
        for v in [16, 22, 30, 40] {
            sizes = sizes.child(
                dynamic(
                    ("cam", v as usize),
                    "",
                    format!("{v}%"),
                    self.plan.camera_size == v,
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.plan.camera_size = v;
                    cx.notify()
                })),
            )
        }
        let mut shape = line("ellipse", "画面样式");
        for (index, flag) in [true, false].into_iter().enumerate() {
            shape = shape.child(
                dynamic(
                    ("round", index),
                    if flag { "ellipse" } else { "rect" },
                    if flag { "圆形" } else { "矩形" },
                    flag == self.plan.round,
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.plan.round = flag;
                    cx.notify()
                })),
            );
        }
        shape = shape.child(spacer()).child(
            row()
                .id("mirror")
                .gap(px(7.))
                .cursor_pointer()
                .child(toggle(self.plan.mirror))
                .child("水平镜像")
                .on_click(cx.listener(|s, _, _, cx| {
                    s.plan.mirror = !s.plan.mirror;
                    cx.notify()
                })),
        );
        let (x, y, w, h) = self.plan.picture(Rect::new(0, 0, 222, 125));
        let sample = div()
            .relative()
            .w(px(222.))
            .h(px(125.))
            .rounded(px(9.))
            .overflow_hidden()
            .bg(rgb(0x183844))
            .child(
                div()
                    .absolute()
                    .top(px(18.))
                    .left(px(18.))
                    .w(px(93.))
                    .h(px(8.))
                    .rounded_full()
                    .bg(rgb(0x397068)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(35.))
                    .left(px(18.))
                    .w(px(152.))
                    .h(px(6.))
                    .rounded_full()
                    .bg(rgb(0x2a505d)),
            )
            .child(
                row()
                    .absolute()
                    .left(px(x as f32))
                    .top(px(y as f32))
                    .w(px(w as f32))
                    .h(px(h as f32))
                    .justify_center()
                    .bg(rgb(0x078876))
                    .when(self.plan.round, |d| d.rounded_full())
                    .child(icon("video", WHITE, 14.)),
            );
        flat()
            .px(px(16.))
            .py(px(10.))
            .child(self.device(2, cx))
            .child(corners)
            .child(sizes)
            .child(shape)
            .child(
                row().gap(px(18.)).py(px(9.)).child(sample).child(
                    div()
                        .flex_1()
                        .child(heading("eye", "位置示意"))
                        .child(muted("仅在开始后打开摄像头。"))
                        .child(muted("画中画录制使用 CPU 编码。"))
                        .child(muted("权限不足时可关闭后继续。")),
                ),
            )
    }
    fn list(&self, cx: &Context<Self>) -> Div {
        let mut panel = flat().flex_none().px(px(12.)).py(px(5.));
        if self.listing {
            return panel
                .h(px(250.))
                .justify_center()
                .items_center()
                .child(muted("正在读取本地录屏…"));
        }
        if self.drafts.is_empty() {
            return panel
                .h(px(250.))
                .justify_center()
                .items_center()
                .gap(px(10.))
                .child(icon("history", TEAL, 28.))
                .child("暂无待处理录屏")
                .child(muted("未导出、异常中断或主动保留的录屏会出现在这里"));
        }
        for (i, draft) in self.drafts.iter().enumerate() {
            let info = &draft.meta;
            let when = crate::export::Stamp::at(Duration::from_millis(info.stamp));
            let label = format!(
                "{:04}-{:02}-{:02}   {:02}:{:02}:{:02}",
                when.date / 10000,
                (when.date / 100) % 100,
                when.date % 100,
                when.time / 10000,
                when.time / 100 % 100,
                when.time % 100
            );
            let confirm = self.confirm == Some(i);
            panel = panel.child(
                row()
                    .h(px(65.))
                    .flex_none()
                    .gap(px(9.))
                    .px(px(5.))
                    .border_b_1()
                    .border_color(tone(HAIR))
                    .child(icon("video", TEAL, 21.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                            .child(muted(format!(
                                "{} × {}  ·  {} fps  ·  {} 音轨  ·  {:.1} MiB",
                                info.width,
                                info.height,
                                info.fps,
                                info.tracks(),
                                draft.bytes as f64 / 1048576.
                            ))),
                    )
                    .child(
                        dynamic(
                            ("draft", i),
                            if confirm { "close" } else { "cut" },
                            if confirm { "取消" } else { "继续剪辑" },
                            !confirm,
                        )
                        .on_click(cx.listener(move |s, _, w, cx| {
                            if confirm {
                                s.confirm = None;
                                cx.notify()
                            } else {
                                s.recover(i, w, cx)
                            }
                        })),
                    )
                    .child(
                        dynamic(
                            ("del", i),
                            "trash",
                            if confirm { "确认删除" } else { "" },
                            false,
                        )
                        .when(confirm, |d| d.text_color(tone(0xbc4141)))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if s.loading || s.listing {
                                return;
                            }
                            if s.confirm == Some(i) {
                                if let Some(d) = s.drafts.get(i) {
                                    match d.remove() {
                                        Ok(()) => {
                                            s.drafts.remove(i);
                                            s.note = "已删除录屏草稿".into()
                                        }
                                        Err(e) => s.note = e.to_string(),
                                    }
                                }
                                s.confirm = None;
                            } else {
                                s.confirm = Some(i)
                            }
                            cx.notify()
                        })),
                    ),
            );
        }
        panel
    }
}
impl Render for Studio {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut nav = row().h(px(48.)).flex_none().px(px(16.)).gap(px(6.));
        for (i, (page, glyph, label)) in [
            (Page::Capture, "video", "录制"),
            (Page::Camera, "rect", "摄像头"),
            (Page::Drafts, "history", "待处理"),
            (Page::Hints, "keyboard", "键鼠提示"),
        ]
        .into_iter()
        .enumerate()
        {
            let text = if page == Page::Drafts && !self.drafts.is_empty() {
                format!("待处理  {}", self.drafts.len())
            } else if page == Page::Hints && (self.plan.clicks || self.plan.modifiers) {
                "键鼠提示 · 开".into()
            } else if page == Page::Camera && self.plan.camera.is_some() {
                "摄像头 · 开".into()
            } else {
                label.into()
            };
            nav = nav.child(
                dynamic(("tab", i), glyph, text, self.page == page).on_click(cx.listener(
                    move |s, _, _, cx| {
                        s.page = page;
                        s.open_first = false;
                        s.note.clear();
                        s.confirm = None;
                        s.install = false;
                        cx.notify()
                    },
                )),
            )
        }
        nav = nav.child(spacer()).child(
            chip("refresh", "refresh", "刷新设备", false)
                .on_click(cx.listener(|s, _, w, cx| s.refresh(w, cx))),
        );
        let body = match self.page {
            Page::Capture => self.main_panel(cx),
            Page::Camera => self.camera(cx),
            Page::Hints => self.input_hints(cx),
            Page::Drafts => self.list(cx),
        };
        let text = if !self.note.is_empty() {
            self.note.clone()
        } else if self.checking && self.page != Page::Drafts {
            "正在检查媒体工具和设备…".into()
        } else if let Some(e) = self.tool_error.as_ref() {
            e.clone()
        } else if self.page == Page::Hints {
            "提示会出现在录制文件中，暂停时自动隐藏".into()
        } else if self.page == Page::Drafts {
            "仅保存在本机  ·  关闭前可保留原始轨道".into()
        } else if self.private {
            "私密录制  ·  关闭后清除未导出的临时原片".into()
        } else if self.devices.warning.is_some() {
            "未连接声音服务  ·  仍可静音录制".into()
        } else if self.plan.system.is_some() && self.plan.mic.is_some() {
            "分别保留两条音轨  ·  MP4 导出时混音".into()
        } else {
            "F8 暂停或继续    F9 停止    全屏至少倒计时 3 秒".into()
        };
        let mut footer = row()
            .flex_none()
            .h(px(64.))
            .px(px(17.))
            .gap(px(8.))
            .bg(tone(WHITE))
            .border_t_1()
            .border_color(tone(HAIR))
            .child(
                muted(text)
                    .flex_1()
                    .min_w_0()
                    .when(self.tool_error.is_some(), |d| d.text_color(tone(0xb44439))),
            );
        if self.tool_error.is_some() {
            footer = footer.child(
                action(
                    "install",
                    "download",
                    if self.install {
                        "确认下载"
                    } else {
                        "准备媒体工具"
                    },
                    true,
                )
                .on_click(cx.listener(|s, _, _, cx| s.install(cx))),
            )
        } else if self.page != Page::Drafts {
            footer = footer.child(
                action("ok", "video", "开始录制", false)
                    .when(self.loading || self.checking, |d| d.opacity(0.45))
                    .on_click(cx.listener(|s, _, w, cx| s.start(w, cx))),
            )
        }
        surface(cx)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if e.is_held {
                    return;
                }
                match e.keystroke.key.as_str() {
                    "escape" => w.remove_window(),
                    "enter" if s.page != Page::Drafts => s.start(w, cx),
                    "enter" if s.listing => {
                        s.open_first = true;
                        cx.notify()
                    }
                    "enter" if !s.drafts.is_empty() => s.recover(0, w, cx),
                    "f5" => s.refresh(w, cx),
                    _ => {}
                }
            }))
            .child(titlebar("video", "录屏工作台"))
            .child(nav)
            .child(
                div()
                    .id("body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(16.))
                    .pb(px(9.))
                    .child(body),
            )
            .child(footer)
    }
}
