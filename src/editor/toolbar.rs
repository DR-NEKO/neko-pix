//! Reorder only within one toolbar group. The menu and editor-only buttons
//! remain fixed. Match stable command IDs, since editing filters the outputs.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    Tools,
    Output,
}

#[derive(Clone, Copy)]
struct Button {
    group: Group,
    index: usize,
    id: &'static str,
}

struct DragIcon {
    glyph: &'static str,
    offset: Point<Pixels>,
}

impl Render for DragIcon {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // Keep the underlying button and the insertion mark visible.
        div().child(
            row()
                .relative()
                .left(self.offset.x - px(15.))
                .top(self.offset.y - px(52.))
                .size(px(30.))
                .justify_center()
                .rounded(px(8.))
                .shadow_md()
                .bg(tone(TEAL))
                .child(icon(self.glyph, WHITE, 17.)),
        )
    }
}

fn reorder(items: &mut Vec<String>, from: &str, to: &str) {
    if let Some(src) = items.iter().position(|v| v == from)
        && let Some(dest) = items.iter().position(|v| v == to)
        && src != dest
    {
        let item = items.remove(src);
        items.insert(dest, item);
    }
}

pub(super) fn draggable(
    button: Stateful<Div>,
    group: Group,
    index: usize,
    id: &'static str,
    glyph: &'static str,
    cx: &Context<Editor>,
) -> Stateful<Div> {
    let dest = Button { group, index, id };
    button
        .on_drag(dest, move |_, offset, _, cx| {
            cx.new(|_| DragIcon { glyph, offset })
        })
        .can_drop(move |drag, _, _| {
            drag.downcast_ref::<Button>()
                .is_some_and(|src| src.group == dest.group && src.id != dest.id)
        })
        .drag_over::<Button>(move |d, src, _, _| {
            let d = d.border_color(tone(TEAL));
            if src.index < dest.index {
                d.border_r_2()
            } else {
                d.border_l_2()
            }
        })
        .on_drop(cx.listener(move |s, src: &Button, _, cx| {
            s.hover.clear();
            match prefs::update(cx, |prefs| {
                let items = match dest.group {
                    Group::Tools => &mut prefs.tool_order,
                    Group::Output => &mut prefs.output_tools,
                };
                reorder(items, src.id, dest.id);
            }) {
                Ok(()) => crate::settings::sync_order(cx),
                Err(e) => s.notice = format!("保存工具栏顺序失败  {e}"),
            }
            cx.notify();
        }))
}

// Separators follow the leading history actions and precede the trailing
// exit actions. Reordering them into the middle never leaves an orphan line.
fn separators(outputs: &[crate::shortcuts::OutputSpec]) -> [usize; 2] {
    let n = outputs.len();
    let history = outputs
        .iter()
        .take_while(|v| matches!(v.0, "undo" | "redo"))
        .count();
    let finish = n - outputs
        .iter()
        .rev()
        .take_while(|v| matches!(v.0, "close" | "copy"))
        .count();
    [
        if history < n { history } else { 0 },
        if finish < n && finish != history {
            finish
        } else {
            0
        },
    ]
}

pub(super) struct Layout {
    pub step: f32,
    pub action_step: f32,
    pub width: f32,
    pub height: f32,
    pub compact: bool,
    pub separators: [usize; 2],
}

impl Layout {
    pub fn new(screen: f32, prefs: &Prefs, outputs: &[crate::shortcuts::OutputSpec]) -> Self {
        // The panel has 7 px of inset on each side. A button takes step
        // minus the final 2 px gap, a divider takes 9 px plus its own gap.
        let mut step: f32 = if prefs.minimal { 32. } else { 36. };
        let tools = (prefs.visible_tools + 1) as f32;
        let actions = outputs.len().max(1) as f32;
        let separators = separators(outputs);
        let spacing = separators.iter().filter(|pos| **pos > 0).count() as f32 * 11.;
        // Fit the extra picker into the old action strip so the drawing
        // tools and style popovers stay put. Two-row layouts have room.
        let mut action_step = step.min(9. * 36. / actions);
        let wide = tools * step + actions * action_step + 12. + 11. + spacing;
        let compact = wide + 12. > screen;
        let width = if compact {
            step = step
                .min(((screen - 24.) / tools).floor())
                .min(((screen - 24. - spacing) / actions).floor())
                .max(22.);
            action_step = step;
            (tools * step).max(actions * step + spacing) + 12.
        } else {
            wide
        };
        Self {
            step,
            action_step,
            width,
            height: if compact { 84. } else { 48. },
            compact,
            separators,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Layout, Prefs, reorder};
    use crate::shortcuts::outputs;

    #[test]
    fn toolbar_matches_the_visible_actions_and_separators() {
        let mut prefs = Prefs::default();
        let full = Layout::new(1280., &prefs, &outputs(&prefs, false));
        assert_eq!(full.separators, [2, 8]);
        assert_eq!((full.width, full.height), (765., 48.));
        assert!(full.action_step >= 32.);
        let editing = Layout::new(640., &prefs, &outputs(&prefs, true));
        assert_eq!(editing.separators, [2, 6]);
        assert!(editing.compact && editing.width <= 628.);
        prefs.visible_tools = 1;
        prefs.output_tools = vec!["video".into()];
        let one = Layout::new(640., &prefs, &outputs(&prefs, true));
        assert_eq!((one.width, one.separators), (131., [0, 0]));
        prefs.output_tools = vec!["undo".into(), "copy".into()];
        let two = Layout::new(640., &prefs, &outputs(&prefs, false));
        assert_eq!(two.separators, [1, 0]);
    }

    #[test]
    fn drag_preserves_the_order_of_other_tools() {
        let mut ids = ["pin", "video", "ocr", "copy"].map(String::from).to_vec();
        reorder(&mut ids, "pin", "ocr");
        assert_eq!(ids, ["video", "ocr", "pin", "copy"]);
        reorder(&mut ids, "copy", "video");
        assert_eq!(ids, ["copy", "video", "ocr", "pin"]);
        reorder(&mut ids, "copy", "copy");
        reorder(&mut ids, "absent", "pin");
        assert_eq!(ids, ["copy", "video", "ocr", "pin"]);
    }
}
