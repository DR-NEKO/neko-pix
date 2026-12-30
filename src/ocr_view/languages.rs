use super::{
    OcrView,
    ocr::{Language, Layout, language},
};
use crate::ui::*;
use gpui::{prelude::*, *};
use std::{path::PathBuf, sync::atomic::AtomicBool};

pub(super) struct Options {
    fields: Fields,
    languages: String,
    choice: Language,
    layout: Layout,
    working: bool,
    note: String,
    remove: Option<Language>,
    replace: bool,
}

impl OcrView {
    pub(super) fn options(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.end_edit(true, w, cx) {
            return;
        }
        self.options = Some(Options {
            fields: Fields::new([String::new()], cx),
            languages: String::new(),
            choice: self.language,
            layout: self.layout,
            working: false,
            note: "检查本机语言包…".to_string(),
            remove: None,
            replace: false,
        });
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async { language::list(&AtomicBool::new(false)) })
                .await;
            let _ = weak.update(cx, |s, cx| {
                if let Some(options) = s.options.as_mut() {
                    match result {
                        Ok(list) => {
                            options.languages = list;
                            if !options.working {
                                options.note.clear()
                            }
                        }
                        Err(e) => options.note = e.to_string(),
                    }
                    cx.notify()
                }
            });
        })
        .detach();
        cx.notify();
    }
    fn install_model(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(options) = self.options.as_mut() else {
            return;
        };
        if options.working {
            return;
        }
        options.working = true;
        options.note = "正在用本机 Tesseract 验证文件…".to_owned();
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { language::install(&path) })
                .await;
            let _ = weak.update(cx, |s, cx| {
                if let Some(options) = s.options.as_mut() {
                    options.working = false;
                    match result {
                        Ok(lang) => {
                            options.choice = lang;
                            options.note = format!("已导入{}识别包", lang.name());
                            options.fields.set(0, String::new(), cx)
                        }
                        Err(e) => options.note = e.to_string(),
                    }
                    cx.notify()
                }
            });
        })
        .detach()
    }
    fn remove_pack(&mut self, cx: &mut Context<Self>) {
        let Some(options) = self.options.as_mut() else {
            return;
        };
        let lang = options.choice;
        if options.remove != Some(lang) {
            options.remove = Some(lang);
            options.note = format!("再次点击确认，仅移除应用导入的{}数据。", lang.name());
        } else {
            match language::remove(lang) {
                Ok(()) => {
                    if cx.global::<crate::prefs::Prefs>().ocr_lang == lang
                        && let Err(e) = crate::prefs::update(cx, |p| p.ocr_lang = Language::Mixed)
                    {
                        options.note = e.to_string();
                        cx.notify();
                        return;
                    }
                    options.choice = Language::Mixed;
                    options.note = "已经移除应用语言包".into();
                }
                Err(e) => options.note = e.to_string(),
            }
            options.remove = None;
        }
        cx.notify()
    }
    fn apply_options(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(options) = self.options.as_mut() else {
            return;
        };
        if options.working {
            return;
        }
        let lang = options.choice;
        if lang != Language::Mixed
            && !lang.imported()
            && !options.languages.lines().any(|s| s.trim() == lang.id())
        {
            options.note = format!(
                "请先拖入 {}.traineddata，或通过系统包管理器安装。",
                lang.id()
            );
            cx.notify();
            return;
        }
        if self.changed && !options.replace {
            options.replace = true;
            options.note = "重新识别会覆盖已校对内容，请先复制或导出。再点一次确认。".into();
            cx.notify();
            return;
        }
        if let Err(e) = crate::prefs::update(cx, |p| p.ocr_lang = lang) {
            options.note = e.to_string();
            cx.notify();
            return;
        }
        self.layout = options.layout;
        self.language = lang;
        self.close_options(w, cx);
        self.start(cx);
    }
    fn close_options(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.options.as_ref().is_some_and(|o| o.working) {
            return;
        }
        self.options = None;
        self.focus.focus(w, cx);
        cx.notify()
    }
    pub(super) fn options_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(o) = self.options.as_ref()
            && o.fields.composing(cx)
        {
            return;
        }
        match k.key.as_str() {
            "escape" => self.close_options(w, cx),
            "enter" => self.apply_options(w, cx),
            "tab" => {
                if let Some(o) = self.options.as_ref() {
                    o.fields.focus(0, w, cx)
                }
            }
            _ => {}
        }
    }
    pub(super) fn options_panel(&self, w: &Window, cx: &Context<Self>) -> Div {
        let o = self.options.as_ref().unwrap();
        let mut grid = div().flex().flex_col().gap(px(5.));
        for group in Language::ALL.chunks(2) {
            let mut line = row().gap(px(6.));
            for &lang in group {
                let installed = o.languages.lines().any(|s| s.trim() == lang.id());
                let state = if lang == Language::Mixed {
                    "默认"
                } else if lang.imported() {
                    "已导入"
                } else if installed {
                    "系统"
                } else {
                    lang.id()
                };
                line = line.child(
                    action(lang.id(), "", lang.name(), o.choice == lang)
                        .flex_1()
                        .justify_start()
                        .h(px(31.))
                        .child(spacer())
                        .child(muted(state))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if let Some(o) = s.options.as_mut() {
                                o.choice = lang;
                                o.remove = None;
                                o.note.clear();
                                o.replace = false;
                                cx.notify()
                            }
                        })),
                )
            }
            grid = grid.child(line)
        }
        let mut mode_bar = row().gap(px(4.)).child(muted("版面"));
        for (id, caption, mode) in [
            ("paragraph", "段落", Layout::Block),
            ("sparse", "分散文字", Layout::Sparse),
            ("code", "代码", Layout::Code),
        ] {
            mode_bar = mode_bar.child(chip(id, "", caption, o.layout == mode).on_click(
                cx.listener(move |s, _, _, cx| {
                    if let Some(o) = s.options.as_mut() {
                        o.layout = mode;
                        cx.notify()
                    }
                }),
            ))
        }
        let content = div()
            .id("languages")
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(grid.flex_none())
            .child(mode_bar.flex_none())
            .child(
                row()
                    .items_end()
                    .gap(px(6.))
                    .flex_none()
                    .child(o.fields.field(0, "本地语言包路径，可直接拖入 .traineddata"))
                    .child(
                        action("install", "download", "导入", false).on_click(cx.listener(
                            |s, _, _, cx| {
                                if let Some(o) = s.options.as_ref() {
                                    let input = o.fields.text(0, cx);
                                    let file = input.trim();
                                    let path = if let Some(rest) = file.strip_prefix("~/")
                                        && let Some(home) = directories::BaseDirs::new()
                                    {
                                        home.home_dir().join(rest)
                                    } else {
                                        PathBuf::from(file)
                                    };
                                    s.install_model(path, cx);
                                }
                            },
                        )),
                    )
                    .when(o.choice.imported(), |d| {
                        d.child(
                            action(
                                "remove",
                                "trash",
                                if o.remove.is_some() {
                                    "确认移除"
                                } else {
                                    "移除"
                                },
                                false,
                            )
                            .on_click(cx.listener(|s, _, _, cx| s.remove_pack(cx))),
                        )
                    }),
            );
        let width = (f32::from(w.viewport_size().width) - 22.).clamp(290., 506.);
        let height = (f32::from(w.viewport_size().height) - 20.).clamp(230., 469.);
        let note = if o.note.is_empty() {
            "默认语言也用于快速提字和贴图选字。仅导入来自可信来源的文件。".to_owned()
        } else {
            o.note.clone()
        };
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x12243255))
            .flex()
            .items_center()
            .justify_center()
            .on_drop(cx.listener(|s, paths: &ExternalPaths, _, cx| {
                if let [p] = paths.paths() {
                    s.install_model(p.clone(), cx)
                }
            }))
            .child(
                card()
                    .w(px(width))
                    .max_h(px(height))
                    .child(
                        heading("ocr", "识别语言和版面").child(spacer()).child(
                            action("exit-settings", "close", "", false)
                                .on_click(cx.listener(|s, _, w, cx| s.close_options(w, cx))),
                        ),
                    )
                    .child(content)
                    .child(muted(note).line_clamp(2))
                    .child(
                        row()
                            .gap(px(8.))
                            .justify_end()
                            .child(
                                action("cancel", "", "取消", false)
                                    .on_click(cx.listener(|s, _, w, cx| s.close_options(w, cx))),
                            )
                            .child(
                                action("ok", "refresh", "应用并重新识别", false)
                                    .on_click(cx.listener(|s, _, w, cx| s.apply_options(w, cx))),
                            ),
                    ),
            )
    }
}
