//! Compare editable OCR lines against the exact flattened image sent to Tesseract.
mod languages;
use crate::input::TextInput;
use crate::ocr::{self, OcrResult};
use crate::ocr::{Job, Language, Layout, text::TextMap};
use crate::prefs::Prefs;
use crate::ui::{self, GREEN, HAIR, HOVER, INK, MUTED, TEAL, WHITE, action, icon, row};
use gpui::{prelude::*, *};
use image::RgbaImage;
use std::sync::Arc;
use std::time::Duration;
use std::{cell::Cell, rc::Rc};

pub fn open(image: RgbaImage, cx: &mut App) {
    review(Arc::new(image), None, cx)
}
pub fn review(image: Arc<RgbaImage>, resume: Option<crate::editor::Resume>, cx: &mut App) {
    let display = cx.active_display().map(|d| d.id());
    let bounds = Bounds::centered(display, size(px(980.), px(608.)), cx);
    let mut options = ui::options(bounds, false);
    options.display_id = display;
    options.window_min_size = Some(size(px(660.), px(360.)));
    cx.open_window(options, move |window, cx| {
        window.set_window_title("文字识别 · NekoPix");
        ui::place(window, cx, 980., 608.);
        cx.new(|cx: &mut Context<OcrView>| {
            ui::float_while_active(window, cx);
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            let mut view = OcrView {
                focus,
                source: image,
                resume,
                job: None,
                language: cx.global::<Prefs>().ocr_lang,
                layout: Layout::Block,
                options: None,
                changed: false,
                origin: Rc::new(Cell::new(Point::default())),
                map: TextMap::default(),
                rows: ScrollHandle::new(),
                preview: None,
                lines: Vec::new(),
                error: None,
                status: String::new(),
                editing: None,
                hovered: None,
                format: Default::default(),
                actual_size: false,
            };
            cx.on_release(|view, cx| {
                if let Some(image) = view.preview.take() {
                    cx.drop_image(image, None);
                }
            })
            .detach();
            view.start(cx);
            view
        })
    })
    .detach_and_log_err(cx);
}

struct Line {
    text: String,
    // Inclusive start, exclusive end, in source pixels.
    bounds: Option<(i32, i32, i32, i32)>,
}

fn lines(result: OcrResult) -> Vec<Line> {
    let mut words = result.words.iter().peekable();
    result
        .text
        .lines()
        .map(|text| {
            let mut rest = text;
            let mut bounds: Option<(i32, i32, i32, i32)> = None;
            while let Some(word) = words.peek() {
                let Some(tail) = rest.trim_start().strip_prefix(&word.text) else {
                    break;
                };
                rest = tail;
                let (x, y, w, h) = word.rect;
                let (r, b) = (x + w as i32, y + h as i32);
                bounds = Some(match bounds {
                    None => (x, y, r, b),
                    Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(r), y1.max(b)),
                });
                words.next();
                if rest.is_empty() {
                    break;
                }
            }
            Line {
                text: text.to_owned(),
                bounds,
            }
        })
        .collect()
}

fn full_text(lines: &[Line], fmt: ocr::format::Format) -> String {
    fmt.apply(
        &lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

struct OcrView {
    resume: Option<crate::editor::Resume>,
    job: Option<Job>,
    language: Language,
    layout: Layout,
    options: Option<languages::Options>,
    changed: bool,
    map: TextMap,
    rows: ScrollHandle,
    origin: Rc<Cell<Point<Pixels>>>,
    focus: FocusHandle,
    source: Arc<RgbaImage>,
    preview: Option<Arc<RenderImage>>,
    lines: Vec<Line>,
    error: Option<String>,
    status: String,
    editing: Option<(usize, Entity<TextInput>)>,
    hovered: Option<usize>,
    format: ocr::format::Format,
    actual_size: bool,
}

impl OcrView {
    fn start(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.status.clear();
        let source = self.source.clone();
        self.job = None;
        self.lines.clear();
        self.map = Default::default();
        self.rows = ScrollHandle::new();
        self.changed = false;
        self.hovered = None;
        self.format = Default::default();
        self.editing = None;
        if self.preview.is_none() {
            let image = source.clone();
            cx.spawn(async move |this, cx| {
                let texture = cx
                    .background_executor()
                    .spawn(async move { ui::texture_ref(&image) })
                    .await;
                let _ = this.update(cx, |view, cx| {
                    if let Some(old) = view.preview.replace(texture) {
                        cx.drop_image(old, None);
                    }
                    cx.notify()
                });
            })
            .detach()
        }
        self.job = Some(Job::start(
            source,
            self.language,
            self.layout,
            cx,
            |view, result, cx| {
                view.job = None;
                match result {
                    Ok(result) => {
                        view.map = TextMap::new(&result);
                        let code =
                            (view.layout == Layout::Code).then(|| ocr::text::code_lines(&result));
                        view.lines = lines(result);
                        if let Some(code) = code {
                            for (line, code) in view.lines.iter_mut().zip(code) {
                                line.text = code
                            }
                        }
                    }
                    Err(err) => view.error = Some(err.to_string()),
                }
                cx.notify()
            },
        ));
        cx.notify()
    }
    fn back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if crate::editor::busy(cx) {
            self.status = "请先结束当前截图或采集".into();
            cx.notify();
            return;
        }
        if let Some(resume) = self.resume.take() {
            self.job = None;
            w.remove_window();
            resume.restore(cx);
        }
    }
    fn export(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.lines.is_empty() || !self.end_edit(true, w, cx) {
            return;
        }
        let text = full_text(&self.lines, self.format);
        let opts = cx.global::<Prefs>().for_action(crate::routes::Route::Text);
        let result = opts
            .target_ext(self.source.dimensions(), crate::export::Stamp::now(), "txt")
            .and_then(|(dir, name)| crate::export::commit(&dir, &name, "txt", text.as_bytes()));
        self.status = match result {
            Ok(path) => format!(
                "已保存  {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ),
            Err(e) => e.to_string(),
        };
        cx.notify()
    }
    fn selection_changed(&mut self, cx: &mut Context<Self>) {
        self.status.clear();
        if let Some(range) = self.map.lines() {
            self.format.merge = false;
            self.rows.scroll_to_item(*range.end());
        }
        cx.notify()
    }

    fn end_edit(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((index, input)) = &self.editing else {
            return true;
        };
        if input.read(cx).is_composing() {
            return false;
        }
        if save {
            let next = input.read(cx).text().replace(['\n', '\r'], " ");
            if next != self.lines[*index].text {
                self.map.correct(*index, &next);
                self.lines[*index].text = next;
                self.changed = true;
            }
            self.status = format!("已更新第 {} 行", index + 1);
        }
        self.editing = None;
        self.focus.focus(window, cx);
        cx.notify();
        true
    }

    fn edit(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.end_edit(true, window, cx) {
            return;
        }
        let input = cx.new(|cx| TextInput::new(self.lines[index].text.clone(), cx));
        input.focus_handle(cx).focus(window, cx);
        self.editing = Some((index, input));
        self.status.clear();
        cx.notify();
    }

    fn copy(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if self.lines.is_empty() || !self.end_edit(true, window, cx) {
            return;
        }
        let text = match index {
            Some(i) => self.format.apply(&self.lines[i].text),
            None => self
                .map
                .selected()
                .map(|text| self.format.apply(text))
                .unwrap_or_else(|| full_text(&self.lines, self.format)),
        };
        self.status = if text.trim().is_empty() {
            "没有可复制的文字".into()
        } else {
            match crate::copy_text(text, cx) {
                Ok(()) => index.map_or_else(
                    || {
                        if self.map.selected().is_some() {
                            "已复制所选文字".into()
                        } else {
                            "已复制全文".into()
                        }
                    },
                    |i| format!("已复制第 {} 行", i + 1),
                ),
                Err(err) => format!("复制失败，{err}"),
            }
        };
        cx.notify();
    }

    fn format_change(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        if !self.end_edit(true, w, cx) {
            return;
        }
        self.status.clear();
        match key {
            "space-mode" => self.format.cycle_space(),
            "marks" => self.format.cycle_punctuation(),
            "join" => {
                self.map.clear();
                self.hovered = None;
                self.format.merge = !self.format.merge;
            }
            "set-quick" => {
                self.status = match crate::prefs::update(cx, |p| p.quick_format = self.format) {
                    Ok(_) => "已用于 Ctrl+Shift+X 快速提字".to_string(),
                    Err(e) => e.to_string(),
                };
            }
            "plain" => self.format = Default::default(),
            _ => return,
        }
        cx.notify()
    }
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if self.options.is_some() {
            return self.options_key(key, window, cx);
        }
        if key.modifiers.control && self.editing.is_none() && !self.lines.is_empty() {
            let op = match key.key.as_str() {
                "j" => Some("join"),
                "p" => Some("marks"),
                "e" => Some("space-mode"),
                "0" => Some("plain"),
                _ => None,
            };
            if let Some(op) = op {
                return self.format_change(op, window, cx);
            }
        }
        match key.key.as_str() {
            "escape" if self.editing.is_none() && self.map.selected().is_some() => {
                self.map.clear();
                self.selection_changed(cx)
            }
            "a" if key.modifiers.control && self.editing.is_none() => {
                self.map.all();
                self.selection_changed(cx)
            }
            "left" if key.modifiers.alt && self.resume.is_some() => self.back(window, cx),
            "s" if key.modifiers.control => self.export(window, cx),
            "l" if key.modifiers.control => self.options(window, cx),
            "escape" if self.editing.is_none() => window.remove_window(),
            "escape" => {
                self.end_edit(false, window, cx);
            }
            "enter" if self.editing.is_some() => {
                self.end_edit(true, window, cx);
            }
            "c" if key.modifiers.control && self.editing.is_none() => self.copy(None, window, cx),
            _ => {}
        }
    }

    fn source_panel(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let (w, h) = self.source.dimensions();
        let area = window.viewport_size();
        // Account for the title bar, panel header and a margin around the image.
        let aw = (f32::from(area.width) * 0.5 - 3.).max(1.);
        let ah = (f32::from(area.height) - 109.).max(1.);
        let fit = ((aw - 32.) / w.max(1) as f32).min((ah - 32.) / h.max(1) as f32);
        let scale = if self.actual_size {
            1.0 / window.scale_factor()
        } else {
            fit.clamp(0.001, 2.)
        };
        let (iw, ih) = (w as f32 * scale, h as f32 * scale);
        let active = self.editing.as_ref().map(|(i, _)| *i).or(self.hovered);
        let highlight = active.and_then(|i| self.lines.get(i)?.bounds);
        let origin = self.origin.clone();
        let photo = div()
            .relative()
            .flex_none()
            .w(px(iw))
            .h(px(ih))
            .shadow_md()
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    if !s.end_edit(true, w, cx) {
                        return;
                    }
                    let p = e.position - s.origin.get();
                    s.map.start(
                        (
                            (f32::from(p.x) / scale).floor() as i32,
                            (f32::from(p.y) / scale).floor() as i32,
                        ),
                        e.click_count >= 2,
                    );
                    s.selection_changed(cx)
                }),
            )
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                if s.map.dragging() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        let p = e.position - s.origin.get();
                        s.map.drag((
                            (f32::from(p.x) / scale).floor() as i32,
                            (f32::from(p.y) / scale).floor() as i32,
                        ));
                        s.selection_changed(cx)
                    } else {
                        s.map.end()
                    }
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|s, _, _, _| s.map.end()))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|s, _, _, _| s.map.end()))
            .child(
                canvas(|_, _, _| (), move |b, (), _, _| origin.set(b.origin))
                    .absolute()
                    .inset_0(),
            )
            .when_some(self.preview.clone(), |panel, image| {
                panel.child(img(image).size_full().object_fit(ObjectFit::Contain))
            })
            .children(self.map.boxes().into_iter().map(|r| {
                div()
                    .absolute()
                    .left(px(r.x as f32 * scale))
                    .top(px(r.y as f32 * scale))
                    .w(px(r.w as f32 * scale))
                    .h(px(r.h as f32 * scale))
                    .bg(rgba(0x21c1ab6a))
            }))
            .when_some(highlight, |panel, (x, y, r, b)| {
                panel.child(
                    div()
                        .absolute()
                        .left(px(x as f32 * scale - 2.))
                        .top(px(y as f32 * scale - 2.))
                        .w(px((r - x) as f32 * scale + 4.))
                        .h(px((b - y) as f32 * scale + 4.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(crate::ui::tone(0x02ba9e))
                        .bg(rgba(0x00d6a42a)),
                )
            });

        div()
            .flex()
            .flex_col()
            .w(relative(0.5))
            .h_full()
            .flex_none()
            .border_r_1()
            .border_color(crate::ui::tone(HAIR))
            .child(
                row()
                    .h(px(52.))
                    .px(px(16.))
                    .flex_none()
                    .gap(px(10.))
                    .child("原图")
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.))
                            .text_color(crate::ui::tone(MUTED))
                            .child(format!("{w} × {h}")),
                    )
                    .child(
                        action(
                            "zoom",
                            "eye",
                            if self.actual_size {
                                "适应窗口"
                            } else {
                                "原始大小"
                            },
                            self.actual_size,
                        )
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.actual_size = !view.actual_size;
                            cx.notify();
                        })),
                    ),
            )
            .child(
                div()
                    .id(if self.actual_size { "actual" } else { "fit" })
                    .flex_1()
                    .min_h_0()
                    .overflow_scroll()
                    .bg(crate::ui::tone(0xeef3f5))
                    .child(
                        row()
                            .w(px(aw.max(iw + 32.)))
                            .h(px(ah.max(ih + 32.)))
                            .justify_center()
                            .child(photo),
                    ),
            )
    }

    fn line(&self, i: usize, line: &Line, cx: &mut Context<Self>) -> Stateful<Div> {
        let editing = self.editing.as_ref().filter(|(row, _)| *row == i);
        let mut item = row()
            .id(("ocr-line", i))
            .when(
                self.map.lines().is_some_and(|lines| lines.contains(&i)),
                |d| d.bg(ui::tone(GREEN)),
            )
            .w_full()
            .flex_none()
            .gap(px(6.))
            .px(px(6.))
            .py(px(5.))
            .rounded(px(7.))
            .hover(|s| s.bg(crate::ui::tone(HOVER)))
            .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                if *hovered {
                    view.hovered = Some(i);
                } else if view.hovered == Some(i) {
                    view.hovered = None;
                }
                cx.notify();
            }))
            .child(
                div()
                    .w(px(26.))
                    .flex_none()
                    .text_size(px(12.))
                    .text_center()
                    .text_color(crate::ui::tone(MUTED))
                    .child((i + 1).to_string()),
            );
        if let Some((_, input)) = editing {
            item = item
                .bg(crate::ui::tone(GREEN))
                .child(div().flex_1().min_w_0().child(input.clone()))
                .child(action("apply", "check", "", true).on_click(cx.listener(
                    |view, _, w, cx| {
                        view.end_edit(true, w, cx);
                    },
                )))
                .child(action("cancel", "close", "", false).on_click(cx.listener(
                    |view, _, w, cx| {
                        view.end_edit(false, w, cx);
                    },
                )));
        } else {
            item = item
                .child(
                    div()
                        .id("read-line")
                        .flex_1()
                        .min_w_0()
                        .cursor_pointer()
                        .text_size(px(15.))
                        .line_height(px(23.))
                        .whitespace_normal()
                        .child(self.format.apply(&line.text))
                        .on_click(cx.listener(move |view, _, w, cx| view.copy(Some(i), w, cx))),
                )
                .child(
                    action("correct", "pen", "", false)
                        .on_click(cx.listener(move |view, _, w, cx| view.edit(i, w, cx))),
                )
                .child(
                    action("one-line", "copy", "", false)
                        .on_click(cx.listener(move |view, _, w, cx| view.copy(Some(i), w, cx))),
                );
        }
        item
    }

    fn result_panel(&self, cx: &mut Context<Self>) -> Div {
        let panel = div().flex().flex_col().flex_1().h_full().min_w_0();
        let center = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .p(px(28.))
            .gap(px(12.))
            .text_center();
        if let Some(error) = &self.error {
            return panel.child(
                center
                    .child(icon("ocr", MUTED, 30.))
                    .child("暂时无法提取文字")
                    .child(
                        div()
                            .text_color(crate::ui::tone(MUTED))
                            .child(error.clone()),
                    )
                    .child(
                        action("retry", "refresh", "重新识别", true)
                            .on_click(cx.listener(|view, _, _, cx| view.start(cx))),
                    ),
            );
        }
        if self.lines.is_empty() {
            let spinner = icon("refresh", TEAL, 28.).with_animation(
                "loading",
                Animation::new(Duration::from_millis(1100)).repeat(),
                |icon, d| icon.with_transformation(Transformation::rotate(percentage(d))),
            );
            return panel.child(
                center.child(spinner).child("正在本机识别文字…").child(
                    div()
                        .text_color(crate::ui::tone(MUTED))
                        .child("按 Esc 关闭"),
                ),
            );
        }
        let mut content = div()
            .id(if self.format.merge { "joined" } else { "lines" })
            .track_scroll(&self.rows)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(10.))
            .gap(px(3.));
        if self.format.merge {
            content = content.child(
                div()
                    .p(px(10.))
                    .flex_none()
                    .text_size(px(15.))
                    .line_height(px(26.))
                    .whitespace_normal()
                    .child(full_text(&self.lines, self.format)),
            );
        } else {
            content = content.children(
                self.lines
                    .iter()
                    .enumerate()
                    .map(|(i, line)| self.line(i, line, cx)),
            );
        }

        let help = if self.editing.is_some() {
            "回车保存  ·  Esc 取消"
        } else if !self.status.is_empty() {
            self.status.as_str()
        } else if self.format.merge {
            "复制时去除换行"
        } else {
            "原图拖选  ·  点击结果复制整行"
        };
        panel
            .child(
                row()
                    .h(px(52.))
                    .flex_none()
                    .px(px(14.))
                    .gap(px(8.))
                    .child("识别结果")
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.))
                            .text_color(crate::ui::tone(MUTED))
                            .child(format!("{} 行", self.lines.len())),
                    )
                    .child(
                        action(
                            "merge",
                            "layers",
                            if self.format.merge {
                                "恢复分行"
                            } else {
                                "合并换行"
                            },
                            self.format.merge,
                        )
                        .on_click(
                            cx.listener(|view, _, window, cx| {
                                view.format_change("join", window, cx)
                            }),
                        ),
                    ),
            )
            .child(
                row()
                    .px(px(10.))
                    .gap(px(4.))
                    .flex_none()
                    .pb(px(6.))
                    .child(
                        ui::chip(
                            "spaces",
                            "",
                            self.format.space_title(),
                            self.format.space != Default::default(),
                        )
                        .on_click(cx.listener(|s, _, w, cx| s.format_change("space-mode", w, cx))),
                    )
                    .child(
                        ui::chip(
                            "punct",
                            "",
                            self.format.punctuation_title(),
                            self.format.punctuation != Default::default(),
                        )
                        .on_click(cx.listener(|s, _, w, cx| s.format_change("marks", w, cx))),
                    )
                    .child(
                        ui::chip("plain", "reset", "", false)
                            .on_click(cx.listener(|s, _, w, cx| s.format_change("plain", w, cx))),
                    )
                    .child(ui::spacer())
                    .child(
                        ui::chip(
                            "prefer",
                            "star",
                            "用于快取",
                            cx.global::<Prefs>().quick_format == self.format,
                        )
                        .on_click(cx.listener(|s, _, w, cx| s.format_change("set-quick", w, cx))),
                    ),
            )
            .child(content)
            .child(
                row()
                    .h(px(60.))
                    .px(px(14.))
                    .gap(px(8.))
                    .flex_none()
                    .border_t_1()
                    .border_color(crate::ui::tone(HAIR))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(crate::ui::tone(MUTED))
                            .text_size(px(12.))
                            .child(help.to_owned()),
                    )
                    .child(
                        action("text-save", "save", "TXT", false)
                            .on_click(cx.listener(|s, _, w, cx| s.export(w, cx))),
                    )
                    .child(
                        action(
                            "copy",
                            "copy",
                            if self.map.selected().is_some() {
                                "复制选中"
                            } else {
                                "复制全文"
                            },
                            false,
                        )
                        .on_click(cx.listener(|view, _, w, cx| view.copy(None, w, cx))),
                    ),
            )
    }
}

impl Render for OcrView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = row()
            .flex_none()
            .h(px(54.))
            .px(px(10.))
            .border_b_1()
            .border_color(crate::ui::tone(HAIR))
            .child(
                row()
                    .h_full()
                    .flex_1()
                    .pl(px(8.))
                    .gap(px(10.))
                    .on_mouse_down(MouseButton::Left, |e, w, _| {
                        if e.click_count == 2 {
                            w.zoom_window()
                        } else {
                            w.start_window_move()
                        }
                    })
                    .child(icon("ocr", TEAL, 22.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(16.))
                            .child("文字识别"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(5.))
                            .bg(crate::ui::tone(GREEN))
                            .text_color(crate::ui::tone(TEAL))
                            .child("本机离线"),
                    ),
            )
            .child(
                action("lang", "settings", self.language.name(), false)
                    .child(icon("chevron-down", MUTED, 14.))
                    .on_click(cx.listener(|s, _, w, cx| s.options(w, cx))),
            )
            .when(self.resume.is_some(), |d| {
                d.child(
                    action("back", "back", "返回标注", false)
                        .on_click(cx.listener(|s, _, w, cx| s.back(w, cx))),
                )
            })
            .child(ui::sep())
            .child(
                action("minimize", "minimize", "", false).on_click(|_, w, _| w.minimize_window()),
            )
            .child(action("maximize", "restore", "", false).on_click(|_, w, _| w.zoom_window()))
            .child(action("close", "close", "", false).on_click(|_, w, _| w.remove_window()));
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .flex_col()
            .font_family(ui::font(cx))
            .text_size(px(13.))
            .text_color(crate::ui::tone(INK))
            .bg(crate::ui::tone(WHITE))
            .border_1()
            .border_color(crate::ui::tone(HAIR))
            .child(title)
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .child(self.source_panel(window, cx))
                    .child(self.result_panel(cx)),
            )
            .when(self.options.is_some(), |d| {
                d.child(self.options_panel(window, cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{OcrResult, full_text, lines};
    use crate::ocr::Word;

    #[test]
    fn words_highlight_only_the_matching_row_and_edits_preserve_bounds() {
        let item = |word: &str, x, y| Word {
            line: usize::from(y >= 20),
            text: word.to_owned(),
            rect: (x, y, 8, 10),
        };
        let ocr = OcrResult {
            text: "中文 ABC\n中文".into(),
            words: vec![
                item("中", 3, 5),
                item("文", 13, 4),
                item("ABC", 24, 7),
                item("中", 3, 24),
                item("文", 12, 25),
            ],
        };
        let mut rows = lines(ocr);
        assert_eq!(rows[0].bounds, Some((3, 4, 32, 17)));
        rows[1].text = "文本".into();
        assert_eq!(rows[1].bounds, Some((3, 24, 20, 35)));
        assert_eq!(full_text(&rows, Default::default()), "中文 ABC\n文本");
        assert_eq!(
            full_text(
                &rows,
                crate::ocr::format::Format {
                    merge: true,
                    ..Default::default()
                }
            ),
            "中文 ABC 文本"
        );
    }

    #[test]
    fn merge_preserves_english_spaces_without_splitting_chinese() {
        let rows = lines(OcrResult {
            text: "目标\n检测\nHello\nworld\n!".into(),
            words: vec![],
        });
        assert_eq!(
            full_text(
                &rows,
                crate::ocr::format::Format {
                    merge: true,
                    ..Default::default()
                }
            ),
            "目标检测 Hello world!"
        );
    }
}
