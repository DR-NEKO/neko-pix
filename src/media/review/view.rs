use super::*;
fn time(ms: u32) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!(
            "{}:{:02}:{:02}.{:02}",
            s / 3600,
            s / 60 % 60,
            s % 60,
            ms / 10 % 100
        )
    } else {
        format!("{:02}:{:02}.{:02}", s / 60, s % 60, ms / 10 % 100)
    }
}
fn layer(x: f32, y: f32, w: f32, h: f32) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w.max(0.)))
        .h(px(h.max(0.)))
}
fn button(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    cx: &Context<Review>,
) -> Stateful<Div> {
    let appearance = if matches!(id, "export" | "destroy") {
        "ok"
    } else {
        id
    };
    action(appearance, glyph, "", false)
        .size(px(34.))
        .px_0()
        .on_hover(cx.listener(move |s, over: &bool, _, cx| {
            HoverHint::set(s, |s| &mut s.hover, label, String::new(), *over, cx)
        }))
        .on_click(cx.listener(move |s, _, w, cx| s.action(id, w, cx)))
}
fn heading_label(text: &'static str) -> Div {
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(13.))
        .child(text)
}
fn timeline_time(x: f32, width: f32, len: u32) -> u32 {
    (((x - 23.) / (width - 46.).max(1.)).clamp(0., 1.) * len as f32).round() as u32
}
fn gain_label(on: bool, value: u16) -> String {
    if !on {
        "未录制".into()
    } else if value == 0 {
        "静音".into()
    } else {
        format!("{value}%")
    }
}
impl Review {
    fn volume(&self, index: usize, cx: &Context<Self>) -> Div {
        let meta = self.movie.meta();
        let (label, glyph, on, gain) = if index == 0 {
            ("系统", "speaker", meta.system, self.edit.system)
        } else {
            ("麦克风", "mic", meta.mic, self.edit.mic)
        };
        let mut component = row()
            .h(px(30.))
            .gap(px(5.))
            .flex_none()
            .child(icon(glyph, if on { TEAL } else { MUTED }, 15.))
            .child(div().text_size(px(12.)).child(label))
            .child(spacer());
        if !on {
            return component.child(muted("未录制"));
        }
        for (i, (sign, name)) in [(-25, "minus"), (0, ""), (25, "plus")]
            .into_iter()
            .enumerate()
        {
            component = component.child(
                dynamic(
                    ("gain", index * 3 + i),
                    name,
                    if sign == 0 {
                        gain_label(on, gain)
                    } else {
                        String::new()
                    },
                    gain == 0 && sign == 0,
                )
                .h(px(26.))
                .px(px(3.))
                .min_w(px(if i == 1 { 43. } else { 23. }))
                .text_size(px(12.))
                .on_click(cx.listener(move |s, _, _, cx| {
                    if s.busy || s.confirm {
                        return;
                    }
                    let val = if index == 0 {
                        &mut s.edit.system
                    } else {
                        &mut s.edit.mic
                    };
                    *val = if sign == 0 {
                        if *val == 0 { 100 } else { 0 }
                    } else {
                        val.saturating_add_signed(sign).min(200)
                    };
                    if s.playing {
                        s.play(true)
                    }
                    s.hint("点击音量数字可切换静音");
                    s.checkpoint();
                    cx.notify()
                })),
            );
        }
        component
    }
    fn sidebar(&self, cx: &Context<Self>) -> Div {
        let mut formats = row().gap(px(3.)).flex_none();
        for (i, f) in [Format::Mp4, Format::Gif, Format::Webp]
            .into_iter()
            .enumerate()
        {
            formats = formats.child(
                dynamic(("format", i), "", f.label(), self.edit.format == f).on_click(cx.listener(
                    move |s, _, _, cx| {
                        if !s.busy && !s.confirm {
                            s.edit.format = f;
                            s.hint("");
                            s.checkpoint();
                            cx.notify()
                        }
                    },
                )),
            )
        }
        let mut scales = row().gap(px(2.)).flex_none();
        for v in [100u16, 75, 50, 25] {
            scales = scales.child(
                dynamic(
                    ("scale", v as usize),
                    "",
                    format!("{v}%"),
                    self.edit.scale == v,
                )
                .text_size(px(12.))
                .px(px(6.))
                .on_click(cx.listener(move |s, _, _, cx| {
                    if !s.busy && !s.confirm {
                        s.edit.scale = v;
                        s.hint("");
                        s.checkpoint();
                        cx.notify()
                    }
                })),
            )
        }
        let (w, h) = self.edit.size(self.movie.meta());
        let mut side = flat()
            .flex_none()
            .p(px(12.))
            .gap(px(8.))
            .child(heading_label("导出格式"))
            .child(formats)
            .child(
                row()
                    .gap(px(5.))
                    .child(heading_label("画面尺寸"))
                    .child(spacer())
                    .child(muted(format!("{w} × {h}"))),
            )
            .child(scales)
            .child(div().h(px(1.)).bg(tone(HAIR)).my(px(2.)));
        if self.edit.format != Format::Mp4 {
            let mut rates = row().gap(px(1.));
            for f in [8, 12, 18, 24] {
                rates = rates.child(
                    dynamic(
                        ("rate", f as usize),
                        "",
                        format!("{f}"),
                        self.edit.animation_rate == f,
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if !s.busy && !s.confirm {
                            s.edit.animation_rate = f;
                            s.checkpoint();
                            cx.notify()
                        }
                    })),
                );
            }
            side = side
                .child(heading_label("动图帧率  fps"))
                .child(rates)
                .child(muted("循环播放，导出时去掉声音"))
        } else {
            side = side
                .child(heading_label("音轨混合"))
                .child(self.volume(0, cx))
                .child(self.volume(1, cx));
            side = side.child(muted(if self.movie.meta().tracks() == 0 {
                "这段录屏没有声音"
            } else {
                "点击百分比可单轨静音"
            }))
        }
        side
    }
    fn begin_drag(&mut self, p: Point<Pixels>, w: &Window, cx: &mut Context<Self>) {
        if self.busy || self.confirm {
            return;
        }
        let rect = w.viewport_size();
        let width = f32::from(rect.width);
        let y = f32::from(p.y) - f32::from(rect.height) + 153.;
        let x = f32::from(p.x);
        if !(-6. ..=54.).contains(&y) || x < 15. || x > width - 15. {
            return;
        }
        let len = self.cuts.len();
        let at = timeline_time(x, width, len);
        let margin = (7. * len as f32 / (width - 46.).max(1.)).max(1.) as u32;
        let mut drag = if y < 11. || at.abs_diff(self.position) <= margin {
            Drag::Seek
        } else {
            Drag::Select(at)
        };
        if y >= 11.
            && let Some(span) = self.selection.as_ref()
        {
            if at.abs_diff(span.start) <= margin {
                drag = Drag::Select(span.end)
            } else if at.abs_diff(span.end) <= margin {
                drag = Drag::Select(span.start)
            } else if matches!(drag, Drag::Select(_)) {
                self.selection = None
            }
        }
        self.hint("");
        self.drag = Some(drag);
        self.seek(at);
        cx.notify()
    }
    fn drag(&mut self, p: Point<Pixels>, w: &Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag else { return };
        let len = self.cuts.len();
        let width = f32::from(w.viewport_size().width);
        let at = timeline_time(f32::from(p.x), width, len);
        if let Drag::Select(from) = drag {
            self.selection =
                if from.abs_diff(at) >= ((2. * len as f32 / (width - 46.).max(1.)) as u32).max(1) {
                    Some(from.min(at)..from.max(at))
                } else {
                    None
                };
        }
        self.seek(at);
        cx.notify();
    }
    fn timeline(&self, width: f32, height: f32) -> Div {
        let duration = self.cuts.len();
        let ms = (width - 46.) / duration.max(1) as f32;
        let width = width - 46.;
        let mut track = layer(23., height - 153., width, 51.)
            .cursor_crosshair()
            .child(layer(0., 14., width, 34.).rounded(px(6.)).bg(tone(GREEN)));
        let mut total = 0;
        for (i, r) in self.edit.spans.iter().enumerate() {
            let start = total as f32 * ms;
            total += r.end - r.start;
            let length = total as f32 * ms - start;
            let part = layer(start, 14., length - 1., 34.)
                .rounded(px(5.))
                .overflow_hidden()
                .bg(tone(GREEN))
                .border_1()
                .border_color(tone(0xbceddf));
            track = track.child(part.when(length > 86., |d| {
                d.child(
                    row()
                        .h_full()
                        .gap(px(7.))
                        .px(px(9.))
                        .text_color(tone(TEAL))
                        .text_size(px(12.))
                        .child(icon("video", TEAL, 14.))
                        .child(if self.edit.spans.len() > 1 {
                            format!("{:02}", i + 1)
                        } else {
                            format!("{} fps", self.movie.meta().fps)
                        }),
                )
            }));
            if i > 0 {
                track = track.child(layer(start, 14., 1., 34.).bg(tone(TEAL)))
            }
        }
        for tick in 0..=40 {
            let x = width * tick as f32 / 40.;
            track = track.child(
                layer(
                    x,
                    if tick % 5 == 0 { 4. } else { 7. },
                    1.,
                    if tick % 5 == 0 { 8. } else { 5. },
                )
                .bg(tone(if tick % 5 == 0 { MUTED } else { 0xc9d9df })),
            );
        }
        if let Some(part) = &self.selection {
            let a = part.start as f32 * ms;
            let b = part.end as f32 * ms;
            track = track.child(
                layer(a, 13., (b - a).max(1.), 36.)
                    .bg(rgba(0xdf6a3838))
                    .border_1()
                    .border_color(rgb(0xcf5a27)),
            );
            for x in [a, b] {
                track = track.child(
                    layer(x - 3., 12., 6., 38.)
                        .rounded(px(3.))
                        .bg(rgb(0xcf5a27))
                        .child(layer(2., 12., 2., 14.).bg(rgb(WHITE))),
                )
            }
        }
        let head = self.position as f32 * ms;
        track
            .child(layer(head - 1., 2., 2., 49.).bg(tone(TEAL)))
            .child(layer(head - 5., 0., 10., 9.).rounded(px(2.)).bg(tone(TEAL)))
    }
}
impl Render for Review {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = w.viewport_size();
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        let side = if width < 735. { 210. } else { 232. };
        let image_w = (width - 47. - side).max(120.);
        let image_h = (height - 275.).max(92.);
        let meta = self.movie.meta();
        let title = row()
            .h(px(49.))
            .px(px(14.))
            .gap(px(12.))
            .bg(tone(WHITE))
            .border_b_1()
            .border_color(tone(HAIR))
            .child(heading("cut", "回放与剪辑"))
            .child(
                row()
                    .h_full()
                    .flex_1()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move())
                    .child(
                        muted(format!(
                            "{} × {}  ·  {} fps  ·  {}{}",
                            meta.width,
                            meta.height,
                            meta.fps,
                            if meta.hardware {
                                "Jetson 硬编"
                            } else {
                                "CPU 编码"
                            },
                            if self.movie.private() {
                                "  ·  私密"
                            } else {
                                ""
                            }
                        ))
                        .truncate(),
                    ),
            )
            .child(chip("min", "minimize", "", false).on_click(|_, w, _| w.minimize_window()))
            .child(button("close", "close", "关闭  Esc", cx));
        let canvas = layer(16., 61., image_w, image_h)
            .id("playback")
            .rounded(px(10.))
            .bg(rgb(0x182530))
            .overflow_hidden()
            .cursor_pointer()
            .on_click(cx.listener(|s, _, w, cx| s.action("play", w, cx)))
            .when_some(self.texture.clone(), |d, frame| {
                let (vw, vh) = meta.dimensions();
                let scale = (image_w / vw as f32).min(image_h / vh as f32);
                let (dw, dh) = ((vw as f32 * scale).floor(), (vh as f32 * scale).floor());
                d.child(
                    layer(
                        ((image_w - dw) * 0.5).floor(),
                        ((image_h - dh) * 0.5).floor(),
                        dw,
                        dh,
                    )
                    .child(img(frame).w(px(dw)).h(px(dh)).object_fit(ObjectFit::Fill)),
                )
            })
            .when(self.texture.is_none(), |d| {
                d.flex()
                    .items_center()
                    .justify_center()
                    .child(muted("正在解码画面…"))
            });
        let panel = layer(width - side - 16., 61., side, image_h)
            .id("inspector")
            .overflow_y_scroll()
            .child(self.sidebar(cx));
        let range = self.selection.clone();
        let active = range.is_some();
        let mut controls = row()
            .absolute()
            .bottom(px(162.))
            .left(px(16.))
            .right(px(16.))
            .gap(px(5.))
            .child(button(
                "play",
                if self.playing { "pause" } else { "play" },
                if self.playing {
                    "暂停  Space"
                } else {
                    "播放  Space"
                },
                cx,
            ))
            .child(button(
                "mute",
                if self.sound && meta.tracks() > 0 {
                    "speaker"
                } else {
                    "mute"
                },
                if meta.tracks() == 0 {
                    "未录制声音"
                } else if self.sound {
                    "静音  M"
                } else {
                    "恢复声音  M"
                },
                cx,
            ))
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!(
                        "{}  /  {}",
                        time(self.position),
                        time(self.cuts.len())
                    )),
            )
            .child(spacer())
            .child(
                button("undo", "undo", "撤销  Ctrl+Z", cx).opacity(if self.cuts.can_undo() {
                    1.
                } else {
                    0.36
                }),
            )
            .child(
                button("redo", "redo", "重做  Ctrl+Y", cx).opacity(if self.cuts.can_redo() {
                    1.
                } else {
                    0.36
                }),
            )
            .child(
                button("reset", "reset", "恢复完整原片", cx).opacity(if self.cuts.identity() {
                    0.36
                } else {
                    1.
                }),
            )
            .child(sep())
            .child(
                button("cut", "cut", "删除选段  Delete", cx).opacity(if active {
                    1.
                } else {
                    0.58
                }),
            )
            .child(
                button("keep", "crop", "仅留选段  K", cx).opacity(if active { 1. } else { 0.58 }),
            );
        if active {
            controls = controls.child(button("clear", "close", "清除选择  Esc", cx))
        }
        let caption = if let Some((title, _)) = &self.hover.state {
            title.to_string()
        } else if let Some(r) = range {
            format!(
                "选择   {} – {}    ·    共 {}",
                time(r.start),
                time(r.end),
                time(r.end - r.start)
            )
        } else {
            String::new()
        };
        let mut bottom = row()
            .h(px(64.))
            .absolute()
            .bottom(px(0.))
            .left(px(0.))
            .right(px(0.))
            .px(px(16.))
            .gap(px(8.))
            .bg(tone(WHITE))
            .border_t_1()
            .border_color(tone(HAIR));
        if self.busy {
            let percent = self.percent as f32 / 100.;
            bottom = bottom
                .child(icon("download", TEAL, 19.))
                .child(self.note.clone())
                .child(
                    div()
                        .flex_1()
                        .h(px(5.))
                        .rounded_full()
                        .bg(tone(HOVER))
                        .child(
                            div()
                                .w(relative(percent))
                                .h_full()
                                .rounded_full()
                                .bg(tone(TEAL)),
                        ),
                )
                .child(muted(format!("{}%", self.percent)))
                .child(button("cancel-export", "close", "取消导出", cx));
        } else if self.confirm {
            bottom = bottom
                .child(div().flex_1().child(if self.movie.private() {
                    "关闭将清除私密原片，已导出的文件不受影响"
                } else {
                    "删除原片和剪辑记录？已导出的文件不受影响"
                }))
                .child(button("back", "back", "取消", cx))
                .child(button("destroy", "trash", "确认删除原片", cx));
        } else {
            let info = if !self.note.is_empty() {
                self.note.as_str()
            } else if self.movie.private() {
                "私密录屏，关闭前请导出"
            } else {
                "关闭后保留原片和剪辑点，可在「待处理」里继续"
            };
            bottom = bottom
                .child(button("delete-project", "trash", "删除原片", cx))
                .child(
                    muted(info.to_owned())
                        .flex_1()
                        .min_w_0()
                        .when(self.error, |d| d.text_color(tone(0xb54129))),
                )
                .when(self.last.is_some(), |d| {
                    d.child(button("folder", "folder", "打开保存目录", cx))
                })
                .child(
                    button("copy", "copy", "复制文件  Ctrl+C", cx)
                        .when(self.busy, |d| d.opacity(0.5)),
                )
                .child(
                    button("export", "save", "导出  Ctrl+S", cx)
                        .when(self.busy, |d| d.opacity(0.5)),
                );
        }
        surface(cx)
            .relative()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::keys))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| s.begin_drag(e.position, w, cx)),
            )
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    s.drag(e.position, w, cx)
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, e: &MouseUpEvent, w, cx| {
                    s.drag(e.position, w, cx);
                    s.drag = None
                }),
            )
            .on_mouse_up_out(MouseButton::Left, cx.listener(|s, _, _, _| s.drag = None))
            .child(title)
            .child(canvas)
            .child(panel)
            .child(controls)
            .child(self.timeline(width, height))
            .child(
                row()
                    .absolute()
                    .left(px(22.))
                    .right(px(22.))
                    .bottom(px(75.))
                    .gap(px(12.))
                    .child(muted(caption).truncate().flex_1())
                    .child(muted(format!(
                        "{} 段   ·   {}",
                        self.edit.spans.len(),
                        time(self.edit.duration())
                    ))),
            )
            .child(bottom)
    }
}
#[cfg(test)]
mod tests {
    use super::{time, timeline_time};
    #[test]
    fn timeline_clamps_and_maps_resizable_width() {
        assert_eq!(timeline_time(23., 910., 10000), 0);
        assert_eq!(timeline_time(455., 910., 10000), 5000);
        assert_eq!(timeline_time(950., 910., 10000), 10000);
        assert_eq!(time(125456), "02:05.45");
        assert_eq!(time(3676543), "1:01:16.54");
    }
}
