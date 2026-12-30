use super::*;
use std::path::Path;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

fn path_label(path: &str, columns: usize) -> String {
    // A path can be a single long word. Wrap it without dropping its middle
    // components or splitting a Unicode combining sequence. Display only.
    let mut text = String::new();
    let mut used = 0;
    for component in path.split_inclusive('/') {
        if used > 0 && used + component.width() > columns {
            text.push('\n');
            used = 0;
        }
        for part in component.graphemes(true) {
            let n = part.width();
            if used > 0 && used + n > columns {
                text.push('\n');
                used = 0;
            }
            text.push_str(part);
            used += n;
        }
    }
    text
}

#[derive(Default)]
pub(super) struct PathView {
    label: String,
    lines: usize,
    scroll: ScrollHandle,
}

impl PathView {
    pub(super) fn element(&mut self, path: &Path, width: f32, lines: usize) -> Div {
        let label = path_label(
            &path.to_string_lossy(),
            ((width - 86.) / 8.).max(12.) as usize,
        );
        if self.label != label || self.lines != lines {
            self.label = label;
            self.lines = lines;
            self.scroll.scroll_to_bottom();
        }
        row()
            .flex_none()
            .gap(px(8.))
            .rounded(px(8.))
            .px(px(10.))
            .py(px(7.))
            .bg(tone(0xf4f7f9))
            .child(icon("folder", TEAL, 15.))
            .child(
                div()
                    .id("save-path")
                    .flex_1()
                    .min_w_0()
                    .max_h(px(lines as f32 * 18.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        muted(self.label.clone())
                            .line_height(px(18.))
                            .whitespace_normal(),
                    ),
            )
    }
}

impl Form {
    fn formats(&self, compact: bool, cx: &Context<Self>) -> Div {
        let mut group = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(3.))
            .p(px(3.))
            .bg(tone(0xf4f7f9))
            .rounded(px(9.));
        for formats in Format::ALL.chunks(if compact { 4 } else { 7 }) {
            let mut line = row().gap(px(3.)).w_full();
            for &format in formats {
                let active = self.options.format == format;
                line = line.child(
                    row()
                        .id(format.ext())
                        .cursor_pointer()
                        .justify_center()
                        .rounded(px(6.))
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(format.name())
                        .min_w_0()
                        .flex_1()
                        .px(px(2.))
                        .h(px(30.))
                        .when(!active, |d| {
                            d.bg(tone(0xf4f7f9)).hover(|s| s.bg(tone(HOVER)))
                        })
                        .when(active, |d| {
                            d.bg(tone(0x08796c))
                                .text_color(rgb(WHITE))
                                .hover(|s| s.bg(tone(0x006656)))
                        })
                        .on_click(cx.listener(move |s, _, win, cx| {
                            if !format.lossy()
                                && s.fields.0[4].read(cx).focus_handle(cx).is_focused(win)
                            {
                                s.focus.focus(win, cx);
                            }
                            s.options.format = format;
                            s.notice.clear();
                            cx.notify();
                        })),
                );
            }
            group = group.child(line);
        }
        group
    }

    fn quality(&self, compact: bool, cx: &Context<Self>) -> Div {
        let mut line = row()
            .h(px(36.))
            .flex_none()
            .gap(px(if compact { 4. } else { 7. }))
            .child(muted("画质"));
        if !self.options.format.lossy() {
            let note = match self.options.format {
                Format::Bmp | Format::Pdf => "透明区域将合成白底",
                _ => "适合界面截图、文字与标注",
            };
            return line
                .child(
                    row()
                        .gap(px(4.))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .bg(tone(GREEN))
                        .text_color(tone(TEAL))
                        .child(icon("check", TEAL, 14.))
                        .child("无损"),
                )
                .child(muted(note).flex_1().min_w_0().truncate());
        }
        let current = self.fields.text(4, cx);
        for (id, title, value) in [
            ("light", "轻量 70", "70"),
            ("balanced", "均衡 85", "85"),
            ("fine", "精细 92", "92"),
        ] {
            line = line.child(
                action(
                    id,
                    "",
                    if compact { value } else { title },
                    current == value,
                )
                .h(px(30.))
                .px(px(if compact { 4. } else { 9. }))
                .on_click(cx.listener(move |s, _, win, cx| {
                    s.fields.set(4, value.to_owned(), cx);
                    s.fields.focus(4, win, cx);
                    s.notice.clear();
                    cx.notify();
                })),
            );
        }
        line.child(spacer()).child(muted("1–100")).child(
            div()
                .w(px(if compact { 55. } else { 70. }))
                .flex_none()
                .child(self.fields.0[4].clone()),
        )
    }

    fn dimensions(&self, compact: bool, cx: &Context<Self>) -> Div {
        row()
            .gap(px(6.))
            .flex_none()
            .items_end()
            .child(self.fields.field(2, "宽度 px"))
            .child(
                action("ratio", "link", "", self.locked).on_click(cx.listener(|s, _, _, cx| {
                    s.locked = !s.locked;
                    if s.locked {
                        s.last_values[2].clear();
                        s.fields.0[2].update(cx, |_, cx| cx.notify());
                    }
                    cx.notify()
                })),
            )
            .child(self.fields.field(3, "高度 px"))
            .when(self.options.format.alpha(), |d| {
                d.child(
                    action(
                        "alpha",
                        "grid",
                        if compact { "透明" } else { "保留透明" },
                        self.options.transparent,
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.options.transparent = !s.options.transparent;
                        s.samples.clear();
                        cx.notify()
                    })),
                )
            })
    }

    fn scales(&self, compact: bool, cx: &Context<Self>) -> Div {
        let (w, h) = self.source.dimensions();
        let mut row = row()
            .flex_none()
            .gap(px(3.))
            .when(!compact, |d| d.child(muted("缩放")));
        for (id, label, scale) in [
            ("half", "50%", 50u64),
            ("normal", "100%", 100),
            ("large", "150%", 150),
            ("double", "200%", 200),
        ] {
            let scale = |n| ((u64::from(n) * scale + 50) / 100).max(1).to_string();
            let (x, y) = (scale(w), scale(h));
            row = row.child(
                action(
                    id,
                    "",
                    label,
                    self.last_values[2] == x && self.last_values[3] == y,
                )
                .h(px(28.))
                .px(px(if compact { 4. } else { 9. }))
                .text_size(px(12.))
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.last_values[2] = x.clone();
                    s.last_values[3] = y.clone();
                    s.fields.set(2, x.clone(), cx);
                    s.fields.set(3, y.clone(), cx);
                    s.notice.clear();
                    s.samples.clear();
                    cx.notify();
                })),
            );
        }
        row.child(spacer()).child(
            action(
                "size-test",
                if compact { "" } else { "size" },
                if compact { "估算" } else { "估算大小" },
                false,
            )
            .on_click(cx.listener(|s, _, w, cx| s.start(true, w, cx))),
        )
    }

    fn form_view(&mut self, card: Div, width: f32, cx: &mut Context<Self>) -> Div {
        let compact = width < 438.;
        let (w, h) = self.source.dimensions();
        let plan = self.plan(cx);
        let dims = plan.as_ref().map_or((w, h), |(_, d)| *d);
        self.refresh_preview(dims, cx);
        let (title, summary) = match &self.preview {
            Some(preview) => match &preview.path {
                Ok(path) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let title = if *path == preview.requested {
                        name.into_owned()
                    } else {
                        format!("同名，预计保存为  {name}")
                    };
                    (title, self.path_view.element(path, width, 3))
                }
                Err(error) => (
                    "无法检查保存位置".into(),
                    muted(error.to_string())
                        .text_color(tone(0xb44439))
                        .flex_none(),
                ),
            },
            None => ("支持 {date} {time} {w} {h}".into(), div().flex_none()),
        };
        let browse = action(
            "browse",
            if compact { "" } else { "folder" },
            "选文件夹",
            true,
        )
        .on_click(cx.listener(|s, _, w, cx| s.open_picker(w, cx)));
        let (preview, location) = if compact {
            let entry = |i: usize, label: &'static str| {
                row()
                    .flex_none()
                    .gap(px(6.))
                    .child(muted(label))
                    .child(div().flex_1().min_w_0().child(self.fields.0[i].clone()))
            };
            (entry(0, "文件名"), entry(1, "位置").child(browse))
        } else {
            let name = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(self.fields.field(0, "文件名或模板"))
                .child(muted(title).truncate().w_full().text_color(tone(TEAL)));
            let thumb = div()
                .w(px(110.))
                .h(px(76.))
                .flex_none()
                .rounded(px(9.))
                .overflow_hidden()
                .bg(tone(0xf4f7f9))
                .border_1()
                .border_color(tone(HAIR))
                .child(
                    img(self.thumb.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                );
            let preview = row().flex_none().gap(px(12.)).child(thumb).child(name);
            let location = row()
                .flex_none()
                .items_end()
                .gap(px(6.))
                .child(self.fields.field(1, "保存位置  ·  支持 ~ 和 {date} 子目录"))
                .child(browse.h(px(36.)));
            (preview, location)
        };
        let info = if !self.notice.is_empty() {
            muted(self.notice.clone()).text_color(tone(if self.busy { TEAL } else { 0xb44439 }))
        } else if let Err(e) = plan {
            muted(e.to_string()).text_color(tone(0xb44439))
        } else if !self.samples.is_empty() {
            muted(format!("估算  {}", self.samples.join("    ·    "))).text_color(tone(TEAL))
        } else if compact {
            muted("同名文件自动加序号")
        } else {
            muted("同名文件自动加序号    ·    Ctrl + L 选文件夹    ·    Shift + Enter 估算")
        };
        card.child(
            heading("save-as", "另存为")
                .flex_none()
                .child(spacer())
                .child(muted(format!("原图  {w} × {h}")).truncate().min_w_0())
                .child(
                    action("cancel-x", "close", "", false)
                        .on_click(cx.listener(|s, _, w, cx| s.finish(Event::Cancel, w, cx))),
                ),
        )
        .child(
            div()
                .id("save-fields")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .gap(px(if compact { 6. } else { 9. }))
                .child(preview)
                .child(location)
                .child(self.formats(width < 336., cx))
                .child(self.quality(compact, cx))
                .child(self.dimensions(compact, cx))
                .child(self.scales(compact, cx))
                .child(summary)
                .child(info.flex_none().whitespace_normal()),
        )
        .child(
            row()
                .flex_none()
                .gap(px(5.))
                .child(
                    action(
                        "remember-format",
                        if self.remember { "check" } else { "rect" },
                        "设为默认",
                        self.remember,
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.remember = !s.remember;
                        cx.notify()
                    })),
                )
                .child(spacer())
                .child(
                    action("cancel", "", "取消", false)
                        .on_click(cx.listener(|s, _, w, cx| s.finish(Event::Cancel, w, cx))),
                )
                .child(
                    action("ok", "save", "保存", true)
                        .on_click(cx.listener(|s, _, w, cx| s.start(false, w, cx))),
                ),
        )
    }
}

impl Render for Form {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .font_family(crate::ui::font(cx))
            .occlude()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key));
        if self.quick {
            return root.child(card().child("正在保存…"));
        }
        root = if self.standalone {
            root.bg(tone(WHITE))
        } else {
            root.bg(rgba(0x10233255))
        };
        let view = win.viewport_size();
        let margin = if self.standalone { 0. } else { 12. };
        let width = (f32::from(view.width) - margin).clamp(0., SHEET_WIDTH);
        let height = (f32::from(view.height) - margin).clamp(0., SHEET_HEIGHT);
        let sheet = card()
            .w(px(width))
            .h(px(height))
            .gap(px(10.))
            .overflow_hidden()
            .when(width < 438. || height < 300., |c| c.p(px(10.)).gap(px(6.)))
            .when(self.standalone, |c| {
                c.rounded_none().shadow_none().border_0()
            });
        let body = if self.browser.is_some() {
            self.picker_view(sheet, width, height, cx)
        } else {
            self.form_view(sheet, width, cx)
        };
        root.child(body).when(self.busy, |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(rgba(0xffffff28))
                    .occlude()
                    .cursor(CursorStyle::OperationNotAllowed),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::path_label;
    use unicode_width::UnicodeWidthStr;
    #[test]
    fn long_paths_show_every_character_without_dividing_graphemes() {
        let path = "/home/👨‍💻/相册 片段/1234567e\u{301}.jpg";
        let label = path_label(path, 7);
        assert_eq!(label.replace('\n', ""), path);
        assert!(label.contains("👨‍💻") && label.contains("e\u{301}"));
        assert!(label.lines().all(|s| s.width() <= 7));
    }
}
