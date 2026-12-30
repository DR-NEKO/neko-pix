//! Directory-only picker. Directory reads run off the UI thread. Opening,
//! navigating and cancelling never create directories or change the process cwd.
use super::*;
use std::{fs, io, path::Path};

#[derive(Default)]
pub(super) struct Browser {
    location: PathBuf,
    entries: Vec<String>,
    cursor: Option<usize>,
    hidden: bool,
    loading: Option<Arc<()>>,
    error: Option<String>,
    hint: String,
    new_name: Option<Fields>,
    scroll: UniformListScrollHandle,
}

#[derive(Debug)]
struct Children {
    names: Vec<String>,
    hint: String,
}

// A chosen path must survive a round trip through the editable template field.
// In particular, a real folder named "{date}" must not silently redirect output.
fn usable(path: &Path) -> bool {
    path.is_absolute()
        && path.to_str().is_some_and(|s| {
            s.len() <= 3500
                && s.trim() == s
                && !s.contains(['{', '}'])
                && !s.chars().any(char::is_control)
        })
}

fn child_path(parent: &Path, name: &str) -> Result<PathBuf> {
    anyhow::ensure!(
        !matches!(name, "" | "." | "..") && name.trim() == name && !name.contains('/'),
        "请输入单个文件夹名称，首尾不留空格"
    );
    anyhow::ensure!(name.len() <= 255, "文件夹名称太长");
    let child = parent.join(name);
    anyhow::ensure!(usable(&child), "路径太长或包含模板符号、控制字符");
    Ok(child)
}

fn children(location: &Path, hidden: bool) -> io::Result<Children> {
    let dir = match fs::read_dir(location) {
        Ok(dir) => dir,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Children {
                names: vec![],
                hint: "此目录尚未创建，将在保存时创建".into(),
            });
        }
        Err(e) => return Err(e),
    };
    let mut names = Vec::new();
    let mut skipped = 0;
    for entry in dir {
        let Ok(entry) = entry else {
            skipped += 1;
            continue;
        };
        if !hidden && entry.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let Ok(ty) = entry.file_type() else {
            skipped += 1;
            continue;
        };
        if !(ty.is_dir() || ty.is_symlink() && entry.path().is_dir()) {
            continue;
        }
        if !usable(&entry.path()) {
            skipped += 1;
            continue;
        }
        if let Ok(name) = entry.file_name().into_string() {
            names.push(name);
        }
    }
    names.sort_unstable();
    let hint = match (names.len(), skipped) {
        (_, n) if n > 0 => format!("已跳过 {n} 个无法读取或不支持的项目"),
        (0, _) => "没有子文件夹".to_owned(),
        (n, _) => format!("{n} 个子文件夹"),
    };
    Ok(Children { names, hint })
}

pub(super) type Places = [(&'static str, &'static str, &'static str, PathBuf); 3];

pub(super) fn places() -> Places {
    let user = directories::UserDirs::new();
    let home = user
        .as_ref()
        .map(|d| d.home_dir().to_owned())
        .unwrap_or_else(|| PathBuf::from("/"));
    let special = |path: Option<&Path>, fallback: &str| {
        path.map(Path::to_owned)
            .unwrap_or_else(|| home.join(fallback))
    };
    [
        (
            "pictures",
            "image",
            "图片",
            special(user.as_ref().and_then(|d| d.picture_dir()), "Pictures"),
        ),
        (
            "desktop",
            "desktop",
            "桌面",
            special(user.as_ref().and_then(|d| d.desktop_dir()), "Desktop"),
        ),
        ("home", "folder", "主目录", home),
    ]
}

impl Form {
    pub(super) fn open_picker(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.fields.composing(cx) {
            return;
        }
        let dims = self.plan(cx).map_or(self.source.dimensions(), |(_, d)| d);
        let dir = self
            .stamp
            .expand(&self.destination(cx).dir, dims)
            .replace("{ext}", self.options.format.ext());
        let path = export::directory(&dir)
            .ok()
            .filter(|p| usable(p))
            .unwrap_or_else(|| self.places[0].3.clone());
        self.focus.focus(win, cx);
        self.browser = Some(Browser::default());
        self.visit(path, cx);
    }

    fn visit(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(browser) = self.browser.as_mut() else {
            return;
        };
        let ticket = Arc::new(());
        let hidden = browser.hidden;
        *browser = Browser {
            location: path.clone(),
            loading: Some(ticket.clone()),
            hidden,
            ..Browser::default()
        };
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { children(&path, hidden) })
                .await;
            let _ = this.update(cx, |form, cx| {
                let Some(b) = form.browser.as_mut() else {
                    return;
                };
                // The user can jump home, navigate up, or cancel a slow mount.
                if !b.loading.as_ref().is_some_and(|t| Arc::ptr_eq(t, &ticket)) {
                    return;
                }
                b.loading = None;
                match result {
                    Ok(contents) => {
                        b.entries = contents.names;
                        b.hint = contents.hint;
                    }
                    Err(err) => b.error = Some(format!("无法读取目录  {err}")),
                }
                if !usable(&b.location) {
                    b.error = Some("目录名称含模板字符、控制字符或路径太长".into());
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn close_picker(&mut self, accept: bool, win: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &self.browser else { return };
        if accept {
            if b.loading.is_some() || b.error.is_some() {
                return;
            }
            self.fields.set(1, display_dir(&b.location), cx);
            self.notice.clear();
        }
        self.browser = None;
        self.preview = None;
        self.fields.focus(1, win, cx);
        cx.notify();
    }

    fn up(&mut self, cx: &mut Context<Self>) {
        if let Some(parent) = self.browser.as_ref().and_then(|b| b.location.parent()) {
            self.visit(parent.to_owned(), cx)
        }
    }

    fn new_folder(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = self.browser.as_mut() else {
            return;
        };
        if b.loading.is_some() || b.error.is_some() {
            return;
        }
        let entry = Fields::new(["新建文件夹".into()], cx);
        cx.observe(&entry.0[0], |_, _, cx| cx.notify()).detach();
        entry.focus(0, win, cx);
        b.new_name = Some(entry);
        cx.notify();
    }

    fn leave_new_folder(&mut self, accept: bool, win: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = self.browser.as_mut() else {
            return;
        };
        let Some(entry) = &b.new_name else { return };
        let path = if accept {
            if entry.composing(cx) {
                return;
            }
            let Ok(path) = child_path(&b.location, &entry.0[0].read(cx).text()) else {
                return;
            };
            Some(path)
        } else {
            None
        };
        b.new_name = None;
        self.focus.focus(win, cx);
        if let Some(path) = path {
            // Visit a possible future directory. Only export::commit may create it.
            self.visit(path, cx)
        } else {
            cx.notify()
        }
    }

    fn hidden(&mut self, cx: &mut Context<Self>) {
        if let Some(b) = self.browser.as_mut() {
            b.hidden = !b.hidden;
            let path = b.location.clone();
            self.visit(path, cx);
        }
    }

    pub(super) fn browser_key(
        &mut self,
        key: &Keystroke,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(b) = self.browser.as_mut() else {
            return;
        };
        if let Some(entry) = &b.new_name {
            if !entry.composing(cx) {
                match key.key.as_str() {
                    "escape" => self.leave_new_folder(false, win, cx),
                    "enter" => self.leave_new_folder(true, win, cx),
                    _ => return,
                }
            }
            cx.stop_propagation();
            return;
        }
        let control = key.modifiers.control;
        match key.key.as_str() {
            "escape" => self.close_picker(false, win, cx),
            "n" if control && key.modifiers.shift => self.new_folder(win, cx),
            "enter" | "right" => {
                if !control && let Some(name) = b.cursor.and_then(|i| b.entries.get(i)) {
                    let path = b.location.join(name);
                    self.visit(path, cx)
                } else if key.key == "enter" {
                    self.close_picker(true, win, cx)
                }
            }
            "backspace" | "left" => self.up(cx),
            "up" if key.modifiers.alt => self.up(cx),
            "home" if key.modifiers.alt => self.visit(self.places[2].3.clone(), cx),
            "h" if control => self.hidden(cx),
            "up" | "down" | "home" | "end" if !b.entries.is_empty() => {
                let last = b.entries.len() - 1;
                let i = match key.key.as_str() {
                    "home" => 0,
                    "end" => last,
                    "up" => b.cursor.map_or(last, |i| i.saturating_sub(1)),
                    _ => b.cursor.map_or(0, |i| (i + 1).min(last)),
                };
                b.cursor = Some(i);
                b.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
                cx.notify();
            }
            _ => (),
        }
        cx.stop_propagation();
    }

    pub(super) fn picker_view(
        &mut self,
        card: Div,
        width: f32,
        height: f32,
        cx: &Context<Self>,
    ) -> Div {
        let b = self.browser.as_ref().unwrap();
        if let Some(entry) = &b.new_name {
            let path = child_path(&b.location, &entry.0[0].read(cx).text());
            let enabled = path.is_ok() && !entry.composing(cx);
            let note = match &path {
                Ok(_) => muted("保存时创建文件夹，已有同名文件夹会直接进入。"),
                Err(e) => muted(e.to_string()).text_color(tone(0xb44439)),
            };
            return card
                .max_h(px(256.))
                .child(heading("folder", "新建文件夹").flex_none())
                .child(entry.0[0].clone())
                .child(note.flex_none().whitespace_normal())
                .child(
                    self.path_view
                        .element(path.as_ref().unwrap_or(&b.location), width, 3),
                )
                .child(spacer())
                .child(
                    row()
                        .flex_none()
                        .gap(px(5.))
                        .justify_end()
                        .child(
                            action("cancel-new", "", "取消", false).on_click(
                                cx.listener(|s, _, w, cx| s.leave_new_folder(false, w, cx)),
                            ),
                        )
                        .child(
                            action("ok", "arrow-right", "进入", true)
                                .when(!enabled, |d| {
                                    d.opacity(0.45).cursor(CursorStyle::OperationNotAllowed)
                                })
                                .on_click(
                                    cx.listener(|s, _, w, cx| s.leave_new_folder(true, w, cx)),
                                ),
                        ),
                );
        }
        let compact = width < 430.;
        let mut shortcuts = row()
            .flex_none()
            .gap(px(3.))
            .child(
                action(
                    "go-up",
                    "arrow-up",
                    if compact { "" } else { "上级" },
                    false,
                )
                .on_click(cx.listener(|s, _, _, cx| s.up(cx))),
            )
            .child(sep());
        for (id, glyph, label, path) in self.places.clone() {
            shortcuts = shortcuts.child(
                action(
                    id,
                    if compact { "" } else { glyph },
                    label,
                    b.location == path,
                )
                .px(px(if compact { 5. } else { 8. }))
                .on_click(cx.listener(move |s, _, _, cx| s.visit(path.clone(), cx))),
            );
        }
        shortcuts = shortcuts.child(spacer()).child(
            action(
                "hidden",
                "eye",
                if compact { "" } else { "隐藏项" },
                b.hidden,
            )
            .on_click(cx.listener(|s, _, _, cx| s.hidden(cx))),
        );
        let count = b.entries.len();
        let hint = if b.loading.is_some() {
            "正在读取目录…".to_owned()
        } else if let Some(msg) = &b.error {
            msg.clone()
        } else {
            b.hint.clone()
        };
        let entries = div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .rounded(px(9.))
            .border_1()
            .border_color(tone(HAIR))
            .p(px(4.))
            .when(count > 0, |d| {
                d.child(
                    uniform_list(
                        "save-directory-list",
                        count,
                        cx.processor(|form, range: std::ops::Range<usize>, _, cx| {
                            let Some(b) = &form.browser else {
                                return Vec::new();
                            };
                            range
                                .filter_map(|i| {
                                    let name = b.entries.get(i)?;
                                    let path = b.location.join(name);
                                    let selected = b.cursor == Some(i);
                                    Some(
                                        row()
                                            .id(("folder", i))
                                            .gap(px(9.))
                                            .w_full()
                                            .h(px(36.))
                                            .px(px(10.))
                                            .rounded(px(6.))
                                            .cursor_pointer()
                                            .bg(tone(if selected { GREEN } else { WHITE }))
                                            .hover(|s| s.bg(tone(HOVER)))
                                            .child(icon("folder", TEAL, 17.))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .child(name.clone()),
                                            )
                                            .child(icon("arrow-right", MUTED, 14.))
                                            .on_click(cx.listener(move |s, _, _, cx| {
                                                s.visit(path.clone(), cx)
                                            })),
                                    )
                                })
                                .collect()
                        }),
                    )
                    .track_scroll(&b.scroll)
                    .size_full(),
                )
            })
            .when(count == 0, |d| {
                d.child(
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(7.))
                        .when(height >= 320., |d| d.child(icon("folder", MUTED, 25.)))
                        .child(muted(hint.clone()).text_color(tone(if b.error.is_some() {
                            0xb44439
                        } else {
                            MUTED
                        }))),
                )
            });
        let enabled = b.loading.is_none() && b.error.is_none();
        card.child(
            heading("folder", "选文件夹")
                .flex_none()
                .child(spacer())
                .child(
                    action("leave-picker", "close", "", false)
                        .on_click(cx.listener(|s, _, w, cx| s.close_picker(false, w, cx))),
                ),
        )
        .child(shortcuts)
        .child(
            self.path_view
                .element(&b.location, width, if height < 300. { 2 } else { 3 }),
        )
        .child(entries)
        .child(
            row()
                .gap(px(5.))
                .flex_none()
                .child(
                    action("new-folder", "plus", "新建", false)
                        .when(!enabled, |d| {
                            d.opacity(0.45).cursor(CursorStyle::OperationNotAllowed)
                        })
                        .on_click(cx.listener(|s, _, w, cx| s.new_folder(w, cx))),
                )
                .when(!compact, |d| {
                    d.child(
                        muted(if count == 0 {
                            "Ctrl + Enter 选择当前目录".into()
                        } else {
                            hint
                        })
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                    )
                })
                .when(compact, |d| d.child(spacer()))
                .child(
                    action("back-to-form", "", "取消", false)
                        .on_click(cx.listener(|s, _, w, cx| s.close_picker(false, w, cx))),
                )
                .child(
                    action("ok", "check", "选择此处", true)
                        .when(!enabled, |d| {
                            d.opacity(0.45).cursor(CursorStyle::OperationNotAllowed)
                        })
                        .on_click(cx.listener(|s, _, w, cx| s.close_picker(true, w, cx))),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{child_path, children};
    use std::fs;
    #[test]
    fn new_folder_accepts_only_one_literal_child_and_defers_creation() {
        let temp = tempfile::tempdir().unwrap();
        for bad in [
            "",
            ".",
            "..",
            " ../",
            "a/b",
            "/absolute",
            "a\n",
            "{w}",
            "trailing ",
        ] {
            assert!(child_path(temp.path(), bad).is_err(), "{bad:?}");
        }
        let path = child_path(temp.path(), "新 相册").unwrap();
        assert_eq!(path, temp.path().join("新 相册"));
        assert!(!path.exists());
    }

    #[test]
    fn lists_only_safe_folders_including_chinese_and_spaces() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        for name in ["B", "图 像", ".history", "{date}", "trailing "] {
            fs::create_dir(dir.join(name)).unwrap();
        }
        fs::write(dir.join("note.txt"), "sample").unwrap();
        assert_eq!(children(dir, false).unwrap().names, ["B", "图 像"]);
        assert_eq!(
            children(dir, true).unwrap().names,
            [".history", "B", "图 像"]
        );
        assert!(children(&dir.join("note.txt"), true).is_err());
        let missing = dir.join("将创建");
        assert!(children(&missing, false).unwrap().names.is_empty());
        assert!(!missing.exists());
    }
}
