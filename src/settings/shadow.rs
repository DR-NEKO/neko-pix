use super::*;

fn preview(p: &Prefs, color: u32) -> Div {
    let radius = p.pin_shadow_size as f32;
    let alpha = (p.pin_shadow_opacity * 255 + 50) / 100;
    let tint = rgba((color << 8) | alpha);
    row()
        .flex_none()
        .w(px(136.))
        .h(px(112.))
        .rounded(px(9.))
        .overflow_hidden()
        .bg(tone(0xc9d9df))
        .justify_center()
        .child(
            row()
                .w(px(82.))
                .h(px(56.))
                .rounded(px(3.))
                .justify_center()
                .gap(px(6.))
                .bg(tone(WHITE))
                .when(p.pin_shadow, |d| {
                    d.shadow(vec![
                        BoxShadow::new(px(0.), px(0.), tint.into()).blur_radius(px(radius / 3.)),
                    ])
                })
                .child(icon("pin", INK, 15.))
                .child("贴图"),
        )
}

impl Preferences {
    pub(super) fn pin_shadow_settings(&self, cx: &Context<Self>) -> Div {
        let p = &self.draft;
        let color = anchors::parse(&self.fields.text(SHADOW, cx)).unwrap_or(p.pin_shadow_color);
        let head = row()
            .w_full()
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("贴图外阴影"),
            )
            .child(spacer())
            .child(
                chip("reset-pin-shadow", "refresh", "恢复默认", false).on_click(cx.listener(
                    |s, _, _, cx| {
                        let defaults = Prefs::default();
                        s.draft.pin_shadow = defaults.pin_shadow;
                        s.draft.pin_shadow_size = defaults.pin_shadow_size;
                        s.draft.pin_shadow_opacity = defaults.pin_shadow_opacity;
                        s.draft.pin_shadow_color = defaults.pin_shadow_color;
                        s.fields
                            .set(SHADOW, anchors::hex(defaults.pin_shadow_color), cx);
                        cx.notify()
                    },
                )),
            );
        let stepper = |size: bool| {
            let (id, label, n, min, max, step, unit) = if size {
                ("shadow-size", "大小", p.pin_shadow_size, 4, 32, 1, " px")
            } else {
                (
                    "shadow-opacity",
                    "不透明度",
                    p.pin_shadow_opacity,
                    10,
                    100,
                    5,
                    "%",
                )
            };
            let adjust = |i: usize, glyph: &'static str, value: u32| {
                dynamic((id, i), glyph, "", false)
                    .when(n == value, |d| d.opacity(0.35).cursor_default())
                    .when(n != value, |d| {
                        d.on_click(cx.listener(move |s, _, _, cx| {
                            if size {
                                s.draft.pin_shadow_size = value;
                            } else {
                                s.draft.pin_shadow_opacity = value;
                            }
                            cx.notify();
                        }))
                    })
            };
            row().w_full().child(label).child(spacer()).child(
                row()
                    .rounded(px(7.))
                    .border_1()
                    .border_color(tone(HAIR))
                    .child(adjust(0, "minus", (n - step).max(min)))
                    .child(
                        row()
                            .w(px(48.))
                            .justify_center()
                            .child(format!("{n}{unit}")),
                    )
                    .child(adjust(1, "plus", (n + step).min(max))),
            )
        };
        let controls = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                view::toggle("pin-shadow", "显示阴影", p.pin_shadow).on_click(cx.listener(
                    |s, _, _, cx| {
                        s.draft.pin_shadow ^= true;
                        cx.notify()
                    },
                )),
            )
            .child(stepper(true))
            .child(stepper(false));
        flat()
            .flex_none()
            .p(px(15.))
            .gap(px(9.))
            .child(head)
            .child(row().gap(px(18.)).child(preview(p, color)).child(controls))
            .child(self.color_row("阴影色", SHADOW, cx))
            .child(muted(
                "需要桌面合成器。阴影只在桌面显示，复制和保存时不包含阴影。",
            ))
    }
}
