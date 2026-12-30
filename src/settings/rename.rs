use super::*;
use crate::input::TextInput;
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Rename {
    key: String,
    original: &'static str,
    input: Entity<TextInput>,
}

fn name(text: &str, original: &str) -> Result<Option<String>, &'static str> {
    if text.chars().any(char::is_control) {
        return Err("名称不能包含控制字符");
    }
    let text = text.trim();
    if text.is_empty() || text == original {
        return Ok(None);
    }
    if text.len() > 128 || text.graphemes(true).nth(8).is_some() {
        return Err("名称最多可用 8 个字符");
    }
    Ok(Some(text.to_owned()))
}

impl Preferences {
    pub(super) fn rename_button(
        &self,
        scope: &'static str,
        id: &'static str,
        label: &'static str,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        dynamic(format!("rename-{scope}-{id}"), "edit", "", false)
            .min_w(px(26.))
            .w(px(26.))
            .px(px(4.))
            .on_click(cx.listener(move |s, _, w, cx| {
                let key = format!("{scope}.{id}");
                let current = s.draft.labels.get(&key).map_or(label, String::as_str);
                let input = cx.new(|cx| TextInput::new(current.to_owned(), cx));
                cx.observe(&input, |_, _, cx| cx.notify()).detach();
                input.update(cx, |field, cx| field.focus_all(w, cx));
                s.rename = Some(Rename {
                    key,
                    original: label,
                    input,
                });
                cx.notify();
            }))
    }

    fn finish_rename(&mut self, save: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &self.rename else { return };
        if save {
            let input = edit.input.read(cx);
            if input.is_composing() {
                return;
            }
            match name(&input.text(), edit.original) {
                Ok(Some(label)) => {
                    self.draft.labels.insert(edit.key.clone(), label);
                }
                Ok(None) => {
                    self.draft.labels.remove(&edit.key);
                }
                Err(_) => return,
            }
        }
        self.rename = None;
        self.focus.focus(w, cx);
        cx.notify();
    }

    pub(super) fn rename_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &self.rename else { return };
        if edit.input.read(cx).is_composing() {
            return;
        }
        match e.keystroke.key.as_str() {
            "enter" | "escape" => {
                cx.stop_propagation();
                if !e.is_held {
                    self.finish_rename(e.keystroke.key == "enter", w, cx);
                }
            }
            "tab" => cx.stop_propagation(),
            _ => {}
        }
    }

    pub(super) fn rename_view(&self, cx: &Context<Self>) -> Div {
        let Some(edit) = &self.rename else {
            return div();
        };
        let error = name(&edit.input.read(cx).text(), edit.original).err();
        let body = card()
            .id("rename-dialog")
            .w(px(360.))
            .child(
                heading("edit", "编辑显示名称")
                    .child(spacer())
                    .child(muted(edit.original)),
            )
            .child(edit.input.clone())
            .child(
                muted(error.unwrap_or("最多 8 个字符，留空恢复原名。"))
                    .when(error.is_some(), |d| d.text_color(tone(0xbc4141))),
            )
            .child(
                row()
                    .gap(px(6.))
                    .child(
                        chip("rename-reset", "reset", "恢复原名", false).on_click(cx.listener(
                            |s, _, w, cx| {
                                if let Some(edit) = &s.rename {
                                    edit.input.update(cx, |field, cx| {
                                        field.set(edit.original.to_owned(), cx);
                                        field.focus_all(w, cx);
                                    })
                                }
                            },
                        )),
                    )
                    .child(spacer())
                    .child(
                        action("rename-cancel", "", "取消", false)
                            .on_click(cx.listener(|s, _, w, cx| s.finish_rename(false, w, cx))),
                    )
                    .child(
                        action("ok", "check", "确认", false)
                            .when(error.is_some(), |d| d.opacity(0.4).cursor_default())
                            .when(error.is_none(), |d| {
                                d.on_click(cx.listener(|s, _, w, cx| s.finish_rename(true, w, cx)))
                            }),
                    ),
            );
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

#[cfg(test)]
mod tests {
    use super::name;

    #[test]
    fn names_count_visible_characters_and_allow_reset() {
        assert_eq!(name("   ", "复制"), Ok(None));
        assert_eq!(name(" 复制 ", "复制"), Ok(None));
        assert_eq!(
            name("1234567e\u{301}", "复制").unwrap().unwrap(),
            "1234567e\u{301}"
        );
        assert!(name("12345678字", "复制").is_err());
        assert!(name("123\u{7f}", "复制").is_err());
    }
}
