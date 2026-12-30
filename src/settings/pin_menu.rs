//! Ordered lists share the same editor for the pin menu and both toolbar groups.
use super::*;
use crate::pin::menu::{LIST, default_items};
use crate::shortcuts::{OUTPUTS, OutputSpec};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Pins,
    Drawing,
    Actions,
}

impl Group {
    fn scope(self) -> &'static str {
        if self == Self::Pins { "pin" } else { "editor" }
    }
    fn catalog(self) -> Vec<OutputSpec> {
        match self {
            Self::Pins => LIST.to_vec(),
            Self::Drawing => crate::editor::TOOLS
                .iter()
                .map(|&(_, id, title, key)| (id, id, title, key))
                .collect(),
            Self::Actions => OUTPUTS
                .iter()
                .map(|&(id, icon, title, key)| {
                    (id, icon, title.split(" · ").next().unwrap_or(title), key)
                })
                .collect(),
        }
    }
    fn ids(self, prefs: &Prefs) -> &[String] {
        match self {
            Self::Pins => &prefs.pin_menu_items,
            Self::Drawing => &prefs.tool_order[..prefs.visible_tools],
            Self::Actions => &prefs.output_tools,
        }
    }
    fn order(self, prefs: &mut Prefs) -> &mut Vec<String> {
        match self {
            Self::Pins => &mut prefs.pin_menu_items,
            Self::Drawing => &mut prefs.tool_order,
            Self::Actions => &mut prefs.output_tools,
        }
    }
    fn toggle(self, prefs: &mut Prefs, id: &str) -> Result<()> {
        let n = self.ids(prefs).len();
        let at = self.ids(prefs).iter().position(|s| s == id);
        let items = self.order(prefs);
        if let Some(i) = at {
            ensure!(n > 1, "请至少保留一项");
            let removed = items.remove(i);
            if self == Self::Drawing {
                items.insert(n - 1, removed);
                prefs.visible_tools -= 1;
            }
        } else {
            ensure!(
                self == Self::Pins || n < 10,
                "常驻栏已满，请先移除一项再添加"
            );
            if self == Self::Drawing {
                let i = items
                    .iter()
                    .position(|s| s == id)
                    .context("未找到标注工具")?;
                let tool = items.remove(i);
                items.insert(n, tool);
                prefs.visible_tools += 1;
            } else {
                items.push(id.to_owned());
            }
        }
        Ok(())
    }
    fn reset(self, prefs: &mut Prefs) {
        match self {
            Self::Pins => prefs.pin_menu_items = default_items(),
            Self::Drawing => {
                prefs.tool_order = shortcuts::default_order();
                prefs.visible_tools = 10;
            }
            Self::Actions => prefs.output_tools = shortcuts::default_outputs(),
        }
        for (id, ..) in self.catalog() {
            prefs.labels.remove(&format!("{}.{id}", self.scope()));
        }
    }
}

struct Drag {
    from: usize,
    start: Point<Pixels>,
    at: Point<Pixels>,
    moving: bool,
    horizontal: bool,
    timer: Option<Task<()>>,
}

#[derive(Default)]
pub(super) struct Order {
    actions: bool,
    dirty: [bool; 3],
    scroll: ScrollHandle,
    catalog: ScrollHandle,
    strip: ScrollHandle,
    drag: Option<Drag>,
}
impl Order {
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub(super) fn cancel(&mut self) {
        self.drag = None;
    }
    pub(super) fn reset_scroll(&mut self) {
        self.cancel();
        self.scroll = ScrollHandle::new();
        self.catalog = ScrollHandle::new();
        self.strip = ScrollHandle::new();
    }
    pub(super) fn replaced(&mut self) {
        self.dirty.fill(true);
        self.reset_scroll();
    }
    pub(super) fn sync(&mut self, draft: &mut Prefs, saved: &Prefs) {
        for group in [Group::Pins, Group::Drawing, Group::Actions] {
            if !self.dirty[group as usize] {
                let items = match group {
                    Group::Pins => &saved.pin_menu_items,
                    Group::Drawing => &saved.tool_order,
                    Group::Actions => &saved.output_tools,
                };
                group.order(draft).clone_from(items);
                if group == Group::Drawing {
                    draft.visible_tools = saved.visible_tools;
                }
            }
        }
        self.cancel();
    }
    fn destination(&self, at: Point<Pixels>, horizontal: bool, count: usize) -> Option<usize> {
        if horizontal {
            if !self.strip.bounds().contains(&at) {
                return None;
            }
            (0..count).min_by_key(|&i| {
                self.strip
                    .bounds_for_item(i)
                    .map_or(px(1e6), |b| (b.center().x - at.x).abs())
            })
        } else {
            row_at(&self.scroll, at, count)
        }
    }
    fn highlight(&self, i: usize, horizontal: bool, count: usize) -> (bool, bool, bool) {
        let Some(drag) = self
            .drag
            .as_ref()
            .filter(|d| d.moving && d.horizontal == horizontal)
        else {
            return (false, false, false);
        };
        let target = self.destination(drag.at, horizontal, count) == Some(i);
        (
            drag.from == i,
            target && i < drag.from,
            target && i > drag.from,
        )
    }
}

fn title(label: &'static str, count: String) -> Div {
    row()
        .h(px(44.))
        .flex_none()
        .px(px(12.))
        .gap(px(6.))
        .border_b_1()
        .border_color(tone(HAIR))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
        .child(muted(count))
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
    fn group(&self) -> Group {
        if self.page == Page::PinMenu {
            Group::Pins
        } else if self.order.actions {
            Group::Actions
        } else {
            Group::Drawing
        }
    }
    fn toggle_item(&mut self, id: &str, cx: &mut Context<Self>) {
        let group = self.group();
        let n = group.ids(&self.draft).len();
        if let Err(e) = group.toggle(&mut self.draft, id) {
            self.notify(Err(e), cx);
            return;
        }
        self.order.dirty[group as usize] = true;
        if group.ids(&self.draft).len() > n {
            self.order.scroll.scroll_to_bottom();
        }
        self.message.clear();
        cx.notify();
    }
    fn move_item(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let group = self.group();
        if from != to && from.max(to) < group.ids(&self.draft).len() {
            let items = group.order(&mut self.draft);
            let item = items.remove(from);
            items.insert(to, item);
            self.order.dirty[group as usize] = true;
            self.order.scroll.scroll_to_item(to);
            cx.notify();
        }
    }
    fn grip(&self, i: usize, horizontal: bool, cx: &Context<Self>) -> Stateful<Div> {
        row()
            .id((
                if horizontal {
                    "preview-tool"
                } else {
                    "drag-item"
                },
                i,
            ))
            .cursor(if self.order.drag.as_ref().is_some_and(|d| d.moving) {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    s.order.drag = Some(Drag {
                        from: i,
                        start: e.position,
                        at: e.position,
                        moving: false,
                        horizontal,
                        timer: None,
                    });
                    cx.stop_propagation();
                }),
            )
    }
    pub(super) fn order_motion(
        &mut self,
        e: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = &mut self.order.drag else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            self.order.cancel();
            cx.notify();
            return;
        }
        d.at = e.position;
        if !d.moving {
            if (d.start.x - d.at.x).abs().max((d.start.y - d.at.y).abs()) < px(5.) {
                return;
            }
            d.moving = true;
            if !d.horizontal && self.order.scroll.max_offset().y > px(0.) {
                d.timer = Some(cx.spawn(async move |weak, cx| {
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(36))
                            .await;
                        if weak
                            .update(cx, |s, cx| {
                                if let Some(d) = &s.order.drag
                                    && scroll_edge(&s.order.scroll, d.at)
                                {
                                    cx.notify();
                                }
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                }));
            }
        }
        cx.notify();
    }
    pub(super) fn order_drop(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.order.drag.take() else {
            return;
        };
        if d.moving
            && let Some(to) = self.order.destination(
                e.position,
                d.horizontal,
                self.group().ids(&self.draft).len(),
            )
        {
            self.move_item(d.from, to, cx);
        }
        cx.notify();
    }
    pub(super) fn pin_menu(&self, cx: &Context<Self>) -> Vec<Div> {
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
                "拖动常用功能排序，点铅笔改名。右键菜单底部可临时展开全部功能。"
            } else {
                "切换到「简略菜单」后，右键将显示下方的常用功能。"
            }));
        vec![setup, self.columns(cx)]
    }
    pub(super) fn toolbar(&self, cx: &Context<Self>) -> Vec<Div> {
        let group = self.group();
        let mut tabs = row().gap(px(4.));
        for (actions, icon, label) in [(false, "pen", "标注工具"), (true, "layers", "操作按钮")]
        {
            tabs = tabs.child(
                dynamic(
                    ("tools-tab", actions as usize),
                    icon,
                    label,
                    self.order.actions == actions,
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.order.actions = actions;
                    s.order.reset_scroll();
                    s.message.clear();
                    cx.notify()
                })),
            );
        }
        let catalog = group.catalog();
        let ids = group.ids(&self.draft);
        let mut strip = row()
            .id("tool-preview")
            .track_scroll(&self.order.strip)
            .justify_center()
            .h(px(36.))
            .gap(px(4.))
            .rounded(px(7.))
            .bg(tone(0xf4f7f9));
        for (i, key) in ids.iter().enumerate() {
            if let Some(&(_, glyph, ..)) = catalog.iter().find(|it| it.0 == key) {
                let (moving, before, after) = self.order.highlight(i, true, ids.len());
                strip = strip.child(
                    self.grip(i, true, cx)
                        .size(px(30.))
                        .justify_center()
                        .rounded(px(5.))
                        .hover(|s| s.bg(tone(HOVER)))
                        .when(moving, |s| s.opacity(0.45).bg(tone(GREEN)))
                        .when(before, |s| s.border_l_2().border_color(tone(TEAL)))
                        .when(after, |s| s.border_r_2().border_color(tone(TEAL)))
                        .child(icon(glyph, INK, 17.)),
                );
            }
        }
        let setup = flat()
            .flex_none()
            .px(px(12.))
            .py(px(9.))
            .gap(px(6.))
            .child(tabs.child(spacer()).child(div().w(px(110.)).child(
                view::toggle("minimal", "紧凑间距", self.draft.minimal).on_click(cx.listener(
                    |s, _, _, cx| {
                        s.draft.minimal ^= true;
                        cx.notify()
                    },
                )),
            )))
            .child(strip);
        vec![setup, self.columns(cx)]
    }

    fn columns(&self, cx: &Context<Self>) -> Div {
        let group = self.group();
        let scope = group.scope();
        let catalog = group.catalog();
        let items = group.ids(&self.draft);
        let pins = group == Group::Pins;
        let count = if pins {
            items.len().to_string()
        } else {
            format!("{}/10", items.len())
        };
        let header =
            title(
                match group {
                    Group::Pins => "常用功能",
                    Group::Actions => "常驻操作",
                    Group::Drawing => "常驻工具",
                },
                count,
            )
            .child(chip("menu-reset", "refresh", "恢复默认", false).on_click(
                cx.listener(move |s, _, _, cx| {
                    group.reset(&mut s.draft);
                    s.order.dirty[group as usize] = true;
                    s.order.reset_scroll();
                    s.message.clear();
                    cx.notify()
                }),
            ));
        let mut selected = list("current-order").track_scroll(&self.order.scroll);
        let mut available = list("catalog").track_scroll(&self.order.catalog);
        for (i, key) in items.iter().enumerate() {
            let Some(&(id, glyph, label, _)) = catalog.iter().find(|it| it.0 == key) else {
                continue;
            };
            let (moving, before, after) = self.order.highlight(i, false, items.len());
            let color = if id == "destroy" { 0xb84040 } else { TEAL };
            let mut entry = row()
                .flex_none()
                .h(px(34.))
                .rounded(px(6.))
                .when(moving, |s| s.bg(tone(GREEN)).opacity(0.55))
                .when(before, |s| s.border_t_2().border_color(tone(TEAL)))
                .when(after, |s| s.border_b_2().border_color(tone(TEAL)))
                .child(
                    self.grip(i, false, cx)
                        .h_full()
                        .min_w_0()
                        .flex_1()
                        .gap(px(5.))
                        .pl(px(2.))
                        .rounded(px(6.))
                        .hover(|s| s.bg(tone(HOVER)))
                        .child(icon("grip", MUTED, 14.))
                        .child(icon(glyph, color, 16.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(self.draft.label(scope, id, label).to_owned()),
                        ),
                );
            if id != "destroy" {
                entry = entry.child(self.rename_button(scope, id, label, cx));
            }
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
                            d.on_click(cx.listener(move |s, _, _, cx| s.move_item(i, to, cx)))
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
                            d.on_click(cx.listener(move |s, _, _, cx| s.toggle_item(id, cx)))
                        }),
                ),
            );
        }
        for (i, &(id, glyph, label, _)) in catalog.iter().enumerate() {
            let on = items.iter().any(|k| k == id);
            let locked = on && items.len() == 1;
            available = available.child(
                dynamic(
                    ("menu-catalog", i),
                    glyph,
                    self.draft.label(scope, id, label).to_owned(),
                    on,
                )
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
                    d.on_click(cx.listener(move |s, _, _, cx| s.toggle_item(id, cx)))
                }),
            );
        }
        let foot = row()
            .flex_none()
            .h(px(34.))
            .border_t_1()
            .border_color(tone(HAIR))
            .px(px(11.))
            .gap(px(6.))
            .child(icon(if pins { "more" } else { "grip" }, MUTED, 15.))
            .child(muted(if pins {
                "展开全部"
            } else {
                "拖动排序，点铅笔改名"
            }))
            .when(pins, |s| s.child(spacer()).child(muted("固定")));
        // Keep the quick size presets for people who only want a shorter toolbar.
        let foot = if group == Group::Drawing {
            let mut sizes = row()
                .h(px(34.))
                .flex_none()
                .border_t_1()
                .border_color(tone(HAIR))
                .px(px(10.))
                .gap(px(2.))
                .child(muted("常驻数量"))
                .child(spacer());
            for n in [5, 6, 8, 10] {
                sizes = sizes.child(
                    dynamic(("count", n), "", n.to_string(), items.len() == n)
                        .h(px(24.))
                        .min_w(px(26.))
                        .px(px(4.))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.draft.visible_tools = n;
                            s.order.dirty[Group::Drawing as usize] = true;
                            s.order.scroll.scroll_to_item(0);
                            s.message.clear();
                            cx.notify();
                        })),
                );
            }
            sizes
        } else {
            foot
        };
        row()
            .flex_1()
            .min_h(px(190.))
            .gap(px(10.))
            .child(
                flat()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .child(header)
                    .child(selected)
                    .child(foot),
            )
            .child(
                flat()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .child(title("全部功能", catalog.len().to_string()).child(muted(
                        if !pins && items.len() == 10 {
                            "已满，先移除一项"
                        } else {
                            "滚动查看更多"
                        },
                    )))
                    .child(available),
            )
    }
}
#[cfg(test)]
mod tests {
    use super::{Group, Prefs};
    #[test]
    fn hidden_tools_stay_available_and_groups_keep_limits() {
        let mut p = Prefs::default();
        let g = Group::Drawing;
        assert!(g.toggle(&mut p, "line").is_err());
        g.toggle(&mut p, "move").unwrap();
        assert_eq!(g.ids(&p).len(), 9);
        g.toggle(&mut p, "line").unwrap();
        assert_eq!(g.ids(&p).last().unwrap(), "line");
        assert!(p.tool_order[10..].iter().any(|s| s == "move"));
        p.clone().checked().unwrap();
        let g = Group::Actions;
        assert!(g.toggle(&mut p, "print").is_err());
        g.toggle(&mut p, "pick-color").unwrap();
        g.toggle(&mut p, "print").unwrap();
        assert!(g.toggle(&mut p, "save").is_err());
        p.output_tools = vec!["save".to_owned()];
        assert!(g.toggle(&mut p, "save").is_err());
        g.reset(&mut p);
        assert_eq!(p.output_tools, Prefs::default().output_tools);
    }
}
