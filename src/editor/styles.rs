//! Contextual, icon-only controls. Every change is made to the same Style
//! that a mark stores, so a selected object can be restyled and undone.
use super::*;
use crate::annotations::{Color, Geometry, LineStyle, font_families};
use crate::ui::tone;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Ink {
    Primary,
    Fill,
    Outline,
}
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Metric {
    Width,
    Size,
    Radius,
    Outline,
}
impl Metric {
    fn info(self) -> (&'static str, &'static str, u32, u32) {
        match self {
            Self::Width => ("width", "线宽", 1, 40),
            Self::Size => ("font-size", "字号", 8, 320),
            Self::Radius => ("radius", "圆角半径", 2, 120),
            Self::Outline => ("outline", "描边宽度", 0, 8),
        }
    }
    fn value(self, style: Style) -> u32 {
        match self {
            Self::Width => style.width,
            Self::Size => style.size,
            Self::Radius => style.radius,
            Self::Outline => style.outline,
        }
    }
    fn set(self, style: &mut Style, value: i32) {
        let (_, _, min, max) = self.info();
        let n = value.clamp(min as i32, max as i32) as u32;
        match self {
            Self::Width => style.width = n,
            Self::Size => style.size = n,
            Self::Radius => style.radius = n,
            Self::Outline => style.outline = n,
        }
    }
}

impl Ink {
    fn get(self, s: Style) -> Color {
        match self {
            Self::Primary => s.color,
            Self::Fill => s.fill_ink.unwrap_or([255, 255, 255, 150]),
            Self::Outline => s.outline_color,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Primary => "标注颜色",
            Self::Fill => "填充颜色",
            Self::Outline => "描边颜色",
        }
    }
}
fn hex([r, g, b, a]: Color) -> String {
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}
fn parse_hex(text: &str) -> Option<Color> {
    let s = text.trim().strip_prefix('#').unwrap_or(text.trim());
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let digits = match s.len() {
        3 | 4 => s.chars().flat_map(|v| [v, v]).collect::<String>(),
        6 | 8 => s.to_string(),
        _ => return None,
    };
    let n = u32::from_str_radix(&digits, 16).ok()?;
    Some(if digits.len() == 6 {
        (n << 8 | 255).to_be_bytes()
    } else {
        n.to_be_bytes()
    })
}

// Lay out whole groups so an icon never wraps away from its value and a
// separator never starts a line. Return the actual bounds to the anchor code.
struct Palette {
    panel: Div,
    line: Div,
    limit: f32,
    used: f32,
    widest: f32,
    height: f32,
}

impl Palette {
    fn line() -> Div {
        row().gap(px(3.)).h(px(28.)).flex_none()
    }

    fn new(width: f32) -> Self {
        Self {
            panel: panel()
                .occlude()
                .flex_col()
                .items_start()
                .gap(px(3.))
                .px(px(7.))
                .py(px(5.)),
            line: Self::line(),
            limit: width - 16.,
            used: 0.,
            widest: 0.,
            height: 40.,
        }
    }

    fn add(&mut self, group: impl IntoElement, width: f32, divider: bool) {
        let gap = if divider { 15. } else { 3. };
        if self.used > 0. && self.used + gap + width > self.limit {
            let line = std::mem::replace(&mut self.line, Self::line());
            self.panel.extend([line.into_any_element()]);
            self.height += 31.;
            self.used = 0.;
        }
        if self.used > 0. {
            if divider {
                self.line.extend([sep().into_any_element()]);
            }
            self.used += gap;
        }
        self.line.extend([group.into_any_element()]);
        self.used += width;
        self.widest = self.widest.max(self.used);
    }

    fn finish(self) -> (Div, f32, f32) {
        let width = self.widest + 16.;
        (self.panel.w(px(width)).child(self.line), width, self.height)
    }
}

impl Editor {
    pub(super) fn hint(
        &self,
        title: &'static str,
        key: &'static str,
        cx: &Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        cx.listener(move |s, over: &bool, _, cx| s.show_hint(title, key.to_owned(), *over, cx))
    }
    pub(super) fn show_hint(
        &mut self,
        title: &'static str,
        key: String,
        over: bool,
        cx: &mut Context<Self>,
    ) {
        if over {
            self.hover_tool = None;
        }
        HoverHint::set(self, |s| &mut s.hover, title, key, over, cx);
    }
    fn glyph(
        &self,
        id: &'static str,
        glyph: &'static str,
        tip: &'static str,
        on: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        action(id, glyph, "", on)
            .min_w_0()
            .size(px(28.))
            .px_0()
            .on_hover(self.hint(tip, "", cx))
    }
    pub(super) fn use_ink(&mut self, target: Ink, mut color: Color, cx: &mut Context<Self>) {
        match target {
            Ink::Primary => {
                if self.active_tool() == Tool::Mask {
                    color[3] = 255;
                }
                self.style.color = color;
            }
            Ink::Fill => {
                self.style.filled = true;
                self.style.fill_ink = Some(color);
            }
            Ink::Outline => {
                self.style.outline = self.style.outline.max(1);
                self.style.outline_color = color;
            }
        }
        self.style_changed(cx)
    }
    pub(super) fn sample_ink(&mut self, target: Ink, cx: &mut Context<Self>) {
        let [r, g, b] = self.sample(self.pointer);
        let a = target.get(self.style)[3];
        self.picker = None;
        self.magnify = false;
        self.use_ink(target, [r, g, b, a], cx);
        self.notice = format!("{}  #{r:02X}{g:02X}{b:02X}", target.label());
    }

    fn show_style_form(
        &mut self,
        panel: Panel,
        index: usize,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_panel(win, cx);
        self.panel = Some(panel);
        self.notice.clear();
        self.fields = match panel {
            Panel::Metric(m) => Fields::new([m.value(self.style).to_string()], cx),
            Panel::Ink(ink) => Fields::new([hex(ink.get(self.style))], cx),
            Panel::Font => Fields::new([String::new(), self.style.size.to_string()], cx),
            _ => return,
        };
        for field in &self.fields.0 {
            cx.observe(field, |_, _, cx| cx.notify()).detach();
        }
        self.fields.focus(index, win, cx);
        cx.notify()
    }
    fn fonts(&self, cx: &App) -> Vec<Typeface> {
        let q = self.fields.text(0, cx).to_lowercase();
        [Typeface::Sans, Typeface::Mono, Typeface::Serif]
            .into_iter()
            .chain((0..font_families().len()).map(Typeface::Custom))
            .filter(|f| q.is_empty() || f.label().to_lowercase().contains(&q))
            .collect()
    }
    fn update_font(&mut self, face: Typeface, win: &mut Window, cx: &mut Context<Self>) {
        let size = self.fields.text(1, cx).parse::<u32>().unwrap_or(0);
        if !(8..=320).contains(&size) {
            self.notice = "字号范围为 8–320 px".into();
            cx.notify();
            return;
        }
        self.style.family = face;
        self.style.size = size;
        self.style_changed(cx);
        self.notice.clear();
        self.close_panel(win, cx);
    }
    fn apply_field(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        if self.fields.composing(cx) {
            return;
        }
        match self.panel {
            Some(Panel::Font) => {
                let face = if self.fields.text(0, cx).is_empty() {
                    Some(self.style.family)
                } else {
                    self.fonts(cx).first().copied()
                };
                if let Some(f) = face {
                    self.update_font(f, win, cx)
                }
            }
            Some(Panel::Metric(m)) => {
                let (_, label, min, max) = m.info();
                match self.fields.text(0, cx).trim().parse::<u32>() {
                    Ok(v) if (min..=max).contains(&v) => {
                        m.set(&mut self.style, v as i32);
                        self.style_changed(cx);
                        self.notice.clear();
                        self.close_panel(win, cx);
                    }
                    _ => {
                        self.notice = format!("{label}范围为 {min}–{max} px");
                        cx.notify();
                    }
                }
            }
            Some(Panel::Ink(ink)) => {
                if let Some(c) = parse_hex(&self.fields.text(0, cx)) {
                    self.use_ink(ink, c, cx);
                    self.notice.clear();
                    self.close_panel(win, cx);
                } else {
                    self.notice = "请输入 #RRGGBB 或 #RRGGBBAA".to_owned();
                    cx.notify()
                }
            }
            _ => {}
        }
    }
    pub(super) fn style_key(&mut self, k: &Keystroke, win: &mut Window, cx: &mut Context<Self>) {
        if self.fields.composing(cx) {
            return;
        }
        match k.key.as_str() {
            "escape" => {
                self.notice.clear();
                self.close_panel(win, cx)
            }
            "tab" => self.fields.advance(k.modifiers.shift, win, cx),
            "enter" => self.apply_field(win, cx),
            _ => {}
        }
    }
    pub(super) fn style_form(&self, panel: Panel, cx: &mut Context<Self>) -> Div {
        let mut form = card().occlude().w(px(346.)).p(px(12.)).gap(px(9.));
        match panel {
            Panel::Font => {
                let values = self.fonts(cx);
                let mut list = div()
                    .id("system-fonts")
                    .w_full()
                    .flex_none()
                    .h(px(159.))
                    .overflow_y_scroll();
                if values.is_empty() {
                    list = list.child(muted("没有匹配的字体"));
                }
                for (i, f) in values.into_iter().enumerate() {
                    let on = f == self.style.family;
                    list = list.child(
                        row()
                            .id(("family", i))
                            .h(px(31.))
                            .w_full()
                            .px(px(8.))
                            .gap(px(8.))
                            .cursor_pointer()
                            .rounded(px(6.))
                            .hover(|s| s.bg(tone(HOVER)))
                            .when(on, |d| d.bg(tone(GREEN)).text_color(tone(TEAL)))
                            .child(div().min_w_0().flex_1().truncate().child(f.label()))
                            .when(on, |d| d.child(icon("check", TEAL, 15.)))
                            .on_click(cx.listener(move |s, _, w, cx| s.update_font(f, w, cx))),
                    )
                }
                form = form
                    .child(
                        row()
                            .gap(px(8.))
                            .child(self.fields.field(0, "搜索系统字体"))
                            .child(div().w(px(95.)).child(self.fields.field(1, "字号 px"))),
                    )
                    .child(list);
            }
            Panel::Metric(m) => {
                let (_, label, min, max) = m.info();
                form = form.child(
                    row()
                        .gap(px(12.))
                        .child(self.fields.field(0, label))
                        .child(muted(format!("{min}–{max} px"))),
                );
            }
            Panel::Ink(ink) => {
                let val = parse_hex(&self.fields.text(0, cx));
                form = form
                    .child(
                        row()
                            .gap(px(12.))
                            .child(self.fields.field(0, ink.label()))
                            .child(
                                div()
                                    .size(px(42.))
                                    .border_1()
                                    .border_color(tone(HAIR))
                                    .rounded(px(9.))
                                    .bg(rgba(u32::from_be_bytes(
                                        val.unwrap_or_else(|| ink.get(self.style)),
                                    ))),
                            ),
                    )
                    .child(self.swatches(Some(ink), cx))
                    .child(
                        row()
                            .child(muted("#RRGGBB   /   #RRGGBBAA"))
                            .child(spacer())
                            .child(
                                self.glyph("pick-ink", "eyedropper", "吸取屏幕颜色", false, cx)
                                    .on_click(
                                        cx.listener(move |s, _, w, cx| s.start_picker(ink, w, cx)),
                                    ),
                            ),
                    );
            }
            _ => {}
        }
        form.child(
            row()
                .gap(px(3.))
                .child(muted(self.notice.clone()).truncate().min_w_0())
                .child(spacer())
                .child(
                    action("dismiss", "close", "", false)
                        .h(px(29.))
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.notice.clear();
                            s.close_panel(w, cx)
                        })),
                )
                .child(
                    action("ok", "check", "", true)
                        .h(px(29.))
                        .on_click(cx.listener(|s, _, w, cx| s.apply_field(w, cx))),
                ),
        )
    }

    fn swatches(&self, form: Option<Ink>, cx: &Context<Self>) -> Div {
        let target = form.unwrap_or(Ink::Primary);
        let current = form
            .and_then(|_| parse_hex(&self.fields.text(0, cx)))
            .unwrap_or_else(|| target.get(self.style));
        let mut bar = row().gap(px(2.)).flex_none();
        for (i, c) in COLORS.into_iter().chain([0x8666f5]).enumerate() {
            let [_, r, g, b] = c.to_be_bytes();
            let on = current[..3] == [r, g, b];
            bar = bar.child(
                row()
                    .id(("swatch", i))
                    .cursor_pointer()
                    .size(px(22.))
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(if on { tone(TEAL) } else { rgba(0) })
                    .hover(|d| d.border_color(tone(MUTED)))
                    .child(
                        row()
                            .size(px(16.))
                            .rounded_full()
                            .bg(rgb(c))
                            .justify_center()
                            .border_1()
                            .border_color(rgba(0x19323b20))
                            .when(on, |d| {
                                d.child(icon(
                                    "check",
                                    if matches!(c, WHITE | 0xf7e34c | 0xffac33) {
                                        INK
                                    } else {
                                        WHITE
                                    },
                                    12.,
                                ))
                            }),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let color = [r, g, b, current[3]];
                        if form.is_some() {
                            s.fields.set(0, hex(color), cx)
                        } else {
                            s.use_ink(target, color, cx)
                        }
                    })),
            );
        }
        bar
    }
    fn start_picker(&mut self, target: Ink, w: &mut Window, cx: &mut Context<Self>) {
        self.close_panel(w, cx);
        self.notice.clear();
        self.picker = Some(Picker::Ink(target));
        self.nudge_origin = None;
        self.pointer = self.view(w).to_source(w.mouse_position());
        self.magnify = true;
        cx.notify();
    }
    fn ink_button(&self, target: Ink, cx: &Context<Self>) -> Stateful<Div> {
        let id = match target {
            Ink::Primary => "primary-ink",
            Ink::Fill => "fill-ink",
            Ink::Outline => "outline-ink",
        };
        let mut color = target.get(self.style);
        color[3] = 255;
        row()
            .id(id)
            .size(px(26.))
            .cursor_pointer()
            .justify_center()
            .rounded(px(6.))
            .hover(|d| d.bg(tone(HOVER)))
            .child(
                row()
                    .size(px(19.))
                    .rounded(px(5.))
                    .justify_center()
                    .child(icon(
                        "plus",
                        if u32::from(color[0]) * 299
                            + u32::from(color[1]) * 587
                            + u32::from(color[2]) * 114
                            > 146000
                        {
                            0x172738
                        } else {
                            WHITE
                        },
                        13.,
                    ))
                    .bg(rgba(u32::from_be_bytes(color)))
                    .border_1()
                    .border_color(tone(HAIR)),
            )
            .on_hover(self.hint(target.label(), "右键取色", cx))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, _, w, cx| s.start_picker(target, w, cx)),
            )
            .on_click(
                cx.listener(move |s, _, w, cx| s.show_style_form(Panel::Ink(target), 0, w, cx)),
            )
    }
    fn adjust(&self, metric: Metric, cx: &Context<Self>) -> Div {
        let (name, label, _, _) = metric.info();
        let value = metric.value(self.style);
        let mut group = row().gap(px(1.)).flex_none();
        for (key, step) in [("minus", -1), ("plus", 1)] {
            if step == 1 {
                group = group.child(
                    row()
                        .id((name, 0usize))
                        .cursor_pointer()
                        .h(px(27.))
                        .min_w(px(31.))
                        .rounded_md()
                        .justify_center()
                        .hover(|s| s.bg(tone(HOVER)))
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("{value}"))
                        .on_hover(self.hint(label, "", cx))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            if metric == Metric::Size {
                                s.show_style_form(Panel::Font, 1, w, cx)
                            } else {
                                s.show_style_form(Panel::Metric(metric), 0, w, cx)
                            }
                        })),
                );
            }
            group = group.child(
                row()
                    .id((name, (step + 2) as usize))
                    .size(px(21.))
                    .rounded_md()
                    .cursor_pointer()
                    .justify_center()
                    .hover(|s| s.bg(tone(HOVER)))
                    .child(icon(key, MUTED, 14.))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let by = if metric == Metric::Radius { 2 } else { 1 };
                        metric.set(&mut s.style, value as i32 + step * by);
                        s.style_changed(cx);
                    })),
            );
        }
        group
    }

    pub(super) fn palette(
        &self,
        width: f32,
        room_on_right: f32,
        cx: &mut Context<Self>,
    ) -> (Div, f32, f32) {
        let t = self.active_tool();
        let style = self.style;
        let mut bar = Palette::new(width);
        let shape = matches!(t, Tool::Rect | Tool::Ellipse);
        let colored = !matches!(t, Tool::Pixelate | Tool::Blur | Tool::Eraser | Tool::Stamp);
        if t == Tool::Rect {
            let mut group = row().flex_none();
            for (id, title, g) in [
                ("rect", "矩形", Geometry::Rect),
                ("roundrect", "圆角矩形", Geometry::Round),
                ("triangle", "三角形", Geometry::Triangle),
                ("diamond", "菱形", Geometry::Diamond),
            ] {
                let button = if id == "rect" { "plain-rect" } else { id };
                group = group.child(
                    self.glyph(button, id, title, style.geometry == g, cx)
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.style.geometry = g;
                            s.style_changed(cx)
                        })),
                )
            }
            let radius = if style.geometry == Geometry::Round {
                group = group
                    .child(icon("radius", MUTED, 16.))
                    .child(self.adjust(Metric::Radius, cx));
                16. + 75.
            } else {
                0.
            };
            bar.add(group, 4. * 28. + radius, false);
        }
        if shape {
            let mut group = row().flex_none();
            for (id, title, on) in [
                ("border-only", "仅边框", !style.filled),
                (
                    "border-fill",
                    "边框和填充",
                    style.filled && style.fill_ink.is_some(),
                ),
                (
                    "fill-only",
                    "仅填充",
                    style.filled && style.fill_ink.is_none(),
                ),
            ] {
                group = group.child(self.glyph(id, id, title, on, cx).on_click(cx.listener(
                    move |s, _, _, cx| {
                        let [r, g, b, _] = s.style.color;
                        s.style.filled = id != "border-only";
                        if id == "border-fill" {
                            s.style.fill_ink.get_or_insert([r, g, b, 78]);
                        } else if id == "fill-only" {
                            s.style.fill_ink = None;
                        }
                        s.style_changed(cx)
                    },
                )))
            }
            let fill = style.filled && style.fill_ink.is_some();
            if fill {
                group = group.child(self.ink_button(Ink::Fill, cx))
            }
            bar.add(group, 3. * 28. + if fill { 26. } else { 0. }, true);
        }
        if (shape && (!style.filled || style.fill_ink.is_some()))
            || matches!(t, Tool::Line | Tool::Polyline | Tool::Pen | Tool::Arrow)
        {
            let mut group = row().flex_none();
            for (id, title, line) in [
                ("stroke-solid", "实线", LineStyle::Solid),
                ("stroke-dashed", "虚线", LineStyle::Dashed),
                ("stroke-dotted", "点线", LineStyle::Dotted),
            ] {
                group = group.child(self.glyph(id, id, title, style.line == line, cx).on_click(
                    cx.listener(move |s, _, _, cx| {
                        s.style.line = line;
                        s.style_changed(cx)
                    }),
                ))
            }
            bar.add(group, 3. * 28., true);
        }
        if !matches!(t, Tool::Mask | Tool::Text | Tool::Eraser | Tool::Stamp)
            && (!shape || !style.filled || style.fill_ink.is_some())
        {
            let mut group = row().flex_none().gap(px(1.));
            // Reserve enough space for the widest variant (radius, fill and
            // optional selection actions) to keep presets stable while styling.
            let rect_space = 955. + if self.picked.is_some() { 83. } else { 0. };
            let presets: &[u32] = if t == Tool::Rect && room_on_right < rect_space {
                &[]
            } else {
                &[2, 3, 6, 10]
            };
            for &width in presets {
                group = group.child(
                    row()
                        .id(("width", width as usize))
                        .size(px(22.))
                        .rounded_md()
                        .cursor_pointer()
                        .justify_center()
                        .hover(|s| s.bg(tone(HOVER)))
                        .when(style.width == width, |s| s.bg(tone(GREEN)))
                        .child(
                            div()
                                .size(px((width + 2) as f32))
                                .rounded_full()
                                .bg(tone(if style.width == width { TEAL } else { MUTED })),
                        )
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.style.width = width;
                            s.style_changed(cx)
                        })),
                )
            }
            bar.add(
                group.child(self.adjust(Metric::Width, cx)),
                75. + presets.len() as f32 * 23.,
                true,
            );
        }
        if t == Tool::Text {
            let face_width = if matches!(style.family, Typeface::Custom(_)) && width >= 320. {
                152.
            } else {
                62.
            };
            let text = row()
                .flex_none()
                .gap(px(2.))
                .child(
                    row()
                        .id("face")
                        .cursor_pointer()
                        .h(px(28.))
                        .gap(px(3.))
                        .rounded(px(6.))
                        .w(px(face_width))
                        .px(px(5.))
                        .hover(|s| s.bg(tone(HOVER)))
                        .text_size(px(12.))
                        .child(div().min_w_0().truncate().child(style.family.label()))
                        .child(icon("chevron-down", MUTED, 13.))
                        .on_hover(self.hint("字体与字号", "", cx))
                        .on_click(
                            cx.listener(|s, _, w, cx| s.show_style_form(Panel::Font, 0, w, cx)),
                        ),
                )
                .child(self.adjust(Metric::Size, cx))
                .child(
                    self.glyph("bold", "bold", "加粗", style.bold, cx)
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.style.bold = !s.style.bold;
                            s.style_changed(cx)
                        })),
                )
                .child(
                    self.glyph(
                        "text-outline",
                        "type-stroke",
                        "文字描边",
                        style.outline > 0,
                        cx,
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.style.outline = if s.style.outline > 0 { 0 } else { 2 };
                        s.style_changed(cx)
                    })),
                );
            bar.add(text, face_width + 75. + 2. * 28. + 3. * 2., false);
            if style.outline > 0 {
                bar.add(
                    row()
                        .flex_none()
                        .gap(px(2.))
                        .child(self.ink_button(Ink::Outline, cx))
                        .child(self.adjust(Metric::Outline, cx)),
                    26. + 2. + 75.,
                    false,
                );
            }
            bar.add(
                self.glyph("background", "type-bg", "文字底色", style.filled, cx)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.style.filled = !s.style.filled;
                        s.style_changed(cx)
                    })),
                28.,
                false,
            );
        }
        if t == Tool::Stamp {
            bar.add(
                self.glyph("tiles", "grid", "平铺", style.filled, cx)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.style.filled = !s.style.filled;
                        s.style_changed(cx)
                    })),
                28.,
                false,
            )
        }
        let mut colors = row().flex_none().gap(px(3.));
        let mut color_width = 0.;
        if colored {
            colors = colors
                .child(self.swatches(None, cx))
                .child(self.ink_button(Ink::Primary, cx))
                .child(
                    self.glyph(
                        "eyedropper",
                        "eyedropper",
                        "吸取屏幕颜色",
                        self.picker.is_some(),
                        cx,
                    )
                    .on_click(cx.listener(|s, _, w, cx| s.start_picker(Ink::Primary, w, cx))),
                );
            color_width = 190. + 26. + 28. + 2. * 3.;
        }
        if matches!(
            t,
            Tool::Rect
                | Tool::Ellipse
                | Tool::Pen
                | Tool::Arrow
                | Tool::Line
                | Tool::Polyline
                | Tool::Text
                | Tool::Highlight
                | Tool::Stamp
        ) {
            let alpha = style.color[3];
            let next = match alpha {
                255 => 166,
                166 => 89,
                89 => 51,
                _ => 255,
            };
            // Keep opacity with the swatches unless the screen is too narrow.
            if width < 16. + color_width + 3. + 62. {
                bar.add(colors, color_width, true);
                colors = row().flex_none();
                color_width = 0.;
            }
            color_width += if color_width > 0. { 3. + 62. } else { 62. };
            colors = colors.child(
                row()
                    .id("alpha")
                    .w(px(62.))
                    .justify_center()
                    .h(px(28.))
                    .px(px(3.))
                    .cursor_pointer()
                    .rounded_md()
                    .gap(px(3.))
                    .on_hover(self.hint("不透明度", "", cx))
                    .hover(|s| s.bg(tone(HOVER)))
                    .child(icon("opacity", MUTED, 16.))
                    .child(muted(format!("{}%", (u32::from(alpha) * 100 + 127) / 255)))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.style.color[3] = next;
                        s.style_changed(cx)
                    })),
            );
        }
        if color_width > 0. {
            bar.add(colors, color_width, colored);
        }
        if matches!(t, Tool::Mask | Tool::Pixelate | Tool::Blur) {
            bar.add(
                self.glyph("redact", "privacy", "自动脱敏", false, cx)
                    .on_click(cx.listener(|s, _, w, cx| s.act("redact", w, cx))),
                28.,
                true,
            )
        }
        if self.picked.is_some() {
            let mut edit = row().flex_none();
            for (id, icon, title, key) in [
                ("edit", "edit", "编辑文字", "双击"),
                ("duplicate", "duplicate", "复制标注", "Ctrl+D"),
                ("delete", "trash", "删除标注", "Del"),
            ] {
                if id == "edit" && t != Tool::Text {
                    continue;
                }
                edit = edit.child(
                    self.tool_button(id, icon, (title, key), false, cx)
                        .h(px(28.)),
                );
            }
            let button = if cx.global::<Prefs>().minimal {
                30.
            } else {
                34.
            };
            bar.add(edit, button * if t == Tool::Text { 3. } else { 2. }, true)
        }
        bar.finish()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rgba_edits_are_lossless() {
        use super::{hex, parse_hex};
        for c in [[0, 13, 255, 1], [33, 53, 255, 255], [0, 0, 0, 0]] {
            assert_eq!(parse_hex(&hex(c)), Some(c))
        }
        assert_eq!(parse_hex("#a6C"), Some([170, 102, 204, 255]));
        assert_eq!(parse_hex("76d9"), Some([119, 102, 221, 153]));
        for s in ["0x12", "#g12", "##fff", "0", "蓝色", "0000000"] {
            assert!(parse_hex(s).is_none());
        }
    }
}
