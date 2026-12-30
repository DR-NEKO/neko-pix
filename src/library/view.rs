use super::*;
impl Library {
    fn navigation(&self, cx: &Context<Self>) -> Div {
        let mut nav = row()
            .gap(px(4.))
            .p(px(7.))
            .bg(crate::ui::tone(WHITE))
            .rounded(px(10.))
            .border_1()
            .border_color(crate::ui::tone(HAIR))
            .flex_none();
        for (i, (page, glyph, title)) in [
            (Page::Pins, "pin", "桌面贴图"),
            (Page::Images, "image", "截图"),
            (Page::Areas, "capture", "选区"),
            (Page::Closed, "restore", "已关闭"),
            (Page::Stars, "star", "收藏"),
        ]
        .into_iter()
        .enumerate()
        {
            let count = if page == Page::Pins {
                session::all(cx).len()
            } else {
                cx.global::<History>()
                    .entries
                    .iter()
                    .filter(|r| page.includes(r))
                    .count()
            };
            let label = if count > 0 {
                format!("{title}  {count}")
            } else {
                title.to_owned()
            };
            nav = nav.child(
                dynamic(("page", i), glyph, label, self.page == page)
                    .on_click(cx.listener(move |s, _, w, cx| s.select(page, w, cx))),
            );
        }
        nav = nav.child(spacer());
        if self.page == Page::Pins {
            nav = nav.child(
                chip("manage-groups", "layers", "分组", false)
                    .on_click(cx.listener(|s, _, w, cx| s.open_sheet(Sheet::Groups, w, cx))),
            )
        } else {
            nav = nav.child(
                chip("clear-all", "trash", "清空", false)
                    .on_click(cx.listener(|s, _, w, cx| s.open_sheet(Sheet::Clear, w, cx))),
            )
        }
        nav
    }
    fn pin_row(&self, id: u32, handle: WindowHandle<Pin>, cx: &Context<Self>) -> Div {
        let Ok(p) = handle.read(cx) else { return div() };
        let on = self.checked.contains(&id);
        let selected = self.checked.first() == Some(&id);
        let size = p.doc.base.dimensions();
        let label = format!(
            "{} × {}   ·   {}%",
            size.0,
            size.1,
            (p.zoom * 100.).round() as u32
        );
        let state = if p.hidden {
            "隐藏"
        } else if p.pass {
            "穿透"
        } else if p.locked {
            "锁定"
        } else if p.above {
            "置顶"
        } else {
            "普通"
        };
        let detail = format!(
            "{}   ·   {state}{}",
            p.group,
            if p.doc.meta.private {
                "   ·   私密"
            } else {
                ""
            }
        );
        let mut line = row()
            .h(px(65.))
            .flex_none()
            .px(px(10.))
            .gap(px(6.))
            .border_b_1()
            .border_color(crate::ui::tone(HAIR))
            .when(on, |d| d.bg(crate::ui::tone(0xf1fbf8)));
        line = line.child(
            row()
                .id(("check", id as usize))
                .gap(px(10.))
                .flex_1()
                .min_w_0()
                .h_full()
                .cursor_pointer()
                .child(icon(
                    if on { "check" } else { "rect" },
                    if on { TEAL } else { MUTED },
                    18.,
                ))
                .child(
                    div()
                        .w(px(74.))
                        .h(px(48.))
                        .flex_none()
                        .rounded(px(6.))
                        .bg(crate::ui::tone(HOVER))
                        .overflow_hidden()
                        .child(
                            img(p.preview.clone())
                                .size_full()
                                .object_fit(ObjectFit::Contain),
                        ),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(div().font_weight(FontWeight::MEDIUM).child(label))
                        .child(muted(detail).truncate()),
                )
                .when(selected, |d| {
                    d.child(muted("基准").text_color(crate::ui::tone(TEAL)))
                })
                .on_click(cx.listener(move |s, _, _, cx| s.check(id, cx))),
        );
        for (key, glyph, text, active) in [
            (
                "show",
                if p.hidden { "eye" } else { "hide" },
                if p.hidden { "显示" } else { "隐藏" },
                false,
            ),
            ("pin", "pin", "", p.above),
            (
                "lock",
                if p.locked { "lock" } else { "unlock" },
                "",
                p.locked,
            ),
            (
                "through",
                "through",
                if p.pass { "恢复点击" } else { "穿透" },
                p.pass,
            ),
            ("pen", "pen", "", false),
            ("destroy", "trash", "", false),
            ("close", "close", "", false),
        ] {
            line = line.child(dynamic((key, id as usize), glyph, text, active).on_click(
                cx.listener(move |s, _, w, cx| {
                    if key == "destroy" {
                        s.open_sheet(Sheet::Delete(id), w, cx);
                        return;
                    }
                    let _ = handle.update(cx, |p, win, cx| {
                        if key == "show" {
                            p.visible(p.hidden, win, cx)
                        } else {
                            p.run(key, win, cx)
                        }
                    });
                    cx.notify();
                }),
            ))
        }
        line
    }
    fn record(&self, r: &Record, cx: &Context<Self>) -> Div {
        let id = r.id;
        let mut line = row()
            .h(px(65.))
            .flex_none()
            .px(px(13.))
            .gap(px(7.))
            .border_b_1()
            .border_color(crate::ui::tone(HAIR));
        let title = format!("{} × {}  px", r.width, r.height);
        let detail = match r.kind {
            Kind::Image => format!("截图   ·   {}", r.age()),
            Kind::Closed => format!("关闭的贴图   ·   {}", r.age()),
            Kind::Area => {
                let area = r.area.unwrap();
                format!("X {}   Y {}   ·   {}", area.x, area.y, r.age())
            }
        };
        let mut preview = row()
            .justify_center()
            .flex_none()
            .w(px(76.))
            .h(px(48.))
            .bg(crate::ui::tone(HOVER))
            .rounded(px(6.))
            .overflow_hidden();
        if let Some(tex) = self.thumbs.get(&id) {
            preview = preview.child(img(tex.clone()).size_full().object_fit(ObjectFit::Contain))
        } else {
            preview = preview.child(icon(
                if r.kind == Kind::Area {
                    "capture"
                } else {
                    "image"
                },
                MUTED,
                20.,
            ))
        }
        line = line.child(preview).child(
            div()
                .flex_1()
                .min_w_0()
                .ml(px(4.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().font_weight(FontWeight::MEDIUM).child(title))
                .child(muted(detail).truncate()),
        );
        for (key, glyph, label) in [
            ("star", if r.favorite { "starred" } else { "star" }, ""),
            ("capture", "capture", "重截"),
            ("pin", "pin", "贴图"),
            ("collage", "combine", ""),
            ("ocr", "ocr", "提字"),
            ("save", "save-as", "另存"),
            ("copy", "copy", "复制"),
            ("forget", "trash", ""),
        ] {
            if (r.area.is_none() && key == "capture")
                || (r.kind == Kind::Area && !matches!(key, "star" | "capture" | "forget"))
            {
                continue;
            }
            line = line.child(
                dynamic(
                    (key, id as usize),
                    glyph,
                    label,
                    key == "star" && r.favorite,
                )
                .on_click(cx.listener(move |s, _, w, cx| s.clicked(id, key, w, cx))),
            )
        }
        line
    }
    fn footer(&self, n: usize, cx: &Context<Self>) -> Div {
        let count = self.checked.len();
        let mut bar = row().flex_none().gap(px(5.)).h(px(35.));
        if self.page == Page::Pins {
            if count > 0 {
                bar = bar.child(
                    dynamic("uncheck", "check", format!("已选 {count}"), true).on_click(
                        cx.listener(|s, _, _, cx| {
                            s.checked.clear();
                            s.message.clear();
                            cx.notify()
                        }),
                    ),
                );
                for (id, glyph, label) in [
                    ("minus", "minus", ""),
                    ("plus", "plus", ""),
                    ("align", "align", "对齐"),
                    ("hide", "hide", "显隐"),
                    ("save", "save", "保存"),
                    ("collage", "combine", "拼图"),
                    ("close", "close", "关闭"),
                ] {
                    bar = bar.child(chip(id, glyph, label, false).on_click(cx.listener(
                        move |s, _, w, cx| {
                            if id == "align" {
                                s.open_sheet(Sheet::Align, w, cx)
                            } else {
                                s.apply(id, cx)
                            }
                        },
                    )));
                }
            } else {
                let hidden = !session::all(cx)
                    .iter()
                    .any(|w| w.read(cx).is_ok_and(|p| !p.hidden));
                bar = bar
                    .child(
                        chip(
                            "toggle",
                            if hidden { "eye" } else { "hide" },
                            if hidden {
                                "显示全部"
                            } else {
                                "隐藏全部"
                            },
                            false,
                        )
                        .on_click(cx.listener(|_, _, _, cx| {
                            session::toggle(cx);
                            cx.notify()
                        })),
                    )
                    .child(
                        chip("release", "through", "解除穿透", false).on_click(cx.listener(
                            |_, _, _, cx| {
                                crate::command(Command::Release, cx);
                                cx.notify()
                            },
                        )),
                    )
                    .child(
                        chip("recover", "move", "移回屏内", false).on_click(cx.listener(
                            |_, _, _, cx| {
                                session::recover(cx);
                                cx.notify()
                            },
                        )),
                    )
                    .child(
                        chip("new-group", "plus", "新建分组", false).on_click(
                            cx.listener(|s, _, w, cx| s.open_sheet(Sheet::Create, w, cx)),
                        ),
                    );
            }
        } else {
            let p = cx.global::<Prefs>();
            bar = bar
                .child(icon("privacy", TEAL, 16.))
                .child(muted(if !p.remember {
                    "已停用新历史"
                } else if p.persist_history {
                    "已启用本机存储 · 仅保存合成图像"
                } else {
                    "仅本次运行 · 退出后自动清空"
                }))
        }
        bar.child(spacer())
            .child(
                chip("prev", "back", "", false)
                    .when(self.index == 0, |d| d.opacity(0.4))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.index = s.index.saturating_sub(1);
                        cx.notify()
                    })),
            )
            .child(muted(format!(
                "{} / {}",
                self.index + 1,
                n.div_ceil(PER_PAGE).max(1)
            )))
            .child(
                chip("next", "arrow-right", "", false)
                    .when((self.index + 1) * PER_PAGE >= n, |d| d.opacity(0.4))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.index += 1;
                        cx.notify()
                    })),
            )
    }

    fn sheet(&self, mode: Sheet, cx: &Context<Self>) -> Div {
        let (icon_name, title) = match mode {
            Sheet::Create => ("layers", "新建分组"),
            Sheet::Groups if self.checked.is_empty() => ("layers", "切换分组"),
            Sheet::Groups => ("layers", "将选中贴图移到"),
            Sheet::Align => ("align", "以第一张选中的贴图为基准"),
            Sheet::Clear => ("trash", "清空全部历史？"),
            Sheet::Delete(_) => ("trash", "销毁这张贴图？"),
        };
        let mut body =
            card().w(px(360.)).child(
                heading(icon_name, title).child(spacer()).child(
                    chip("dismiss", "close", "", false)
                        .on_click(cx.listener(|s, _, w, cx| s.reset(w, cx))),
                ),
            );
        match mode {
            Sheet::Create => {
                body = body
                    .child(row().child(self.fields.field(0, "分组名")))
                    .child(muted(self.message.clone()).text_color(crate::ui::tone(0xc95142)))
            }
            Sheet::Groups => {
                let g = cx.global::<Groups>();
                let mut list = div()
                    .flex()
                    .flex_col()
                    .id("group-list")
                    .max_h(px(220.))
                    .overflow_y_scroll()
                    .gap(px(3.));
                for (i, name) in g.names.iter().enumerate() {
                    let v = name.clone();
                    list = list.child(
                        dynamic(("group", i), "layers", v.clone(), *name == g.current)
                            .justify_start()
                            .on_click(cx.listener(move |s, _, w, cx| s.group(v.clone(), w, cx))),
                    )
                }
                body = body.child(list).child(
                    action("new", "plus", "新建分组", false)
                        .on_click(cx.listener(|s, _, w, cx| s.open_sheet(Sheet::Create, w, cx))),
                );
            }
            Sheet::Align => {
                for pair in [
                    [("left", "左侧对齐"), ("right", "右侧对齐")],
                    [("top", "顶部对齐"), ("bottom", "底部对齐")],
                    [("row", "横向排开"), ("column", "纵向排开")],
                ] {
                    let mut line = row().gap(px(6.));
                    for (key, title) in pair {
                        line = line.child(
                            action(key, "", title, true)
                                .flex_1()
                                .on_click(cx.listener(move |s, _, _, cx| s.apply(key, cx))),
                        )
                    }
                    body = body.child(line);
                }
                body = body.child(muted("锁定的贴图保持原位，排开时保留 10 像素间距。"))
            }
            Sheet::Clear => {
                body = body.child(
                    "将删除截图、选区、已关闭贴图及其收藏。另存的文件和桌面上仍打开的贴图会保留。",
                )
            }
            Sheet::Delete(_) => {
                body =
                    body.child("同时移除关联的截图和选区，无法撤销。已另存的文件和系统剪贴板不变。")
            }
        }
        if !matches!(mode, Sheet::Groups | Sheet::Align) {
            body = body.child(
                row()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        action("cancel", "", "取消", false)
                            .on_click(cx.listener(|s, _, w, cx| s.reset(w, cx))),
                    )
                    .child(
                        action(
                            "ok",
                            if mode == Sheet::Create {
                                "check"
                            } else {
                                "trash"
                            },
                            if mode == Sheet::Create {
                                "创建"
                            } else {
                                "确认删除"
                            },
                            false,
                        )
                        .on_click(cx.listener(|s, _, w, cx| s.confirm(w, cx))),
                    ),
            );
        }
        div()
            .occlude()
            .absolute()
            .inset_0()
            .bg(rgba(0x1129395d))
            .flex()
            .items_center()
            .justify_center()
            .child(body)
    }
}
impl Render for Library {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pins = self.page == Page::Pins;
        let handles = session::all(cx)
            .into_iter()
            .filter_map(|w| w.read(cx).ok().map(|p| (p.id, w)))
            .collect::<Vec<_>>();
        self.checked
            .retain(|id| handles.iter().any(|(x, _)| x == id));
        let rows = cx
            .global::<History>()
            .entries
            .iter()
            .filter(|r| self.page.includes(r))
            .collect::<Vec<_>>();
        let n = if pins { handles.len() } else { rows.len() };
        self.index = self.index.min(n.saturating_sub(1) / PER_PAGE);
        let start = self.index * PER_PAGE;
        let visible = rows
            .into_iter()
            .skip(start)
            .take(PER_PAGE)
            .cloned()
            .collect::<Vec<_>>();
        self.thumbs(&visible, cx);
        let mut list = div()
            .id("items")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col();
        if pins {
            for (id, w) in handles.into_iter().skip(start).take(PER_PAGE) {
                list = list.child(self.pin_row(id, w, cx))
            }
        } else {
            for row in &visible {
                list = list.child(self.record(row, cx))
            }
        }
        if n == 0 {
            let empty = match self.page {
                Page::Pins => "框选后点击图钉，或从剪贴板新建贴图",
                Page::Images => "完成截图后，可在这里复制、另存或贴到桌面",
                Page::Areas => "完成截图后，选区可以用来重新截取同一位置",
                Page::Closed => "关闭的贴图会在这里保留，私密贴图除外",
                Page::Stars => "点击截图或选区旁的星标，便于下次查找",
            };
            list = list
                .justify_center()
                .items_center()
                .gap(px(10.))
                .child(icon(if pins { "pin" } else { "history" }, TEAL, 28.))
                .child("这里还没有内容")
                .child(muted(empty))
                .child(
                    action("add", "capture", "区域截图", true).on_click(|_, _, cx| {
                        let _ = cx.global::<Core>().commands.try_send(Command::Capture);
                    }),
                );
        }
        let status = if !self.message.is_empty() {
            self.message.clone()
        } else if !cx.global::<History>().error.is_empty() {
            cx.global::<History>().error.clone()
        } else if !self.checked.is_empty() {
            "方向键整体移动  ·  Ctrl+A 全选  ·  Esc 取消选择  ·  锁定贴图保持不动".into()
        } else if pins {
            format!(
                "当前分组  {}     ·     点选左侧缩略图可多选，第一张作为对齐基准",
                cx.global::<Groups>().current
            )
        } else {
            "重截会回到现在的桌面，沿用原来的选区。".into()
        };
        surface(cx)
            .relative()
            .on_drop(crate::cards::files::dropped)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(titlebar("layers", "贴图与历史"))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .p(px(16.))
                    .gap(px(10.))
                    .child(self.navigation(cx))
                    .child(muted(status).w_full().truncate().flex_none())
                    .child(flat().flex_1().min_h_0().child(list))
                    .child(self.footer(n, cx)),
            )
            .when_some(self.sheet, |d, mode| d.child(self.sheet(mode, cx)))
    }
}
