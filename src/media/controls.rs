use super::*;
impl Bar {
    fn tool(
        id: &'static str,
        glyph: &'static str,
        title: &'static str,
        active: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let format = matches!(glyph, "gif" | "webp");
        action(id, if format { "" } else { glyph }, "", active)
            .size(px(34.))
            .px_0()
            .when(format, |d| d.child(icon(glyph, TEAL, 24.)))
            .on_hover(cx.listener(move |s, over: &bool, _, cx| {
                HoverHint::set(s, |s| &mut s.hover, title, String::new(), *over, cx)
            }))
    }
    fn status(&self, message: String) -> Div {
        div()
            .min_w_0()
            .flex_1()
            .flex()
            .flex_col()
            .child(div().truncate().child(message))
            .when_some(self.hover.state.as_ref(), |d, (title, _)| {
                d.child(muted(*title).truncate().text_color(tone(TEAL)))
            })
    }
    fn button(
        op: Control,
        id: &'static str,
        icon: &'static str,
        label: &'static str,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        Self::tool(id, icon, label, false, cx)
            .on_click(cx.listener(move |s, _, w, cx| s.command(op, w, cx)))
    }
    fn convert(&mut self, ext: &'static str, cx: &mut Context<Self>) {
        let Some(path) = self.source.clone() else {
            return;
        };
        self.hover.clear();
        self.phase = Phase::Working;
        self.message = "正在生成动图…".into();
        let output = self.output.clone();
        let dims = (
            ((self.area.w as u32) + 1) & !1,
            ((self.area.h as u32) + 1) & !1,
        );
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { record::convert(&path, ext, &output, dims) })
                .await;
            let _ = weak.update(cx, |s, cx| {
                match result {
                    Ok(path) => s.saved(path, cx),
                    Err(e) => {
                        s.phase = Phase::Saved;
                        s.message = e.to_string();
                        cx.global_mut::<Core>().info = s.message.clone();
                        cx.notify()
                    }
                }
                if s.queued.take() == Some(Control::Quit) {
                    cx.quit()
                }
            });
        })
        .detach()
    }
}
impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use Control::*;
        let recording = self.phase == Phase::Live;
        let bar = row()
            .size_full()
            .px(px(10.))
            .gap(px(5.))
            .bg(tone(WHITE))
            .border_1()
            .border_color(tone(HAIR))
            .text_color(tone(INK))
            .text_size(px(13.))
            .font_family(crate::ui::font(cx))
            .child(
                div()
                    .size(px(18.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(recording, |d| {
                        d.child(div().size(px(11.)).rounded_full().bg(rgb(0xd24c43)))
                    })
                    .when(!recording, |d| {
                        d.child(icon(
                            if self.phase == Phase::Paused {
                                "pause"
                            } else {
                                "video"
                            },
                            TEAL,
                            18.,
                        ))
                    }),
            );
        if let Some(op) = self.confirm {
            let restart = op == Restart;
            return bar
                .child(
                    self.status(
                        if restart {
                            "删除本次录制，重新开始？"
                        } else {
                            "放弃这次录制及其所有片段？"
                        }
                        .into(),
                    ),
                )
                .child(
                    Self::tool("back", "back", "取消", false, cx).on_click(cx.listener(
                        |s, _, _, cx| {
                            s.hover.clear();
                            s.confirm = None;
                            cx.notify()
                        },
                    )),
                )
                .child(Self::button(
                    op,
                    "ok",
                    "trash",
                    if restart {
                        "确认重录"
                    } else {
                        "确认放弃"
                    },
                    cx,
                ));
        }
        let mut bar = bar.child(self.status(self.message.clone()));
        match self.phase {
            Phase::Live | Phase::Paused => {
                bar = bar
                    .child(Self::button(
                        Toggle,
                        "pause",
                        if recording { "pause" } else { "play" },
                        match (recording, self.fallback) {
                            (true, true) => "暂停",
                            (false, true) => "继续",
                            (true, false) => "暂停  F8",
                            (false, false) => "继续  F8",
                        },
                        cx,
                    ))
                    .child(Self::button(Restart, "restart", "refresh", "重新录制", cx))
                    .child(Self::button(Discard, "discard", "trash", "放弃录制", cx));
                if !self.plan.edit {
                    bar = bar.child(Self::button(Review, "review", "cut", "停止并剪辑", cx));
                }
                bar = bar.child(Self::button(
                    Stop,
                    "ok",
                    "stop",
                    match (self.plan.edit, self.fallback) {
                        (true, true) => "停止并剪辑",
                        (false, true) => "停止并保存",
                        (true, false) => "停止并剪辑  F9",
                        (false, false) => "停止并保存  F9",
                    },
                    cx,
                ))
            }
            Phase::Count(_) | Phase::Checking | Phase::Starting(_) => {
                bar = bar.child(Self::button(Discard, "cancel", "close", "取消", cx));
            }
            Phase::Saved => {
                bar = bar.child(
                    Self::tool("clipboard", "copy", "复制文件", false, cx).on_click(cx.listener(
                        |s, _, _, cx| {
                            s.hover.clear();
                            if let Some(path) = s.last.as_ref() {
                                s.message = match copy_file(path, cx) {
                                    Ok(()) => "已复制文件".into(),
                                    Err(e) => e.to_string(),
                                };
                                cx.notify()
                            }
                        },
                    )),
                );
                for (id, label) in [("gif", "导出 GIF 动图"), ("webp", "导出 WebP 动图")] {
                    bar = bar.child(
                        Self::tool(id, id, label, true, cx)
                            .on_click(cx.listener(move |s, _, _, cx| s.convert(id, cx))),
                    );
                }
                bar = bar.child(
                    Self::tool("folder", "folder", "打开保存目录", false, cx).on_click(
                        cx.listener(|s, _, _, _| {
                            if let Some(p) = s.last.as_ref().and_then(|p| p.parent()) {
                                open_folder(p.to_owned())
                            }
                        }),
                    ),
                );
            }
            Phase::Failed => {
                bar = bar.child(
                    Self::tool("help", "settings", "检查录屏设置", true, cx).on_click(cx.listener(
                        |s, _, w, cx| {
                            let _ = setup::open(s.area, s.private, s.plan.clone(), false, cx);
                            w.remove_window();
                        },
                    )),
                );
            }
            Phase::Working => {}
        }
        if matches!(self.phase, Phase::Saved | Phase::Failed) {
            bar = bar.child(
                Self::tool("close", "close", "关闭", false, cx)
                    .on_click(|_, w, _| w.remove_window()),
            );
        }
        bar
    }
}
