use super::*;
fn section(label: &'static str) -> Div {
    flat().flex_none().p(px(15.)).gap(px(11.)).child(
        div()
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(label),
    )
}
fn line(text: &'static str) -> Div {
    row().gap(px(7.)).min_h(px(31.)).child(text).child(spacer())
}
pub(super) fn toggle(id: &'static str, text: &'static str, on: bool) -> Stateful<Div> {
    row()
        .id(id)
        .w_full()
        .cursor_pointer()
        .h(px(31.))
        .gap(px(6.))
        .child(text)
        .child(spacer())
        .child(
            row()
                .w(px(36.))
                .h(px(21.))
                .rounded_full()
                .bg(if on { rgb(0x088e78) } else { tone(0xc9d9df) })
                .px(px(3.))
                .when(on, |d| d.justify_end())
                .child(
                    div()
                        .size(px(15.))
                        .rounded_full()
                        .bg(rgb(WHITE))
                        .shadow_sm(),
                ),
        )
}
macro_rules! toggle {
    ($cx:expr,$self:ident,$field:ident,$title:expr) => {
        toggle(stringify!($field), $title, $self.draft.$field).on_click($cx.listener(
            |s, _, _, cx| {
                s.draft.$field = !s.draft.$field;
                cx.notify()
            },
        ))
    };
}
impl Preferences {
    fn general(&self, cx: &Context<Self>) -> Vec<Div> {
        let options = section("截图行为")
            .child(toggle!(cx, self, pointer, "截图时包含鼠标指针"))
            .child(toggle!(cx, self, copy_pin, "贴到桌面时同时复制到剪贴板"))
            .child(
                line("双击选区").child(
                    chip("double", "", self.draft.double_click.title(), true)
                        .child(icon("chevron-down", TEAL, 13.))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.draft.double_click = s.draft.double_click.next();
                            cx.notify()
                        })),
                ),
            )
            .child(
                line("中键点击").child(
                    chip("middle", "", self.draft.middle.title(), true)
                        .child(icon("chevron-down", TEAL, 13.))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.draft.middle = s.draft.middle.next();
                            cx.notify()
                        })),
                ),
            );
        let startup = section("桌面集成")
            .child(
                toggle("startup", "登录 X11 桌面时在后台启动", self.startup).on_click(cx.listener(
                    |s, _, _, cx| {
                        s.startup = !s.startup;
                        cx.notify()
                    },
                )),
            )
            .child(toggle!(
                cx,
                self,
                drag_to_capture,
                "按住 Ctrl + Shift，右键拖选截图"
            ))
            .child(
                toggle(
                    "nautilus",
                    "在 GNOME 文件管理器的「脚本」中显示贴图",
                    self.nautilus,
                )
                .on_click(cx.listener(|s, _, _, cx| {
                    s.nautilus = !s.nautilus;
                    cx.notify()
                })),
            )
            .child(muted(
                "选中本地图片后右键贴图。其他文件会合并为一张路径卡片。",
            ));
        vec![options, startup]
    }
    fn quick(&self, cx: &Context<Self>) -> Vec<Div> {
        let cfg = self.draft.launcher;
        let mut profiles = self.draft.profiles.clone();
        for (i, p) in profiles.iter_mut().enumerate() {
            p.name = self.fields.text(crate::workflow::FIELD + 2 * i, cx);
        }
        let card = section("桌面悬浮条")
            .child(
                toggle("bar-enable", "显示在其他窗口上方", cfg.enabled).on_click(cx.listener(
                    |s, _, _, cx| {
                        s.draft.launcher.enabled = !s.draft.launcher.enabled;
                        cx.notify()
                    },
                )),
            )
            .child(
                toggle("bar-compact", "精简模式，只保留第一个动作", cfg.compact).on_click(
                    cx.listener(|s, _, _, cx| {
                        s.draft.launcher.compact = !s.draft.launcher.compact;
                        cx.notify()
                    }),
                ),
            )
            .child(muted(
                "拖动左侧手柄换位置，右键收起或展开。截图、长图和录屏时自动隐藏。",
            ));
        let mut slots = row().gap(px(6.)).w_full();
        for (i, k) in cfg.entries.into_iter().enumerate() {
            let glyph = k.display().0;
            let name = k.label(&profiles, 10);
            slots = slots.child(
                dynamic(
                    ("slot", i),
                    glyph,
                    format!("{}    {name}", i + 1),
                    i == self.slot,
                )
                .flex_1()
                .border_1()
                .border_color(tone(if i == self.slot { TEAL } else { HAIR }))
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.slot = i;
                    cx.notify()
                })),
            );
        }
        let mut choices = row().gap(px(4.)).flex_wrap().w_full();
        for (i, k) in crate::launcher::Entry::ALL.into_iter().enumerate() {
            let glyph = k.display().0;
            let name = k.label(&profiles, 8);
            choices = choices.child(
                dynamic(("choice", i), glyph, name, k == cfg.entries[self.slot])
                    .w(px(if k.profile().is_some() { 104. } else { 83. }))
                    .px(px(5.))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.draft.launcher.assign(s.slot, k);
                        cx.notify()
                    })),
            );
        }
        let edit = section("按钮顺序")
            .child(slots)
            .child(muted(
                "先选择上方位置，再点下面的动作。已在使用的动作会互换位置。",
            ))
            .child(choices);
        vec![
            card,
            edit,
            muted("直接把图片或文件拖到悬浮条上即可贴图。主面板按 Ctrl+B 显示或隐藏。"),
        ]
    }
    fn keys(&self, cx: &Context<Self>) -> Vec<Div> {
        let mut presets = row().gap(px(6.));
        for (id, text, keys) in [
            ("default-keys", "默认", DEFAULT_KEYS),
            ("pixpin", "PixPin", PIX_KEYS),
        ] {
            presets = presets.child(chip(id, "", text, self.global_keys(cx) == keys).on_click(
                cx.listener(move |s, _, _, cx| {
                    for (i, value) in keys.iter().enumerate() {
                        s.fields.set(i, home::readable(value), cx)
                    }
                    s.message.clear();
                    cx.notify()
                }),
            ))
        }
        let global = section("全局快捷键")
            .child(
                row()
                    .gap(px(8.))
                    .child(muted("可直接输入 Ctrl+1，留空解除绑定"))
                    .child(spacer())
                    .child(presets),
            )
            .child(
                row()
                    .gap(px(9.))
                    .child(self.fields.field(0, "区域截图"))
                    .child(self.fields.field(1, "贴剪贴板"))
                    .child(self.fields.field(2, "恢复上张贴图")),
            );
        let mut tabs = row().gap(px(5.));
        for (id, label, mode) in [
            ("edit-keys", "截图标注", Scope::Editor),
            ("pin-keys", "桌面贴图", Scope::Pin),
        ] {
            tabs = tabs.child(
                chip(id, "", label, self.scope == mode).on_click(cx.listener(
                    move |s, _, _, cx| {
                        s.scope = mode;
                        s.reset_inputs(cx)
                    },
                )),
            );
        }
        let mut context = section("窗口内快捷键").child(tabs.child(spacer()).child(
            chip("reset-current", "reset", "恢复本页", false).on_click(cx.listener(
                |s, _, _, cx| {
                    for (id, _, _) in s.scope.actions() {
                        s.draft.shortcuts.remove(&s.scope.name(id));
                    }
                    s.reset_inputs(cx)
                },
            )),
        ));
        for pair in self.scope.actions().chunks(2) {
            let mut pair_row = row().gap(px(14.));
            for &(id, label, default) in pair {
                let current = self.scope.binding(id, default, &self.draft.shortcuts);
                let key = shortcuts::display(&current);
                let custom = self.draft.shortcuts.contains_key(&self.scope.name(id));
                pair_row = pair_row.child(
                    row()
                        .flex_1()
                        .gap(px(6.))
                        .child(label)
                        .child(spacer())
                        .child(
                            dynamic(id, "", key, custom)
                                .min_w(px(72.))
                                .max_w(px(138.))
                                .text_size(px(12.))
                                .border_1()
                                .border_color(tone(HAIR))
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    s.focus.focus(w, cx);
                                    s.recording = Some(id);
                                    s.message.clear();
                                    cx.notify()
                                })),
                        ),
                );
            }
            context = context.child(pair_row);
        }
        vec![global, context]
    }
    fn output(&self, cx: &Context<Self>) -> Vec<Div> {
        let mut formats = row().gap(px(3.));
        for fmt in crate::export::Format::ALL {
            formats = formats.child(
                chip(fmt.ext(), "", fmt.name(), self.draft.output.format == fmt)
                    .flex_1()
                    .px(px(3.))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.draft.output.format = fmt;
                        cx.notify()
                    })),
            )
        }
        let preview = self.draft.output.format;
        let settings = section("默认保存规则")
            .child(
                row().child(
                    self.fields
                        .field(3, "保存目录  ·  留空使用系统图片目录下的 NekoPix"),
                ),
            )
            .child(
                row()
                    .gap(px(8.))
                    .child(self.fields.field(4, "文件名模板"))
                    .child(
                        div()
                            .w(px(112.))
                            .child(self.fields.field(5, "有损质量 1–100")),
                    ),
            )
            .child(muted(
                "{date} 日期   {time} 时间   {ms} 毫秒   {w} 宽   {h} 高",
            ))
            .child(formats)
            .child(
                toggle(
                    "alpha",
                    "保留透明背景",
                    self.draft.output.transparent && preview.alpha(),
                )
                .when(!preview.alpha(), |d| d.opacity(0.5))
                .on_click(cx.listener(|s, _, _, cx| {
                    if s.draft.output.format.alpha() {
                        s.draft.output.transparent = !s.draft.output.transparent;
                        cx.notify()
                    }
                })),
            );
        let autosave = section("自动保存")
            .child(toggle!(
                cx,
                self,
                autosave,
                "复制、贴图或提字时自动保存当前截图"
            ))
            .child(muted(
                "私密模式跳过自动保存。同名文件会加序号，目录支持 ~/ 和日期占位符。",
            ));
        vec![settings, autosave]
    }

    fn route_settings(&self, cx: &Context<Self>) -> Vec<Div> {
        use crate::routes::{Folder, Keep, Route};
        let route = self.route;
        let i = 10 + 2 * route as usize;
        let current = self.draft.routes.get(&route).cloned().unwrap_or_default();
        let mut routes = div().flex().flex_col().gap(px(5.)).w_full();
        for chunk in Route::ALL.chunks(4) {
            let mut actions = row().gap(px(4.));
            for &kind in chunk {
                actions = actions.child(
                    dynamic(("route", kind as usize), "", kind.title(), kind == route)
                        .flex_1()
                        .px(px(2.))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.route = kind;
                            s.focus.focus(w, cx);
                            cx.notify();
                        })),
                );
            }
            routes = routes.child(actions);
        }
        let mut groups = row().gap(px(2.)).child(muted("子目录")).child(spacer());
        for (n, mode) in Folder::ALL.into_iter().enumerate() {
            groups = groups.child(
                dynamic(("folder", n), "", mode.label(), mode == current.folder).on_click(
                    cx.listener(move |s, _, _, cx| {
                        s.draft.routes.entry(route).or_default().folder = mode;
                        cx.notify()
                    }),
                ),
            );
        }
        let mut panel = flat()
            .p(px(14.))
            .gap(px(10.))
            .flex_none()
            .child(routes)
            .child(row().child(self.fields.field(i, "目录  ·  留空沿用文件保存设置")))
            .child(row().child(self.fields.field(
                i + 1,
                "文件名  ·  可用 {date}、{month}、{time}、{ms}、{w}、{h}、{ext}、{orientation}",
            )))
            .child(groups);
        if route.automatic() {
            let mut items = row().gap(px(3.)).child(muted("保留")).child(spacer());
            for (n, mode) in Keep::ALL.into_iter().enumerate() {
                items = items.child(
                    dynamic(("keep", n), "", mode.label(), mode == current.keep).on_click(
                        cx.listener(move |s, _, _, cx| {
                            s.draft.routes.entry(route).or_default().keep = mode;
                            cx.notify()
                        }),
                    ),
                )
            }
            panel = panel
                .child(items)
                .child(muted("仅整理本动作新建的自动副本。改过的文件会保留。"))
                .child(
                    toggle(
                        "route-auto",
                        "启用复制、贴图和提字时自动保存",
                        self.draft.autosave,
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.draft.autosave = !s.draft.autosave;
                        cx.notify()
                    })),
                );
        } else {
            panel = panel.child(muted(
                "此动作由你发起，不执行自动清理。相同文件名自动加序号。",
            ))
        }
        vec![panel]
    }
    fn privacy(&self, cx: &Context<Self>) -> Vec<Div> {
        let memory=section("历史记录")
   .child(toggle!(cx,self,remember,"在应用内保留截图、选区和关闭的贴图"))
   .child(row().gap(px(9.)).child(self.fields.field(6,"每类最多条数 1–200")).child(self.fields.field(7,"保留天数 0–365，0 不限时")))
   .child(toggle!(cx,self,persist_history,"在本机磁盘保留历史").when(!self.draft.remember,|d|d.opacity(0.6)))
   .child(muted("关闭磁盘历史后，退出即清空。只有新产生的历史会写入本机，不含可撤销的标注、底图和原文。收藏同样受上限和期限约束。"));
        let session=section("会话与私密模式")
   .child(toggle!(cx,self,auto_qr,"在本机自动检测选区和贴图中的二维码"))
   .child(toggle!(cx,self,auto_pin_ocr,"贴图后自动识别文字，拖选即可复制"))
   .child(toggle!(cx,self,restore_pins,"正常退出后，下次启动恢复桌面贴图"))
   .child(muted("恢复贴图需单独存储合成图像。可在贴图右键菜单中排除单张。"))
   .child(muted("按 Q 开启私密模式，跳过历史、自动保存和贴图自动识字。系统剪贴板管理器和其他截图程序仍可能保存内容。"));
        vec![memory, session]
    }
    fn look(&self, cx: &Context<Self>) -> Vec<Div> {
        let mut theme = line("主题");
        for (id, label, variant) in [
            ("auto", "跟随系统", Theme::System),
            ("light", "浅色", Theme::Light),
            ("dark", "深色", Theme::Dark),
        ] {
            theme = theme.child(chip(id, "", label, self.draft.theme == variant).on_click(
                cx.listener(move |s, _, _, cx| {
                    s.draft.theme = variant;
                    cx.notify()
                }),
            ))
        }
        let mut accents = line("边框颜色");
        for (i, color) in [0x2ed6b9u32, 0x2f99ff, 0x9959fd, 0xff574d, 0xf5ba32]
            .into_iter()
            .enumerate()
        {
            accents = accents.child(
                row()
                    .id(("accent", i))
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(tone(HAIR))
                    .cursor_pointer()
                    .size(px(24.))
                    .bg(rgb(color))
                    .when(color == self.draft.accent, |d| {
                        d.child(icon("check", WHITE, 16.))
                    })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.draft.accent = color;
                        cx.notify()
                    })),
            )
        }
        let mut dim = line("选区外暗度");
        for n in [20, 35, 51, 65, 80] {
            dim = dim.child(
                dynamic(
                    ("dim", n as usize),
                    "",
                    format!("{n}%"),
                    self.draft.dim == n as u8,
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.draft.dim = n as u8;
                    cx.notify()
                })),
            )
        }
        vec![
            section("界面").child(theme),
            self.anchor_settings(cx),
            section("选框").child(accents).child(dim),
            self.color_pairs(cx),
            self.color_picker(cx),
            self.pin_shadow_settings(cx),
        ]
    }
    fn color_pairs(&self, cx: &Context<Self>) -> Div {
        use crate::color::{DEFAULT_PAIR, FORMATS};
        let index = self.draft.active_color_pair;
        let count = self.draft.color_pairs.len();
        let pair = self.draft.color_pair();
        let groups = row()
            .gap(px(6.))
            .child(
                chip("pair-prev", "", "上一组", false)
                    .when(count == 1, |d| d.opacity(0.4).cursor_default())
                    .when(count > 1, |d| {
                        d.on_click(cx.listener(move |s, _, _, cx| {
                            s.draft.active_color_pair = (index + count - 1) % count;
                            cx.notify()
                        }))
                    }),
            )
            .child(format!("{} / {count}", index + 1))
            .child(
                chip("pair-next", "", "下一组", false)
                    .when(count == 1, |d| d.opacity(0.4).cursor_default())
                    .when(count > 1, |d| {
                        d.on_click(cx.listener(move |s, _, _, cx| {
                            s.draft.active_color_pair = (index + 1) % count;
                            cx.notify()
                        }))
                    }),
            )
            .child(spacer())
            .child(
                chip("pair-add", "plus", "新建组", false).on_click(cx.listener(|s, _, _, cx| {
                    s.draft.active_color_pair = s.draft.color_pairs.len();
                    s.draft.color_pairs.push(DEFAULT_PAIR);
                    s.color_slot = 0;
                    cx.notify()
                })),
            )
            .child(
                chip("pair-delete", "trash", "删除组", false)
                    .when(count == 1, |d| d.opacity(0.4).cursor_default())
                    .when(count > 1, |d| {
                        d.on_click(cx.listener(move |s, _, _, cx| {
                            s.draft.color_pairs.remove(index);
                            s.draft.active_color_pair = index.min(count - 2);
                            cx.notify()
                        }))
                    }),
            );
        let [_, r, g, b] = self.draft.accent.to_be_bytes();
        let template = self.fields.text(8, cx);
        let mut slots = row().w_full().gap(px(8.));
        for (i, f) in pair.into_iter().enumerate() {
            let active = self.color_slot == i;
            slots = slots.child(
                div()
                    .id(("color-slot", i))
                    .flex_1()
                    .min_w_0()
                    .p(px(9.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(tone(if active { TEAL } else { HAIR }))
                    .bg(tone(if active { GREEN } else { WHITE }))
                    .cursor_pointer()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                        "{}　{}",
                        i + 1,
                        f.name()
                    )))
                    .child(
                        div()
                            .truncate()
                            .child(f.value([r, g, b], (320, 180), &template)),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.color_slot = i;
                        cx.notify()
                    })),
            );
        }
        let mut formats = div().flex().flex_col().gap(px(3.));
        for (j, chunk) in FORMATS.chunks(5).enumerate() {
            let mut line = row().w_full().gap(px(4.));
            for (i, &f) in chunk.iter().enumerate() {
                line = line.child(
                    dynamic(
                        ("pair-format", j * 5 + i),
                        "",
                        f.name(),
                        f == pair[self.color_slot],
                    )
                    .flex_1()
                    .min_w_0()
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let pair = &mut s.draft.color_pairs[s.draft.active_color_pair];
                        if pair[1 - s.color_slot] == f {
                            pair.swap(0, 1);
                        } else {
                            pair[s.color_slot] = f;
                        }
                        cx.notify();
                    })),
                );
            }
            formats = formats.child(line);
        }
        section("Shift 切换组")
            .child(groups)
            .child(slots)
            .child(formats)
            .child(muted(
                "点选上方一项，再选格式。选中另一项的格式可对调顺序。应用后使用当前组。",
            ))
    }
    fn color_picker(&self, cx: &Context<Self>) -> Div {
        use crate::color::{FORMATS, Format};
        let current = self.draft.color_format;
        let key = Scope::Editor.binding("color", "c", &self.draft.shortcuts);
        let [a, b] = self.draft.color_pair().map(Format::name);
        let hint = if key.is_empty() {
            format!("轻按 Shift 切换 {a} 和 {b}。可在快捷键设置中绑定「复制色值」。")
        } else {
            format!(
                "轻按 Shift 切换 {a} 和 {b}，按 {} 复制色值。关闭后可按住 Alt 查看。",
                home::readable(&key)
            )
        };
        let mut formats = div().flex().flex_col().gap(px(3.));
        for group in FORMATS.chunks(5) {
            let mut line = row().w_full().gap(px(4.));
            for &f in group {
                line = line.child(
                    chip(f.name(), "", f.name(), current == f)
                        .flex_1()
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.draft.color_format = f;
                            cx.notify();
                        })),
                );
            }
            formats = formats.child(line);
        }
        let [_, r, g, b] = self.draft.accent.to_be_bytes();
        let template = self.fields.text(8, cx);
        let example = current.value([r, g, b], (320, 180), &template);
        let preview = row()
            .w_full()
            .gap(px(9.))
            .p(px(9.))
            .rounded(px(7.))
            .bg(tone(HOVER))
            .child(muted("复制预览"))
            .child(
                div()
                    .flex_none()
                    .size(px(16.))
                    .rounded(px(4.))
                    .bg(rgb(self.draft.accent)),
            )
            .child(div().flex_1().min_w_0().truncate().child(example));
        section("取色器 · 初始格式")
            .child(toggle!(cx, self, auto_lens, "截图时自动显示放大镜和色值"))
            .child(muted(hint))
            .child(formats)
            .child(preview)
            .when(current == Format::Rgba, |d| {
                d.child(muted("屏幕像素已合成，透明通道固定为 1。"))
            })
            .when(current == Format::Cmyk, |d| {
                d.child(muted("CMYK 为近似值，未使用印刷色彩配置。"))
            })
            .when(
                current == Format::Custom
                    || self.draft.color_pair().contains(&Format::Custom)
                    || template.trim().is_empty()
                    || template.len() > 180,
                |d| {
                    d.child(row().child(self.fields.field(8, "自定义模板")))
                        .child(muted("可用 {hex}  {hex_lower}  {r}  {g}  {b}  {x}  {y}"))
                },
            )
    }
    fn backup(&self, cx: &Context<Self>) -> Vec<Div> {
        let mut buttons = row().gap(px(8.));
        for (id, label, read) in [
            ("upload", "载入设置", true),
            ("download", "导出草稿", false),
        ] {
            buttons = buttons.child(action(id, id, label, false).bg(tone(HOVER)).on_click(
                cx.listener(move |s, _, _, cx| {
                    let result = s.transfer(read, cx);
                    s.notify(result, cx)
                }),
            ))
        }
        vec![section("本机配置文件").child(row().child(self.fields.field(9,"JSON 文件路径"))).child(buttons)
   .child(muted("导出当前草稿，包含快捷键、输出目录和截图预设。不含图像、历史、模型凭据或登录自启动。"))
   .child(muted("仅导入你信任的配置。载入后先检查全局快捷键、自动保存和历史选项，点击应用才会生效。")),
   section("恢复默认").child(muted("恢复全部偏好和默认快捷键。已另存的图片、视频和文档会保留。")).child(row().child(action("defaults","reset","恢复默认值",false).bg(tone(HOVER)).on_click(cx.listener(|s,_,w,cx|{s.prompt=Some(Prompt::Reset);s.focus.focus(w,cx);cx.notify()}))))]
    }
    fn alert(&self, cx: &Context<Self>) -> Div {
        let mut body = card().w(px(352.));
        if let Some(prompt) = self.prompt {
            let (title, detail, confirm) = match prompt {
                Prompt::Reset => ("载入默认设置？", "当前草稿将被默认值替换。", "载入默认"),
                Prompt::Discard => ("放弃未应用的修改？", "关闭后将丢失本次变更。", "放弃修改"),
                Prompt::Cleanup(false) => (
                    "启用自动副本整理？",
                    "今后只跟踪选定动作新建的自动副本，超出保留范围且未改动的文件将移入系统回收站。手动保存的文件不参与。",
                    "启用整理",
                ),
                Prompt::Cleanup(true) => (
                    "更改历史与自动副本？",
                    "将清除不再保留的应用历史。今后超出保留范围且未改动的自动副本将移入系统回收站。手动保存的文件不参与。",
                    "继续应用",
                ),
                Prompt::Clear => (
                    "减少保留的历史？",
                    "超出新范围的记录会被删除。停用磁盘历史将删除已缓存的历史文件。",
                    "继续应用",
                ),
            };
            body = body.child(heading("privacy", title)).child(detail).child(
                row()
                    .justify_end()
                    .gap(px(6.))
                    .child(
                        action("no", "", "返回", false)
                            .on_click(cx.listener(|s, _, _, cx| s.reset_inputs(cx))),
                    )
                    .child(
                        action("ok", "check", confirm, false)
                            .on_click(cx.listener(|s, _, w, cx| s.commit(w, cx))),
                    ),
            );
        } else if let Some(id) = self.recording {
            let (_, name, def) = self
                .scope
                .actions()
                .into_iter()
                .find(|(v, _, _)| *v == id)
                .unwrap_or(("workflow", "组合动作", ""));
            body = body
                .child(heading("keyboard", "按下新的快捷键"))
                .child(if id == "workflow" {
                    "全局组合动作建议使用 Ctrl + Alt 加字母".to_owned()
                } else {
                    format!(
                        "「{name}」  默认  {}",
                        shortcuts::display(&def.to_ascii_lowercase())
                    )
                })
                .child(muted("Esc 取消，Delete 清除绑定"))
                .child(
                    row()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            action("cancel", "", "取消", false)
                                .on_click(cx.listener(|s, _, _, cx| s.reset_inputs(cx))),
                        )
                        .child(
                            action(
                                "reset",
                                "reset",
                                if id == "workflow" {
                                    "清除"
                                } else {
                                    "用默认键"
                                },
                                true,
                            )
                            .on_click(cx.listener(
                                move |s, _, _, cx| s.record(id, def.to_ascii_lowercase(), cx),
                            )),
                        ),
                );
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x13273760))
            .child(body)
    }
}
impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut nav = div()
            .w(px(148.))
            .h_full()
            .bg(tone(WHITE))
            .border_r_1()
            .border_color(tone(HAIR))
            .flex_none()
            .p(px(10.))
            .pt(px(14.))
            .pb(px(7.))
            .flex()
            .flex_col()
            .gap(px(5.));
        for (i, (page, glyph, label)) in [
            (Page::General, "settings", "常规"),
            (Page::Keys, "keyboard", "快捷键"),
            (Page::Tools, "grid", "工具栏"),
            (Page::Output, "save", "文件保存"),
            (Page::Privacy, "privacy", "历史与隐私"),
            (Page::Look, "sun", "外观与取色"),
            (Page::Backup, "folder", "配置备份"),
            (Page::Routes, "layers", "分动作保存"),
            (Page::Quick, "grip", "悬浮条"),
            (Page::Actions, "play", "组合动作"),
            (Page::PinMenu, "list", "贴图菜单"),
        ]
        .into_iter()
        .enumerate()
        {
            nav = nav.child(
                dynamic(("page", i), glyph, label, self.page == page)
                    .h(px(34.))
                    .flex_none()
                    .justify_start()
                    .gap(px(8.))
                    .on_click(cx.listener(move |s, _, w, cx| s.switch(page, w, cx))),
            );
        }
        let sections = match self.page {
            Page::General => self.general(cx),
            Page::Quick => self.quick(cx),
            Page::Actions => self.actions(cx),
            Page::PinMenu => self.pin_menu(cx),
            Page::Keys => self.keys(cx),
            Page::Tools => self.toolbar(cx),
            Page::Output => self.output(cx),
            Page::Routes => self.route_settings(cx),
            Page::Privacy => self.privacy(cx),
            Page::Look => self.look(cx),
            Page::Backup => self.backup(cx),
        };
        let header = row()
            .h(px(52.))
            .flex_none()
            .bg(tone(WHITE))
            .border_b_1()
            .border_color(tone(HAIR))
            .px(px(14.))
            .child(
                heading("settings", "偏好设置")
                    .h_full()
                    .flex_1()
                    .child(spacer())
                    .child(muted(concat!("NekoPix  ", env!("CARGO_PKG_VERSION"))).mr(px(12.)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            )
            .child(
                action("dismiss", "close", "", false)
                    .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
            );
        surface(cx)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::order_motion))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::order_drop))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::order_drop))
            .relative()
            .child(header)
            .child(
                row()
                    .min_h_0()
                    .flex_1()
                    .w_full()
                    .child(nav.id("pages").overflow_y_scroll())
                    .child(
                        div()
                            .id(("settings", self.page as usize))
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .p(px(15.))
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .children(sections),
                    ),
            )
            .child(
                row()
                    .h(px(58.))
                    .flex_none()
                    .gap(px(6.))
                    .px(px(15.))
                    .bg(tone(WHITE))
                    .border_t_1()
                    .border_color(tone(HAIR))
                    .child(
                        muted(if self.message.is_empty() {
                            if self.page == Page::Tools {
                                "拖动图标或列表排序，点铅笔改名。Ctrl+S 保存。"
                            } else {
                                "修改后点击应用，Ctrl+S 也可保存。"
                            }
                            .to_owned()
                        } else {
                            self.message.clone()
                        })
                        .when(self.error, |d| d.text_color(tone(0xb54129)))
                        .flex_1()
                        .line_clamp(2),
                    )
                    .child(
                        action("cancel", "", "取消", false)
                            .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
                    )
                    .child(
                        action("ok", "check", "应用", false)
                            .px(px(16.))
                            .on_click(cx.listener(|s, _, w, cx| s.commit(w, cx))),
                    ),
            )
            .when(self.rename.is_some(), |d| d.child(self.rename_view(cx)))
            .when(self.prompt.is_some() || self.recording.is_some(), |d| {
                d.child(self.alert(cx))
            })
    }
}

impl Preferences {
    fn actions(&self, cx: &Context<Self>) -> Vec<Div> {
        use crate::workflow::{FIELD, Pick, Step};
        let index = self.profile;
        let slot = FIELD + 2 * index;
        let p = &self.draft.profiles[index];
        let mut tabs = row().gap(px(4.)).w_full();
        for i in 0..crate::workflow::COUNT {
            tabs = tabs.child(
                dynamic(
                    ("profile", i),
                    "",
                    format!(
                        "{}  {}",
                        i + 1,
                        self.fields
                            .text(FIELD + 2 * i, cx)
                            .chars()
                            .take(5)
                            .collect::<String>()
                    ),
                    index == i,
                )
                .px(px(4.))
                .text_size(px(12.))
                .flex_1()
                .on_click(cx.listener(move |s, _, w, cx| {
                    s.profile = i;
                    s.reset_inputs(cx);
                    s.focus.focus(w, cx)
                })),
            );
        }
        let mut scope = row().gap(px(3.)).w_full().child(muted("范围").mr(px(7.)));
        for pick in [Pick::Area, Pick::Screen, Pick::Last, Pick::Preset] {
            scope = scope.child(
                dynamic(("pick", pick as usize), "", pick.title(), p.pick == pick)
                    .flex_1()
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.draft.profiles[index].pick = pick;
                        if pick == Pick::Area {
                            s.draft.profiles[index].now = false
                        }
                        cx.notify()
                    })),
            );
        }
        let before = flat()
            .flex_none()
            .p(px(12.))
            .gap(px(8.))
            .child(tabs)
            .child(
                row()
                    .gap(px(10.))
                    .child(self.fields.field(slot, "名称"))
                    .child(self.fields.field(slot + 1, "全局快捷键，留空可禁用"))
                    .child(
                        action("key", "keyboard", "录入", true)
                            .mt(px(20.))
                            .on_click(cx.listener(|s, _, w, cx| {
                                s.focus.focus(w, cx);
                                s.recording = Some("workflow");
                                cx.notify()
                            })),
                    ),
            )
            .child(scope)
            .child(
                row()
                    .gap(px(16.))
                    .w_full()
                    .child(
                        toggle("skip", "立即执行", p.now)
                            .flex_1()
                            .when(p.pick == Pick::Area, |d| d.opacity(0.48))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                let p = &mut s.draft.profiles[index];
                                if p.pick != Pick::Area {
                                    p.now = !p.now;
                                    s.message = if p.now {
                                        "热键触发后立即执行，跳过标注和确认。".into()
                                    } else {
                                        String::new()
                                    }
                                } else {
                                    s.message = "框选模式需要按 Enter 确认。".into();
                                }
                                s.error = false;
                                cx.notify()
                            })),
                    )
                    .child(toggle("private", "私密模式", p.private).flex_1().on_click(
                        cx.listener(move |s, _, _, cx| {
                            let p = &mut s.draft.profiles[index];
                            p.private = !p.private;
                            s.message = "私密模式跳过历史记录，选中的保存步骤仍会写入文件。".into();
                            s.error = false;
                            cx.notify()
                        }),
                    )),
            );
        let mut sequence = row().gap(px(3.)).w_full().min_h(px(34.));
        for (i, op) in p.steps.iter().enumerate() {
            let (glyph, title) = op.display();
            sequence = sequence.child(
                row()
                    .gap(px(4.))
                    .px(px(6.))
                    .h(px(32.))
                    .min_w_0()
                    .flex_1()
                    .rounded(px(7.))
                    .bg(tone(GREEN))
                    .text_color(tone(TEAL))
                    .text_size(px(12.))
                    .child(icon(glyph, TEAL, 14.))
                    .child(div().flex_1().truncate().child(title))
                    .child(
                        dynamic(("remove-step", i), "close", "", true)
                            .min_w(px(16.))
                            .px_0()
                            .h(px(23.))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                let steps = &mut s.draft.profiles[index].steps;
                                if i < steps.len() {
                                    steps.remove(i);
                                }
                                cx.notify()
                            })),
                    ),
            );
            if i + 1 < p.steps.len() {
                sequence = sequence.child(
                    dynamic(("swap", i), "swap", "", false)
                        .min_w(px(20.))
                        .px(px(1.))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            let v = &mut s.draft.profiles[index].steps;
                            if i + 1 < v.len() {
                                v.swap(i, i + 1);
                            }
                            cx.notify()
                        })),
                )
            }
        }
        if p.steps.is_empty() {
            sequence = sequence.child(muted("点击下方操作，按添加顺序执行"));
        }
        let mut choices = row().gap(px(3.)).w_full().flex_wrap();
        for k in Step::ALL {
            let (glyph, label) = k.display();
            choices = choices.child(
                dynamic(("step", k as usize), glyph, label, p.steps.contains(&k))
                    .px(px(7.))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.draft.profiles[index].toggle(k);
                        cx.notify()
                    })),
            );
        }
        let after = flat()
            .flex_none()
            .p(px(12.))
            .gap(px(9.))
            .child(
                row()
                    .gap(px(7.))
                    .child(heading("play", "执行顺序"))
                    .child(spacer())
                    .child(muted("点中间的图标交换相邻步骤")),
            )
            .child(sequence)
            .child(choices)
            .child(muted(
                "图片和文字共用剪贴板。保存采用截图目录和格式，每次只执行一次。",
            ));
        let execute = row()
            .w_full()
            .gap(px(8.))
            .child(
                muted("可用快捷键、悬浮条或命令行运行。")
                    .flex_1()
                    .truncate(),
            )
            .child(
                action("apply-run", "play", "应用并运行", true).on_click(cx.listener(
                    move |s, _, w, cx| {
                        if let Err(e) = s.apply(false, w, cx) {
                            s.notify(Err(e), cx);
                            return;
                        }
                        if s.prompt.is_some() {
                            return;
                        }
                        let tx = cx.global::<Core>().commands.clone();
                        cx.spawn(async move |_, cx| {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(180))
                                .await;
                            let _ = tx.try_send(crate::Command::Workflow(
                                crate::workflow::Request::slot(index),
                            ));
                        })
                        .detach();
                    },
                )),
            );
        vec![before, after, execute]
    }
}
