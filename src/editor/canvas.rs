use super::*;

fn layer(x: f32, y: f32, w: f32, h: f32) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w.max(0.)))
        .h(px(h.max(0.)))
}
fn badge() -> Div {
    row()
        .text_color(rgb(WHITE))
        .text_size(px(12.))
        .bg(rgba(0x131e2bf5))
        .rounded(px(7.))
        .shadow_sm()
        .gap(px(8.))
        .px(px(10.))
        .h(px(28.))
}
impl Editor {
    fn update_preview(&mut self, r: Rect, win: &mut Window) {
        if let Some((_, img)) = self.patch.take() {
            let _ = win.drop_image(img);
        }
        if matches!(self.drag, Some(Drag::Draw))
            && self.owner.is_none()
            && self.cut.is_none()
            && i64::from(r.w) * i64::from(r.h) > 350_000
            && (self.marks.get(0).is_none() || self.marked.is_some())
            && let Some(part) = self.marks.preview_region(self.local_area())
        {
            let region = Rect::new(r.x + part.x, r.y + part.y, part.w, part.h);
            let mut preview = region.crop(&self.base);
            let mut strokes = self.marks.snapshot();
            strokes.translate((-part.x, -part.y));
            strokes.paint(&mut preview);
            self.patch = Some((region, texture(preview)));
            return;
        }
        if let Some(img) = self.marked.take() {
            let _ = win.drop_image(img);
        }
        if self.cut.is_some() || !self.marks.is_empty() {
            let mut preview = self.region_image();
            if self.cut.is_some() {
                checker(&mut preview)
            }
            self.marked = Some(texture(preview))
        }
    }
    // Popups following the pointer belong to that monitor, even when
    // the selected rectangle is anchored on a different one.
    fn monitor_at(&self, v: View, p: Pos) -> (f32, f32, f32, f32) {
        if self.owner.is_none() && self.targets.screens.len() > 1 {
            v.rect(self.targets.monitor(p, self.area()))
        } else {
            (0., 0., v.w, v.h)
        }
    }
    fn lens(&self, v: View, prefs: &Prefs) -> Div {
        let (x, y) = self.pointer;
        let (mx, my) = v.pos((x, y));
        let (sx, sy, sw, sh) = self.monitor_at(v, self.pointer);
        let left = if mx + 267. > sx + sw {
            mx - 265.
        } else {
            mx + 18.
        };
        let top = if my + 242. > sy + sh {
            my - 240.
        } else {
            my + 18.
        };
        let lens = div()
            .absolute()
            .left(px(left.clamp(sx + 2., (sx + sw - 249.).max(sx + 2.))))
            .top(px(top.clamp(sy + 2., (sy + sh - 222.).max(sy + 2.))))
            .w(px(247.))
            .bg(rgb(0x152332))
            .rounded(px(10.))
            .overflow_hidden()
            .text_size(px(12.))
            .text_color(rgb(WHITE))
            .shadow_lg();
        // A single canvas keeps 171 grid cells out of GPUI's layout tree.
        let samples: [[u8; 3]; 19 * 9] = std::array::from_fn(|i| {
            self.sample((x + (i % 19) as i32 - 9, y + (i / 19) as i32 - 4))
        });
        let grid = gpui::canvas(
            |_, _, _| (),
            move |bounds, _, win, _| {
                for (i, [r, g, b]) in samples.into_iter().enumerate() {
                    let (col, row) = (i % 19, i / 19);
                    let origin =
                        bounds.origin + point(px((13 * col) as f32), px((13 * row) as f32));
                    let (stroke, ink) = if col == 9 && row == 4 {
                        let luma = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b);
                        (2., rgb(if luma > 135_000 { 0x0b1622 } else { WHITE }))
                    } else if col == 9 || row == 4 {
                        (1., rgba(0x12bd9d66))
                    } else {
                        (1., rgba(0x16222b22))
                    };
                    win.paint_quad(quad(
                        Bounds::new(origin, size(px(13.), px(13.))),
                        px(0.),
                        rgb(u32::from_be_bytes([0, r, g, b])),
                        px(stroke),
                        ink,
                        BorderStyle::Solid,
                    ));
                }
            },
        )
        .w_full()
        .h(px(117.))
        .flex_none();
        let lens = lens.child(grid);
        let passive = self.preview_lens();
        let [r, g, b] = self.sample(self.pointer);
        lens.child(
            row()
                .py(px(6.))
                .px(px(9.))
                .gap(px(6.))
                .child(
                    div()
                        .size(px(14.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(rgba(0xffffff50))
                        .bg(rgb(u32::from_be_bytes([0, r, g, b]))),
                )
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.value()),
                ),
        )
        .child(
            row()
                .justify_between()
                .px(px(9.))
                .pb(px(8.))
                .text_size(px(11.))
                .text_color(rgb(0xc1d3df))
                .child(format!("{x}, {y}"))
                .child(
                    if passive || matches!(self.picker, Some(Picker::Clipboard)) {
                        format!(
                            "{} · Shift 切到 {}",
                            self.format.name(),
                            self.format.quick_toggle(prefs.color_pair()).name()
                        )
                    } else {
                        format!("{} · 滚轮 / Tab", self.format.name())
                    },
                ),
        )
        .when(passive, |d| {
            let key = crate::shortcuts::Scope::Editor.binding("color", "c", &prefs.shortcuts);
            let label = if key.is_empty() {
                "Alt + 滚轮切换格式".into()
            } else {
                format!(
                    "{}  复制{}",
                    crate::shortcuts::display(&key),
                    if self.format == Format::Point {
                        "坐标"
                    } else {
                        "色值"
                    }
                )
            };
            d.child(
                row()
                    .h(px(29.))
                    .px(px(9.))
                    .gap(px(6.))
                    .border_t_1()
                    .border_color(rgba(0xffffff22))
                    .text_color(rgb(0x98efd9))
                    .child(icon("eyedropper", 0x98efd9, 14.))
                    .child(label)
                    .child(spacer())
                    .child(div().text_color(rgb(0xc1d3df)).child("拖动框选")),
            )
        })
        .when_some(self.picker, |d, picker| {
            d.child(
                row()
                    .border_t_1()
                    .border_color(rgba(0xffffff22))
                    .px(px(9.))
                    .h(px(30.))
                    .gap(px(6.))
                    .text_size(px(12.))
                    .text_color(rgb(0x98efd9))
                    .child(icon("eyedropper", 0x98efd9, 14.))
                    .child(match picker {
                        Picker::Clipboard if self.format == Format::Point => "单击或 C 复制坐标",
                        Picker::Clipboard => "单击或 C 复制色值",
                        Picker::Ink(_) => "单击应用颜色",
                    })
                    .child(spacer())
                    .child(div().text_color(rgb(0xc1d3df)).child("Esc 取消")),
            )
        })
    }
    fn bounds_overlay(&self, v: View, r: Rect, prefs: &Prefs) -> Div {
        let (x, y, w, h) = v.rect(r);
        let mut nodes = div().absolute().inset_0();
        let dim = 0x070e1d00 + (u32::from(prefs.dim) * 255 / 100);
        for (l, t, d, b) in [
            (0., 0., v.w, y),
            (0., y + h, v.w, v.h - y - h),
            (0., y, x, h),
            (x + w, y, v.w - x - w, h),
        ] {
            nodes = nodes.child(layer(l, t, d, b).bg(rgba(dim)))
        }
        nodes = nodes.child(
            layer(x - 1., y - 1., w + 2., h + 2.)
                .border_2()
                .border_color(rgb(prefs.accent)),
        );
        if (self.selected.is_some() || self.candidate_handle().is_some()) && self.resizable() {
            for (i, p) in r.anchors().into_iter().enumerate() {
                if prefs.anchors.visible(i) {
                    nodes = nodes.child(prefs.anchors.marker(prefs.handles, v.pos(p)));
                }
            }
        }
        if let Some(i) = self.picked
            && let Some(b) = self.marks.bounds(i)
        {
            let (x, y, w, h) = v.rect(Rect::new(r.x + b.x, r.y + b.y, b.w, b.h));
            nodes = nodes.child(
                layer(x - 3., y - 3., w + 6., h + 6.)
                    .border_1()
                    .rounded(px(2.))
                    .border_color(rgba(0x2485ffcc)),
            );
            for (dx, dy) in self.marks.handles(i) {
                let (ax, ay) = v.pos((r.x + dx, r.y + dy));
                nodes = nodes.child(
                    layer(ax - 4.5, ay - 4.5, 9., 9.)
                        .bg(rgb(WHITE))
                        .border_2()
                        .border_color(rgb(0x2485ff))
                        .rounded_full(),
                )
            }
        }
        nodes
    }
    fn size_tag(&self, v: View, r: Rect, cx: &Context<Self>) -> Div {
        let ((sx, sy), v, (x, y, w, h)) = self.selection_bounds(v, r);
        let tag_width = if self.probe.found { 360. } else { 275. };
        let mut left = x.clamp(6., (v.w - tag_width).max(6.));
        let mut top = if y >= 38. { y - 36. } else { y + 9. };
        if self.selected.is_some() && self.drag.is_none() && y >= 38. {
            let prefs = cx.global::<Prefs>();
            let outputs = crate::shortcuts::outputs(prefs, self.owner.is_some());
            let toolbar::Layout {
                width: bw,
                height: bh,
                ..
            } = toolbar::Layout::new(v.w, prefs, &outputs);
            let toolbar_x = (x + w - bw).clamp(6., (v.w - bw - 6.).max(6.));
            // At the bottom edge the toolbar moves above the selection.
            // Keep the clickable dimensions and QR action out of its way.
            if y + h + bh + 17. > v.h && y >= bh + 17. && left + tag_width > toolbar_x {
                if y + h + 42. <= v.h {
                    top = y + h + 8.;
                } else if x + w + tag_width + 16. <= v.w {
                    left = x + w + 10.;
                    top = y;
                } else if x >= tag_width + 16. {
                    left = x - tag_width - 10.;
                    top = y;
                } else {
                    top = y + 9.;
                }
            }
        }
        let mut tag = badge()
            .child(
                div()
                    .text_color(rgb(0xadbdc9))
                    .child(format!("{}, {}", r.x, r.y)),
            )
            .child(div().h(px(13.)).w(px(1.)).bg(rgba(0xffffff35)))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("{} × {} px", r.w, r.h)),
            );
        if self.spec.private {
            tag = tag.child(icon("privacy", 0x9ce7cb, 15.)).child("私密")
        }
        if self.ratio.is_some() {
            tag = tag.child(icon("lock", 0x9ce7cb, 14.))
        }
        if self.selected.is_none() {
            tag = tag.child(self.targets.scope.name())
        }
        if self.crop {
            tag = tag.child("裁剪")
        }
        if self.audit.is_none() && self.selected.is_some() && self.drag.is_none() {
            tag = tag.child(icon("size", 0xade9df, 15.));
        }
        let mut outer = row()
            .gap(px(5.))
            .absolute()
            .left(px(sx + left))
            .top(px(sy + top.min((v.h - 32.).max(0.))));
        if self.selected.is_some() && self.drag.is_none() {
            outer = outer.child(
                tag.id("adjust-size")
                    .occlude()
                    .hover(|s| s.bg(rgb(TEAL)))
                    .cursor_pointer()
                    .on_click(cx.listener(|s, _, win, cx| s.act("size", win, cx))),
            );
            if self.probe.found {
                outer = outer.child(
                    action("inspect", "scan", "", true)
                        .on_hover(self.hint("发现二维码", "Ctrl+K", cx))
                        .h(px(28.))
                        .occlude()
                        .on_click(cx.listener(|s, _, w, cx| s.act("scan", w, cx))),
                );
            }
        } else {
            outer = outer.child(tag)
        }
        outer
    }
}

impl Render for Editor {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let v = self.view(win);
        self.scale = v.scale;
        let r = self.selected.unwrap_or_else(|| self.candidate());
        let (x, y, w, h) = v.rect(r);
        if self.dirty || self.selected.is_none() {
            self.probe = Default::default();
        }
        let waiting = self.preview.is_some()
            && !self.interactive
            && !self.magnify
            && self.selected.is_none()
            && self.drag.is_none();
        if !waiting && let Some((frame, _)) = &self.partial {
            frame.prefetch(frame.area(), cx.background_executor());
        }
        if !waiting
            && let Some(frame) = self.preview.take()
            && let Err(err) = frame.finish()
        {
            win.remove_window();
            cx.defer(move |cx| crate::report(format!("截图渲染器无法启动  {err}"), cx));
            return div();
        }
        if !waiting && !self.load_desktop(win, cx) {
            return div();
        }
        if self.cutting.is_some() {
            return self.cut_view(v, cx);
        }
        if self.selected.is_some() && self.drag.is_none() && self.entry.is_none() {
            self.probe.schedule(
                &self.base,
                r,
                &self.marks,
                self.cut.as_ref().map(|s| &s.matte),
                |s| &mut s.probe,
                cx,
            );
        }
        if self.dirty {
            self.update_preview(r, win);
            self.dirty = false;
        }
        let (left, top, iw, ih) = v.rect(self.area());
        let mut canvas = div().absolute().inset_0();
        if !waiting {
            canvas = canvas.bg(rgb(0x212934)).child(
                layer(left, top, iw, ih).child(
                    img(self.base_texture())
                        .size_full()
                        .object_fit(ObjectFit::Fill),
                ),
            );
        }
        if let Some(preview) = &self.marked {
            canvas = canvas.child(
                layer(x, y, w, h)
                    .child(img(preview.clone()).size_full().object_fit(ObjectFit::Fill)),
            )
        }
        if let Some((rect, patch)) = &self.patch {
            let (x, y, w, h) = v.rect(*rect);
            canvas = canvas.child(
                layer(x, y, w, h).child(img(patch.clone()).size_full().object_fit(ObjectFit::Fill)),
            );
        }
        if !waiting && self.picker.is_none() {
            canvas = canvas.child(self.bounds_overlay(v, r, cx.global::<Prefs>()));
        }
        let mut root = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .font_family(crate::ui::font(cx))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(|s, e: &KeyUpEvent, _, cx| {
                if e.keystroke.key == "space" && s.pan.is_some() {
                    s.end_pan();
                    cx.notify();
                }
                if !e.keystroke.modifiers.alt && e.keystroke.key == "alt" {
                    s.magnify = s.picker.is_some();
                    cx.notify()
                }
            }))
            .on_modifiers_changed(cx.listener(|s, e: &ModifiersChangedEvent, _, cx| {
                // Switch on release only. A chord or a mouse gesture using
                // Shift cancels the pending tap (including Ctrl+Shift+C).
                let mods = e.modifiers;
                let eligible = s.preview_lens() || matches!(s.picker, Some(Picker::Clipboard));
                if mods.shift && !s.shift_down {
                    s.format_shift = eligible && mods.number_of_modifiers() == 1;
                } else if !mods.shift || mods.number_of_modifiers() > 1 {
                    if s.format_shift && !mods.modified() && eligible {
                        s.format = s.format.quick_toggle(cx.global::<Prefs>().color_pair());
                    }
                    s.format_shift = false;
                }
                s.shift_down = mods.shift;
                s.magnify = s.picker.is_some() || mods.alt;
                if matches!(
                    s.drag,
                    Some(Drag::Select(..) | Drag::Size(..) | Drag::Move(..))
                ) {
                    s.move_drag(e.modifiers.shift, e.modifiers.alt);
                }
                cx.notify()
            }))
            .child(
                canvas
                    .cursor(self.cursor())
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::down))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|s, _, win, cx| s.back(win, cx)),
                    )
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(|s, _, w, cx| {
                            if s.picker.is_none() {
                                s.act(cx.global::<Prefs>().middle.command(), w, cx)
                            }
                        }),
                    )
                    .on_scroll(cx.listener(Self::scroll))
                    .on_mouse_move(cx.listener(Self::track))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::up)),
            );
        if waiting {
            return root;
        }
        if self.picker.is_none() && (!self.hidden || self.drag.is_some()) {
            root = root.child(self.size_tag(v, r, cx))
        }
        if self.audit.is_some() {
            return root.child(self.audit_overlay(v, r, cx));
        }
        if self.quick_read.is_some() {
            return root.child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(rgba(0x17273344))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        panel()
                            .child(icon("ocr", TEAL, 18.))
                            .child("正在本地提字…")
                            .child(action("stop-read", "close", "取消", false).on_click(
                                cx.listener(|s, _, _, cx| {
                                    s.quick_read = None;
                                    s.notice.clear();
                                    cx.notify()
                                }),
                            )),
                    ),
            );
        }
        if let Some(sheet) = &self.codes {
            return root.child(sheet.clone());
        }
        if let Some(form) = &self.saving {
            return root.child(form.clone());
        }
        if self.beauty.is_some() {
            return root.child(self.beauty_view(v, cx));
        }
        if let Some(entry) = &self.entry {
            let anchor = (r.x + entry.at.0, r.y + entry.at.1);
            let at = v.pos(anchor);
            let (sx, sy, sw, sh) = self.monitor_at(v, anchor);
            root = root.child(
                card()
                    .absolute()
                    .p(px(10.))
                    .gap(px(7.))
                    .occlude()
                    .w(px(362.))
                    .left(px(at.0.clamp(sx + 6., sx + (sw - 368.).max(6.))))
                    .top(px(at.1.clamp(sy + 6., sy + (sh - 196.).max(6.))))
                    .child(entry.input.clone())
                    .child(
                        row()
                            .gap(px(3.))
                            .child(muted("Shift + Enter 换行"))
                            .child(spacer())
                            .child(
                                action("dismiss", "", "取消", false)
                                    .on_click(cx.listener(|s, _, w, cx| s.back(w, cx))),
                            )
                            .child(
                                action("ok", "check", "确定", true)
                                    .on_click(cx.listener(|s, _, w, cx| s.commit_text(w, cx))),
                            ),
                    ),
            )
        } else if self.selected.is_some()
            && !self.hidden
            && self.drag.is_none()
            && self.picker.is_none()
        {
            root = root.child(self.tools(v, r, cx))
        }
        if (self.magnify || self.preview_lens()) && self.entry.is_none() && self.panel.is_none() {
            root = root.child(self.lens(v, cx.global::<Prefs>()));
        } else if let Some((tip, key)) = self.hover.state.clone()
            && !cx.has_active_drag()
            && self.drag.is_none()
            && self.panel.is_none()
            && self.entry.is_none()
            && !self.hidden
        {
            use unicode_width::UnicodeWidthStr;
            let p = win.mouse_position();
            let (sx, sy, sw, _) = self.monitor_at(v, v.to_source(p));
            let x = f32::from(p.x);
            let y = f32::from(p.y);
            let key_width = if key.is_empty() {
                0.
            } else {
                20. + key.width() as f32 * 8.
            };
            let text = self
                .hover_tool
                .map_or(tip, |id| cx.global::<Prefs>().label("editor", id, tip));
            let width = 20. + text.width() as f32 * 7. + key_width;
            let left = (x - width * 0.5).clamp(sx + 6., (sx + sw - width - 6.).max(sx + 6.));
            let label = badge().child(text.to_owned()).when(!key.is_empty(), |d| {
                d.child(
                    row()
                        .h(px(19.))
                        .px(px(5.))
                        .rounded(px(4.))
                        .bg(rgba(0x89eed01f))
                        .text_color(rgb(0xa2ecdf))
                        .child(key),
                )
            });
            root = root.child(
                div()
                    .absolute()
                    .top(px(if y < sy + 67. { y + 42. } else { y - 61. }))
                    .left(px(left))
                    .child(label.with_animation(
                        tip,
                        Animation::new(std::time::Duration::from_millis(85)),
                        |label, pct| label.opacity(0.6 + 0.4 * pct),
                    )),
            )
        }
        if (!self.notice.is_empty() || self.spec.plan.is_some() || self.returning)
            && self.panel.is_none()
            && self.drag.is_none()
        {
            let text = if self.notice.is_empty() && self.returning {
                format!(
                    "本次复制后粘回 {}　·　{} 取消",
                    self.targets.paste.as_ref().map_or("原窗口", |p| p.name()),
                    crate::shortcuts::Scope::Editor.title(
                        "return-paste",
                        "Ctrl+Shift+V",
                        &cx.global::<Prefs>().shortcuts
                    )
                )
            } else if self.notice.is_empty() {
                format!("Enter   {}", self.spec.plan.unwrap().label())
            } else {
                self.notice.clone()
            };
            root = root.child(
                row()
                    .absolute()
                    .top(px(14.))
                    .w_full()
                    .justify_center()
                    .child(badge().child(text)),
            )
        }
        root
    }
}
