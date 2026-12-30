use super::*;
use crate::pin::menu::{LIST, default_items};

fn title(label: &'static str, count: usize) -> Div {
    row()
        .h(px(44.))
        .flex_none()
        .px(px(12.))
        .gap(px(6.))
        .border_b_1()
        .border_color(tone(HAIR))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
        .child(muted(count.to_string()))
        .child(spacer())
}

fn list(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(7.))
        .gap(px(2.))
}

impl Preferences {
    fn toggle_menu_item(&mut self, id: &str, cx: &mut Context<Self>) {
        let items = &mut self.draft.pin_menu_items;
        if let Some(i) = items.iter().position(|s| s == id) {
            if items.len() == 1 {
                return;
            }
            items.remove(i);
        } else {
            items.push(id.to_owned());
            self.pin_menu_scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    pub(super) fn pin_menu(&self, cx: &Context<Self>) -> Vec<Div> {
        let items = &self.draft.pin_menu_items;
        let compact = self.draft.pin_menu_compact;
        let mut mode = row()
            .gap(px(4.))
            .h(px(32.))
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("贴图右键菜单"),
            )
            .child(spacer());
        for (short, glyph, label) in [(false, "grid", "完整菜单"), (true, "list", "简略菜单")]
        {
            mode = mode.child(
                dynamic(
                    ("menu-mode", short as usize),
                    glyph,
                    label,
                    compact == short,
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.draft.pin_menu_compact = short;
                    cx.notify()
                })),
            );
        }
        let setup = flat()
            .flex_none()
            .px(px(14.))
            .py(px(11.))
            .gap(px(5.))
            .child(mode)
            .child(muted(if compact {
                "在简略菜单底部点「展开全部」可临时查看完整菜单。"
            } else {
                "当前显示完整菜单。切换到「简略菜单」后，右键将显示下方的常用功能。"
            }));

        let header = title("常用功能", items.len()).child(
            chip("pin-menu-reset", "refresh", "恢复默认", false).on_click(cx.listener(
                |s, _, _, cx| {
                    s.draft.pin_menu_items = default_items();
                    s.pin_menu_scroll.scroll_to_item(0);
                    cx.notify()
                },
            )),
        );
        let mut selected = list("pin-menu-order").track_scroll(&self.pin_menu_scroll);
        for (i, key) in items.iter().enumerate() {
            let Some(&(id, glyph, label, _)) = LIST.iter().find(|entry| entry.0 == key) else {
                continue;
            };
            let mut entry = row()
                .flex_none()
                .h(px(34.))
                .pl(px(6.))
                .gap(px(5.))
                .child(icon(glyph, TEAL, 16.))
                .child(div().flex_1().min_w_0().truncate().child(label));
            for (tag, arrow, to) in [
                ("menu-up", "arrow-up", i.saturating_sub(1)),
                ("menu-down", "arrow-down", (i + 1).min(items.len() - 1)),
            ] {
                entry = entry.child(
                    dynamic((tag, i), arrow, "", false)
                        .min_w(px(26.))
                        .px(px(4.))
                        .when(i == to, |d| d.opacity(0.25).cursor_default())
                        .when(i != to, |d| {
                            d.on_click(cx.listener(move |s, _, _, cx| {
                                s.draft.pin_menu_items.swap(i, to);
                                s.pin_menu_scroll.scroll_to_item(to);
                                cx.notify()
                            }))
                        }),
                );
            }
            selected = selected.child(
                entry.child(
                    dynamic(("menu-remove", i), "close", "", false)
                        .min_w(px(26.))
                        .px(px(4.))
                        .when(items.len() == 1, |d| d.opacity(0.25).cursor_default())
                        .when(items.len() > 1, |d| {
                            d.on_click(cx.listener(move |s, _, _, cx| s.toggle_menu_item(id, cx)))
                        }),
                ),
            );
        }

        let mut catalog = list("pin-menu-catalog");
        for (i, &(id, glyph, label, _)) in LIST.iter().enumerate() {
            let on = items.iter().any(|key| key == id);
            let locked = on && items.len() == 1;
            catalog = catalog.child(
                dynamic(("menu-catalog", i), glyph, label, on)
                    .h(px(33.))
                    .gap(px(7.))
                    .child(spacer())
                    .child(icon(
                        if on { "check" } else { "plus" },
                        if on { TEAL } else { MUTED },
                        15.,
                    ))
                    .when(locked, |d| d.cursor_default().opacity(0.6))
                    .when(!locked, |d| {
                        d.on_click(cx.listener(move |s, _, _, cx| s.toggle_menu_item(id, cx)))
                    }),
            );
        }
        let columns = row()
            .flex_1()
            .min_h(px(190.))
            .gap(px(12.))
            .child(
                flat()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .child(header)
                    .child(selected)
                    .child(
                        row()
                            .flex_none()
                            .h(px(34.))
                            .border_t_1()
                            .border_color(tone(HAIR))
                            .px(px(13.))
                            .gap(px(7.))
                            .child(icon("chevron-down", MUTED, 15.))
                            .child(muted("展开全部"))
                            .child(spacer())
                            .child(muted("固定")),
                    ),
            )
            .child(
                flat()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .child(title("全部功能", LIST.len()).child(muted("滚动查看更多")))
                    .child(catalog),
            );
        vec![setup, columns]
    }
}
