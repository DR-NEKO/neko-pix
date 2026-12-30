use super::*;

type SelectionBounds = ((f32, f32), View, (f32, f32, f32, f32));

fn option(id: &'static str, title: &'static str, active: bool) -> Stateful<Div> {
    action(id, "", title, active)
        .h(px(28.))
        .px(px(8.))
        .text_size(px(12.))
}
impl Editor {
    pub(super) fn close_panel(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.panel = None;
        self.hover.clear();
        self.fields = Fields::default();
        self.focus.focus(win, cx);
        cx.notify()
    }
    pub(super) fn size_panel(&mut self, r: Rect, win: &mut Window, cx: &mut Context<Self>) {
        self.panel = Some(Panel::Size);
        self.draft_ratio = self.ratio;
        self.fields = Fields::new([r.x, r.y, r.w, r.h].map(|n| n.to_string()), cx);
        for field in &self.fields.0 {
            cx.observe(field, |_, _, cx| cx.notify()).detach();
        }
        self.fields.focus(2, win, cx);
        self.hidden = false;
        self.notice.clear();
        cx.notify()
    }
    fn read_size(&self, cx: &App) -> anyhow::Result<Rect> {
        let read = |i| {
            self.fields
                .text(i, cx)
                .parse::<i32>()
                .map_err(|_| anyhow::anyhow!("请填写整数像素"))
        };
        let (x, y, w, h) = (read(0)?, read(1)?, read(2)?, read(3)?);
        let mut r = Rect::new(x, y, w, h);
        if let Some((rw, rh)) = self.draft_ratio {
            if self.selected.is_some_and(|old| w == old.w && h != old.h) {
                r.w = (h as f64 * rw as f64 / rh as f64).round() as i32;
            } else {
                r.h = (w as f64 * rh as f64 / rw as f64).round() as i32;
            }
        }
        anyhow::ensure!(
            r.valid() && r.intersect(self.area()) == Some(r),
            "请输入位于 {} × {} 范围内的有效区域",
            self.area().w,
            self.area().h
        );
        Ok(r)
    }
    pub(super) fn apply_size(&mut self, preset: bool, win: &mut Window, cx: &mut Context<Self>) {
        let result = self.read_size(cx).and_then(|r| {
            if preset {
                prefs::update(cx, |o| o.preset = Some(r))?;
            }
            Ok(r)
        });
        match result {
            Ok(r) => {
                self.ratio = self.draft_ratio;
                self.change_rect(r);
                self.picked = None;
                self.tool = Tool::Move;
                if self.owner.is_some() {
                    self.crop = true;
                }
                self.notice = if preset {
                    "已保存位置和尺寸预设".into()
                } else {
                    String::new()
                };
                self.close_panel(win, cx)
            }
            Err(e) => {
                self.notice = e.to_string();
                cx.notify()
            }
        }
    }

    fn dimension_form(&self, v: View, r: Rect, cx: &mut Context<Self>) -> Div {
        let ((left, top), v, _) = self.selection_bounds(v, r);
        let mut editor = card()
            .occlude()
            .absolute()
            .w(px(410.))
            .left(px(left + ((v.w - 410.) * 0.5).max(5.)))
            .top(px(top + ((v.h - 242.) * 0.5).max(5.)))
            .child(
                row()
                    .justify_between()
                    .child(heading("size", "精确选区"))
                    .child(
                        action("dismiss", "close", "", false)
                            .h(px(25.))
                            .on_click(cx.listener(|s, _, w, cx| s.close_panel(w, cx))),
                    ),
            )
            .child(
                row().gap(px(8.)).children(
                    ["X", "Y", "宽度", "高度"]
                        .into_iter()
                        .enumerate()
                        .map(|(i, name)| self.fields.field(i, name)),
                ),
            );
        let mut ratios = row().gap(px(4.)).child(muted("比例")).child(spacer());
        let current = self.selected.unwrap_or_else(|| self.candidate());
        for (id, title, ratio) in [
            ("any", "自由", None),
            ("square", "1:1", Some((1, 1))),
            ("standard", "4:3", Some((4, 3))),
            ("wide", "16:9", Some((16, 9))),
            ("portrait", "9:16", Some((9, 16))),
            ("initial", "原比例", Some((current.w, current.h))),
        ] {
            ratios = ratios.child(option(id, title, self.draft_ratio == ratio).on_click(
                cx.listener(move |s, _, _, cx| {
                    s.draft_ratio = ratio;
                    s.notice.clear();
                    cx.notify()
                }),
            ))
        }
        editor = editor.child(ratios);
        let info = if !self.notice.is_empty() {
            self.notice.clone()
        } else {
            match self.read_size(cx) {
                Ok(r) => format!("{} × {} px　·　Tab 切换输入框，Enter 应用", r.w, r.h),
                Err(e) => e.to_string(),
            }
        };
        let mut buttons = row().gap(px(4.));
        if self.owner.is_none() && !self.spec.private {
            if let Some(preset) = cx.global::<Prefs>().preset {
                buttons = buttons.child(action("restore", "restore", "读预设", false).on_click(
                    cx.listener(move |s, _, w, cx| {
                        s.size_panel(preset, w, cx);
                        s.draft_ratio = None;
                    }),
                ))
            }
            buttons = buttons.child(
                action("remember", "save", "存预设", false)
                    .on_click(cx.listener(|s, _, w, cx| s.apply_size(true, w, cx))),
            );
        }
        editor.child(muted(info)).child(
            buttons
                .child(spacer())
                .child(
                    action("cancel", "", "取消", false)
                        .on_click(cx.listener(|s, _, w, cx| s.close_panel(w, cx))),
                )
                .child(
                    action("ok", "check", "应用", false)
                        .on_click(cx.listener(|s, _, w, cx| s.apply_size(false, w, cx))),
                ),
        )
    }

    pub(super) fn tool_button(
        &self,
        id: &'static str,
        glyph: &'static str,
        (tip, key): (&'static str, &'static str),
        selected: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let w = if cx.global::<Prefs>().minimal {
            30.
        } else {
            34.
        };
        let command = if id == "video" { "video-options" } else { id };
        let unavailable = match id {
            "undo" if !self.marks.can_undo() => Some("暂无可撤销的标注"),
            "redo" if !self.marks.can_redo() => Some("暂无可重做的标注"),
            _ => None,
        };
        let disabled = unavailable.is_some();
        action(id, glyph, "", selected)
            .min_w(px(w))
            .w(px(w))
            .px_0()
            .h(px(34.))
            .on_hover(cx.listener(move |s, hover: &bool, _, cx| {
                let key = if *hover && !disabled {
                    crate::shortcuts::Scope::Editor.title(
                        command,
                        key,
                        &cx.global::<Prefs>().shortcuts,
                    )
                } else {
                    String::new()
                };
                s.show_hint(unavailable.unwrap_or(tip), key, *hover, cx);
                if *hover
                    && !disabled
                    && !(id == "copy" && (s.spec.plan.is_some() || s.returning || s.spec.joining))
                {
                    s.hover_tool = Some(id);
                }
            }))
            .when(id == "scroll", |d| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|s, _, w, cx| s.act("horizontal", w, cx)),
                )
            })
            .when(id == "video", |d| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|s, _, w, cx| s.act("video", w, cx)),
                )
            })
            .when(id == "save-as", |d| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|s, _, w, cx| s.act("save", w, cx)),
                )
            })
            .when(disabled, |b| b.opacity(0.35).cursor(CursorStyle::Arrow))
            .when(!disabled, |b| {
                b.active(|s| s.opacity(0.74))
                    .on_click(cx.listener(move |s, _, win, cx| s.act(command, win, cx)))
            })
    }

    fn extra(&self, cx: &mut Context<Self>) -> Div {
        let mut menu = card().occlude().w(px(354.)).p(px(10.)).gap(px(4.));
        let prefs = cx.global::<Prefs>();
        let tools = crate::shortcuts::ordered(prefs);
        let menu_button = |id: &'static str, glyph, title: &'static str, selected| {
            let alias = prefs.label("editor", id, title);
            if alias == title {
                action(id, glyph, title, selected)
            } else {
                action(id, glyph, "", selected)
                    .child(div().min_w_0().truncate().child(alias.to_owned()))
            }
        };
        for chunk in tools[prefs.visible_tools..].chunks(3) {
            let mut tools = row().gap(px(3.));
            for &(tool, id, title, key) in chunk {
                tools = tools.child(
                    menu_button(id, id, title, self.active_tool() == tool)
                        .w(px(108.))
                        .px(px(6.))
                        .justify_start()
                        .child(spacer())
                        .child(
                            muted(crate::shortcuts::Scope::Editor.title(id, key, &prefs.shortcuts))
                                .truncate(),
                        )
                        .on_click(cx.listener(move |s, _, w, cx| s.act(id, w, cx))),
                );
            }
            menu = menu.child(tools)
        }
        menu = menu.child(div().h(px(1.)).bg(crate::ui::tone(HAIR)).my(px(3.)));
        let mut second = row().gap(px(3.));
        for (id, icon, label, key, on) in [
            ("size", "size", "尺寸", "D", self.ratio.is_some()),
            if self.owner.is_some() {
                ("crop", "crop", "裁剪", "K", self.crop)
            } else {
                ("refresh", "refresh", "刷新", "F5", false)
            },
            ("private", "privacy", "私密", "Q", self.spec.private),
        ] {
            second = second.child(
                menu_button(id, icon, label, on)
                    .w(px(108.))
                    .px(px(6.))
                    .justify_start()
                    .child(spacer())
                    .child(
                        muted(crate::shortcuts::Scope::Editor.title(id, key, &prefs.shortcuts))
                            .truncate(),
                    )
                    .on_click(cx.listener(move |s, _, w, cx| s.act(id, w, cx))),
            )
        }
        let mut clip_row = row().gap(px(3.));
        for (id, glyph, title) in [
            ("cutout", "lasso", "自由选区"),
            ("beauty", "sparkle", "美化"),
            ("origin", "cursor", "选区坐标"),
        ] {
            clip_row = clip_row.child(
                menu_button(id, glyph, title, id == "cutout" && self.cut.is_some())
                    .w(px(108.))
                    .px(px(6.))
                    .justify_start()
                    .on_click(cx.listener(move |s, _, w, cx| s.act(id, w, cx))),
            );
        }
        menu.child(second)
            .child(clip_row)
            .child(
                row()
                    .gap(px(3.))
                    .child(
                        menu_button("watermark", "droplet", "水印", false)
                            .w(px(108.))
                            .px(px(6.))
                            .justify_start()
                            .child(spacer())
                            .child(
                                muted(crate::shortcuts::Scope::Editor.title(
                                    "watermark",
                                    "⇧W",
                                    &prefs.shortcuts,
                                ))
                                .truncate(),
                            )
                            .on_click(cx.listener(|s, _, w, cx| s.act("watermark", w, cx))),
                    )
                    .child(
                        menu_button("redact", "privacy", "自动脱敏", false)
                            .w(px(108.))
                            .px(px(6.))
                            .on_click(cx.listener(|s, _, w, cx| s.act("redact", w, cx))),
                    )
                    .child(
                        menu_button("save", "save", "快速保存", false)
                            .w(px(108.))
                            .px(px(6.))
                            .justify_start()
                            .on_click(cx.listener(|s, _, w, cx| s.act("save", w, cx))),
                    ),
            )
            .child(
                row()
                    .gap(px(3.))
                    .child(
                        menu_button("scan", "scan", "扫码", self.probe.found)
                            .w(px(108.))
                            .justify_start()
                            .child(spacer())
                            .child(
                                muted(crate::shortcuts::Scope::Editor.title(
                                    "scan",
                                    "⌃K",
                                    &prefs.shortcuts,
                                ))
                                .truncate(),
                            )
                            .on_click(cx.listener(|s, _, w, cx| s.act("scan", w, cx))),
                    )
                    .child(
                        menu_button("collage", "combine", "加入拼图", false)
                            .w(px(108.))
                            .px(px(4.))
                            .on_click(cx.listener(|s, _, w, cx| s.act("collage", w, cx))),
                    )
                    .child(
                        menu_button("quick-text", "ocr", "快速提字", false)
                            .w(px(108.))
                            .px(px(4.))
                            .on_click(cx.listener(|s, _, w, cx| s.act("quick-text", w, cx))),
                    ),
            )
            .child(
                row()
                    .gap(px(3.))
                    .when(self.owner.is_none(), |d| {
                        d.child(
                            menu_button("live", "live", "窗口贴图", false)
                                .flex_1()
                                .px(px(7.))
                                .justify_start()
                                .child(spacer())
                                .child(
                                    muted(crate::shortcuts::Scope::Editor.title(
                                        "live",
                                        "Alt W",
                                        &prefs.shortcuts,
                                    ))
                                    .truncate(),
                                )
                                .on_click(cx.listener(|s, _, w, cx| s.act("live", w, cx))),
                        )
                    })
                    .child(
                        menu_button("print", "print", "打印预览", false)
                            .flex_1()
                            .px(px(7.))
                            .justify_start()
                            .child(spacer())
                            .child(
                                muted(crate::shortcuts::Scope::Editor.title(
                                    "print",
                                    "Ctrl P",
                                    &prefs.shortcuts,
                                ))
                                .truncate(),
                            )
                            .on_click(cx.listener(|s, _, w, cx| s.act("print", w, cx))),
                    ),
            )
            .when(self.owner.is_none(), |d| {
                d.when(self.spec.plan.is_none() && !self.spec.joining, |d| {
                    d.child(
                        menu_button("return-paste", "clipboard", "复制后粘回", self.returning)
                            .w_full()
                            .px(px(8.))
                            .justify_start()
                            .child(
                                muted(
                                    self.targets
                                        .paste
                                        .as_ref()
                                        .map_or("无可用窗口", |t| t.name())
                                        .to_owned(),
                                )
                                .text_size(px(11.))
                                .min_w_0()
                                .truncate(),
                            )
                            .child(spacer())
                            .child(muted(crate::shortcuts::Scope::Editor.title(
                                "return-paste",
                                "Ctrl ⇧ V",
                                &prefs.shortcuts,
                            )))
                            .when(self.targets.paste.is_none(), |a| a.opacity(0.55))
                            .on_click(cx.listener(|s, _, w, cx| s.act("return-paste", w, cx))),
                    )
                })
            })
    }

    pub(super) fn selection_bounds(&self, v: View, r: Rect) -> SelectionBounds {
        // Keep both rows and the inspector on the same monitor. Anchor to
        // the largest piece of the selection so moving the pointer to a
        // tool cannot make the entire toolbar jump to the other output.
        let mut origin = (0., 0.);
        let mut v = v;
        let (mut x, mut y, mut w, mut h) = v.rect(r);
        if self.owner.is_none()
            && self.targets.screens.len() > 1
            && let Some((screen, part)) = self
                .targets
                .screens
                .iter()
                .filter_map(|m| Some((*m, m.intersect(r)?)))
                .max_by_key(|(_, p)| i64::from(p.w) * i64::from(p.h))
        {
            let (left, top, width, height) = v.rect(screen);
            origin = (left, top);
            v.w = width;
            v.h = height;
            (x, y, w, h) = v.rect(part);
            x -= left;
            y -= top;
        }
        (origin, v, (x, y, w, h))
    }

    pub(super) fn tools(&self, v: View, r: Rect, cx: &mut Context<Self>) -> Div {
        if self.panel == Some(Panel::Stamp) {
            return self.watermark_view(cx);
        }
        if self.panel == Some(Panel::Size) {
            return self.dimension_form(v, r, cx);
        }
        let (origin, v, (x, y, w, h)) = self.selection_bounds(v, r);
        if self.recording.is_some() {
            let width = 120.;
            let left = (x + w - width).clamp(6., (v.w - width - 6.).max(6.));
            let top = if y + h + 64. < v.h {
                y + h + 10.
            } else {
                (y - 59.).max(6.)
            };
            return panel()
                .occlude()
                .absolute()
                .left(px(left + origin.0))
                .top(px(top + origin.1))
                .w(px(width))
                .child(self.tool_button("size", "size", ("录屏范围", "D"), false, cx))
                .child(self.tool_button("close", "close", ("取消", "Esc"), false, cx))
                .child(
                    action("ok", "check", "", false)
                        .on_hover(self.hint("确认范围", "Enter", cx))
                        .on_click(cx.listener(|s, _, w, cx| s.act("confirm-record", w, cx))),
                );
        }
        let editing = self.owner.is_some();
        let prefs = cx.global::<Prefs>();
        let order = crate::shortcuts::ordered(prefs);
        let count = prefs.visible_tools;
        let outputs = crate::shortcuts::outputs(prefs, editing);
        let toolbar::Layout {
            step,
            action_step,
            width: bw,
            height: bh,
            compact,
            separators,
        } = toolbar::Layout::new(v.w, prefs, &outputs);
        let button = |id, icon, title, key, on| {
            self.tool_button(id, icon, (title, key), on, cx)
                .min_w_0()
                .w(px(step - 2.))
        };
        let mut primary = row().id("capture-tools").gap(px(2.)).flex_none();
        for (i, &(tool, id, title, key)) in order[..count].iter().enumerate() {
            let item = button(id, id, title, key, self.tool == tool);
            primary = primary.child(toolbar::draggable(
                item,
                toolbar::Group::Tools,
                i,
                id,
                id,
                cx,
            ));
        }
        let more = order[count..]
            .iter()
            .find(|v| v.0 == self.tool)
            .map(|v| v.1);
        primary = primary.child(button(
            "more",
            more.unwrap_or("more"),
            "更多工具",
            "",
            more.is_some() || self.panel == Some(Panel::More),
        ));
        let mut output = row().id("capture-actions").gap(px(2.)).flex_none();
        for (i, &(id, glyph, title, key)) in outputs.iter().enumerate() {
            if i > 0 && separators.contains(&i) {
                output = output.child(sep())
            }
            let source_id = id;
            let (id, icon, title, key) = if editing && id == "pin" {
                ("ok", "check", "应用到贴图", "Enter")
            } else if self.returning && id == "copy" {
                ("copy", "clipboard", "复制并粘回原窗口", "Ctrl+C")
            } else if self.spec.plan.is_some() && id == "copy" {
                ("copy", "play", "运行组合动作", "Ctrl+C")
            } else if self.spec.joining && id == "copy" {
                ("copy", "combine", "加入拼图", "Ctrl+C")
            } else {
                (id, glyph, title, key)
            };
            let on = match id {
                "private" => self.spec.private,
                "size" => self.ratio.is_some(),
                "scan" => self.probe.found,
                "cutout" => self.cut.is_some(),
                _ => false,
            };
            let item = button(id, icon, title, key, on).w(px(action_step - 2.));
            output = output.child(toolbar::draggable(
                item,
                toolbar::Group::Output,
                i,
                source_id,
                icon,
                cx,
            ));
        }
        let tools = panel()
            .occlude()
            .w(px(bw))
            .h(px(bh))
            .when(compact, |b| b.flex_col())
            .child(primary)
            .when(!compact, |b| b.child(sep()))
            .child(output);

        let left = (x + w - bw).clamp(6., (v.w - bw - 6.).max(6.));
        // Keep the main row fixed as the user switches annotation tools.
        let top = if y + h + bh + 17. <= v.h {
            y + h + 11.
        } else if y >= bh + 17. {
            y - bh - 11.
        } else {
            (v.h - bh - 6.).max(0.)
        };
        let mut layout = div()
            .absolute()
            .left(px(left + origin.0))
            .top(px(top + origin.1))
            .w(px(bw))
            .h(px(bh))
            .child(tools);
        let (extra, ew, eh) = match self.panel {
            Some(Panel::More) => {
                let height = (if editing || self.spec.plan.is_some() || self.spec.joining {
                    226.
                } else {
                    263.
                }) + 37. * ((order.len() - count).div_ceil(3)) as f32;
                (self.extra(cx), 354., height)
            }
            Some(panel @ (Panel::Font | Panel::Ink(_) | Panel::Metric(_))) => (
                self.style_form(panel, cx),
                346.,
                match panel {
                    Panel::Font => 305.,
                    Panel::Metric(_) => 130.,
                    _ => 193.,
                },
            ),
            _ if !matches!(self.active_tool(), Tool::Move | Tool::Eraser) => {
                self.palette(v.w - 12., v.w - left - 6., cx)
            }
            _ => return layout,
        };
        let above = top - 12.;
        let below = v.h - top - bh - 12.;
        // Continue away from the selection whenever there is room.
        let dy = if (top >= y + h && below >= eh) || (above < eh && below >= above) {
            bh + 6.
        } else {
            -6.
        };
        let dx = (v.w - left - ew - 6.).min(0.).max(6. - left);
        if above.max(below) < eh || ew > v.w - 12. {
            // On short displays the menu may cover the toolbar. Keep its
            // bottom actions reachable without leaving the current monitor.
            let height = eh.min(v.h - 12.).max(1.);
            let width = ew.min(v.w - 12.).max(1.);
            let y = (top + (bh - height) / 2.).clamp(6., (v.h - height - 6.).max(6.));
            layout = layout.child(
                div()
                    .id("short-menu")
                    .absolute()
                    .occlude()
                    .w(px(width))
                    .max_h(px(height))
                    .top(px(y - top))
                    .left(px(dx))
                    .overflow_scroll()
                    .child(extra),
            );
        } else {
            layout = layout.child(extra.absolute().left(px(dx)).map(|d| {
                if dy > 0. {
                    d.top(px(dy))
                } else {
                    d.bottom(px(bh - dy))
                }
            }));
        }
        layout
    }
}
