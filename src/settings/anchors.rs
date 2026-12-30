use super::*;
use crate::prefs::anchors::{AnchorStyle, Shape};

pub(super) const FILL: usize = crate::workflow::FIELD + crate::workflow::COUNT * 2;
pub(super) const OUTLINE: usize = FILL + 1;
pub(super) const SHADOW: usize = OUTLINE + 1;

pub(super) fn observe(fields: &Fields, cx: &mut Context<Preferences>) {
    for slot in [FILL, OUTLINE, SHADOW, 8] {
        cx.observe(&fields.0[slot], |_, _, cx| cx.notify()).detach();
    }
}

pub(super) fn hex(value: u32) -> String {
    format!("#{value:06X}")
}

pub(super) fn parse(text: &str) -> Option<u32> {
    let v = text.strip_prefix('#').unwrap_or(text);
    if v.len() != 6 || !v.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(v, 16).ok()
}

fn preview(style: AnchorStyle, size: u8, accent: u32) -> Div {
    let rect = crate::document::Rect::new(17, 18, 102, 76);
    let mut sample = div()
        .flex_none()
        .relative()
        .w(px(136.))
        .h(px(112.))
        .rounded(px(9.))
        .bg(rgb(0x304656))
        .child(
            row()
                .absolute()
                .left(px(16.))
                .top(px(17.))
                .w(px(104.))
                .h(px(78.))
                .border_2()
                .border_color(rgb(accent))
                .bg(rgb(0xf1f7fa))
                .justify_center()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(0x476271))
                        .child("选区预览"),
                ),
        );
    for (i, (x, y)) in rect.anchors().into_iter().enumerate() {
        if style.visible(i) {
            sample = sample.child(style.marker(size, (x as f32, y as f32)));
        }
    }
    sample
}

impl Preferences {
    pub(super) fn color_row(&self, label: &'static str, field: usize, cx: &Context<Self>) -> Div {
        let color = parse(&self.fields.text(field, cx));
        let mut line = row().w_full().gap(px(7.)).child(label).child(spacer());
        for (i, value) in [
            0xffffff, 0x1e3040, 0x008f7b, 0x2ed6b9, 0x2f99ff, 0x9959fd, 0xff574d, 0xf5ba32,
        ]
        .into_iter()
        .enumerate()
        {
            line = line.child(
                row()
                    .id(("anchor-color", field * 8 + i))
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .size(px(23.))
                    .bg(rgb(value))
                    .border_1()
                    .border_color(rgba(0x16344635))
                    .when(color == Some(value), |d| {
                        d.child(icon("check", if value == WHITE { INK } else { WHITE }, 15.))
                    })
                    .on_click(cx.listener(move |s, _, _, cx| s.fields.set(field, hex(value), cx))),
            );
        }
        line.child(
            div()
                .flex_none()
                .w(px(100.))
                .rounded(px(7.))
                .when(color.is_none(), |d| {
                    d.border_1().border_color(rgb(0xe4664a))
                })
                .child(self.fields.0[field].clone()),
        )
    }

    pub(super) fn anchor_settings(&self, cx: &Context<Self>) -> Div {
        let size = self.draft.handles;
        let mut style = self.draft.anchors;
        if let Some(value) = parse(&self.fields.text(FILL, cx)) {
            style.fill = value;
        }
        if let Some(value) = parse(&self.fields.text(OUTLINE, cx)) {
            style.outline_color = value;
        }
        let head = row()
            .w_full()
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("选区锚点"),
            )
            .child(spacer())
            .child(
                chip("reset-anchors", "refresh", "恢复默认", false).on_click(cx.listener(
                    |s, _, _, cx| {
                        let p = Prefs::default();
                        s.draft.handles = p.handles;
                        s.draft.anchors = p.anchors;
                        s.fields.set(FILL, hex(p.anchors.fill), cx);
                        s.fields.set(OUTLINE, hex(p.anchors.outline_color), cx);
                        cx.notify()
                    },
                )),
            );
        let positions = row()
            .w_full()
            .gap(px(4.))
            .child("显示")
            .child(
                chip(
                    "anchor-corners",
                    if style.corners { "check" } else { "" },
                    "四角",
                    style.corners,
                )
                .w(px(58.))
                .on_click(cx.listener(|s, _, _, cx| {
                    s.draft.anchors.corners ^= true;
                    cx.notify();
                })),
            )
            .child(
                chip(
                    "anchor-midpoints",
                    if style.midpoints { "check" } else { "" },
                    "边中点",
                    style.midpoints,
                )
                .w(px(70.))
                .on_click(cx.listener(|s, _, _, cx| {
                    s.draft.anchors.midpoints ^= true;
                    cx.notify();
                })),
            );
        let mut shapes = row().w_full().gap(px(4.)).child("形状");
        for (i, (shape, label)) in [
            (Shape::Circle, "圆形"),
            (Shape::Rounded, "圆角"),
            (Shape::Square, "方形"),
        ]
        .into_iter()
        .enumerate()
        {
            shapes = shapes.child(
                dynamic(("anchor-shape", i), "", label, style.shape == shape)
                    .child(
                        div()
                            .size(px(10.))
                            .border_1()
                            .border_color(tone(TEAL))
                            .rounded(px(shape.radius(10.))),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.draft.anchors.shape = shape;
                        cx.notify();
                    })),
            );
        }
        let stepper = |width: bool| {
            let (n, min, max) = if width {
                (style.outline_width, 1, AnchorStyle::max_width(size))
            } else {
                (size, 5, 16)
            };
            let base = if width { "anchor-width" } else { "anchor-size" };
            let step = |i: usize, icon_id: &'static str, value: u8| {
                dynamic((base, i), icon_id, "", false)
                    .when(n == value, |d| d.opacity(0.35).cursor_default())
                    .when(n != value, |d| {
                        d.on_click(cx.listener(move |s, _, _, cx| {
                            if width {
                                s.draft.anchors.outline_width = value;
                            } else {
                                s.draft.handles = value;
                                s.draft.anchors.outline_width = s
                                    .draft
                                    .anchors
                                    .outline_width
                                    .min(AnchorStyle::max_width(value));
                            }
                            cx.notify();
                        }))
                    })
            };
            row()
                .rounded(px(7.))
                .border_1()
                .border_color(tone(HAIR))
                .child(step(0, "minus", (n - 1).max(min)))
                .child(row().w(px(42.)).justify_center().child(format!("{n} px")))
                .child(step(1, "plus", (n + 1).min(max)))
        };
        let details = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(positions)
            .child(shapes)
            .child(row().gap(px(6.)).child("大小").child(stepper(false)));
        let outline = row()
            .w_full()
            .gap(px(7.))
            .child(
                chip(
                    "anchor-outline",
                    if style.outline { "check" } else { "" },
                    "描边",
                    style.outline,
                )
                .w(px(58.))
                .on_click(cx.listener(|s, _, _, cx| {
                    s.draft.anchors.outline ^= true;
                    cx.notify();
                })),
            )
            .child(stepper(true))
            .child(spacer())
            .child(muted("隐藏锚点后仍可拖动整条边框"));
        flat()
            .flex_none()
            .p(px(15.))
            .gap(px(9.))
            .child(head)
            .child(
                row()
                    .gap(px(18.))
                    .child(preview(style, size, self.draft.accent))
                    .child(details),
            )
            .child(self.color_row("填充色", FILL, cx))
            .child(outline)
            .child(self.color_row("描边色", OUTLINE, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::parse;
    #[test]
    fn hex_colors_allow_literal_or_bare_rgb() {
        assert_eq!(parse("#00ffAb"), Some(0xffab));
        assert_eq!(parse("123abc"), Some(0x123abc));
        for bad in ["+12345", "fff", "11223344", "#deadzz", "##112233"] {
            assert!(parse(bad).is_none());
        }
    }
}
