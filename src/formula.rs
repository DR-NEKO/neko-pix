//! Standalone math typesetting. This parses math expressions locally. It
//! never invokes a TeX distribution or interpolates user input in a command.
use crate::{document::Document, input::TextInput, ui::*};
use anyhow::{Context as _, Result, bail, ensure};
use gpui::{prelude::*, *};
use image::RgbaImage;
use latex_rust::{Color, Dim, MathFont, MathStyle, PngOptions};
use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};

const PRESETS: [(&str, &str); 5] = [
    ("积分", r"\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}"),
    ("分式", r"x=\frac{-b\pm\sqrt{b^2-4ac}}{2a}"),
    ("求和", r"\sum_{k=1}^{n} k = \frac{n(n+1)}{2}"),
    ("矩阵", r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}"),
    ("极限", r"\lim_{x\to 0}\frac{\sin x}{x}=1"),
];
const INKS: [u32; 6] = [0x162a39, 0x007b6a, 0x3568c6, 0x7351bf, 0xce475a, 0xffffff];
const SIZES: [u32; 6] = [24, 32, 42, 56, 72, 96];

fn strip(source: &str) -> Result<&str> {
    let s = source.trim();
    let s = [("$$", "$$"), ("$", "$"), (r"\[", r"\]"), (r"\(", r"\)")]
        .into_iter()
        .find_map(|(a, b)| s.strip_prefix(a)?.strip_suffix(b))
        .unwrap_or(s)
        .trim();
    ensure!(!s.is_empty(), "请输入 LaTeX 数学表达式");
    ensure!(s.len() <= 8192, "公式超过 8192 字节，请分成多行或拆分");
    let mut depth = 0i32;
    let mut escape = false;
    for c in s.chars() {
        if escape {
            escape = false;
            continue;
        }
        match c {
            '\\' => escape = true,
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        ensure!(depth <= 48, "公式嵌套超过 48 层");
        ensure!(depth >= 0, "右大括号多了一个");
    }
    ensure!(depth == 0, "还缺少 {} 个右大括号", depth);
    // Keep macro expansion and document-level features outside a clipboard tool.
    for name in s.split('\\').skip(1) {
        let cmd = name
            .split(|c: char| !c.is_ascii_alphabetic())
            .next()
            .unwrap_or("");
        ensure!(
            !matches!(
                cmd,
                "input"
                    | "include"
                    | "includegraphics"
                    | "write"
                    | "read"
                    | "openout"
                    | "usepackage"
                    | "documentclass"
                    | "href"
                    | "url"
                    | "def"
                    | "edef"
                    | "gdef"
                    | "let"
                    | "newcommand"
                    | "renewcommand"
                    | "providecommand"
                    | "newenvironment"
                    | "csname"
            ),
            "只支持数学公式，无法使用 \\{cmd}"
        );
    }
    Ok(s)
}
pub fn raster(source: &str, size: u32, ink: u32) -> Result<RgbaImage> {
    static FONT: OnceLock<std::result::Result<MathFont, String>> = OnceLock::new();
    let math_face = FONT
        .get_or_init(|| MathFont::stix_two_math().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let source = strip(source)?;
    ensure!((12..=128).contains(&size), "字号范围为 12 到 128 px");
    let pt = Dim::from_i64(i64::from(size));
    let ast = latex_rust::parse(source).map_err(|e| anyhow::anyhow!("请检查公式语法  {e}"))?;
    let model = latex_rust::layout_with_em_size_pt(&ast, math_face, MathStyle::Display, &pt)
        .map_err(|e| anyhow::anyhow!("排版失败  {e}"))?;
    let w = (&model.width * &pt)
        .ceil_to_u32()
        .map_err(|_| anyhow::anyhow!("公式过宽"))?;
    let h = ((&model.depth + &model.height) * &pt)
        .ceil_to_u32()
        .map_err(|_| anyhow::anyhow!("公式过高"))?;
    ensure!(
        w > 0 && h > 0 && w <= 16384 && h <= 8192 && u64::from(w) * u64::from(h) <= 12_000_000,
        "公式尺寸无效或过大，请减小字号或拆分"
    );
    let opts = PngOptions {
        font_size_pt: pt,
        dpi: Dim::from_i64(72),
        display: true,
        color: Color::rgb((ink >> 16) as u8, (ink >> 8) as u8, ink as u8),
        ..PngOptions::default()
    };
    let png = latex_rust::render_png(&model, math_face, &opts)
        .map_err(|e| anyhow::anyhow!("无法绘制  {e}"))?;
    let math = image::load_from_memory_with_format(&png, image::ImageFormat::Png)?.to_rgba8();
    ensure!(
        math.as_chunks::<4>().0.iter().any(|p| p[3] != 0),
        "表达式中没有可显示的字符"
    );
    let pad = size.div_ceil(3);
    let mut result = RgbaImage::new(math.width() + pad * 2, math.height() + pad * 2);
    image::imageops::replace(&mut result, &math, pad.into(), pad.into());
    Ok(result)
}
pub fn file(source: &str, output: &str) -> Result<()> {
    let path = std::path::Path::new(output);
    ensure!(
        path.extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("png")),
        "输出文件应为 PNG"
    );
    let folder = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let stem = path
        .file_stem()
        .and_then(|v| v.to_str())
        .context("请指定 PNG 文件名")?;
    let image = raster(source, 42, INKS[0])?;
    let mut bytes = std::io::Cursor::new(vec![]);
    image.write_to(&mut bytes, image::ImageFormat::Png)?;
    println!(
        "{}",
        crate::export::commit(folder, stem, "png", &bytes.into_inner())?.display()
    );
    Ok(())
}
struct Sheet {
    edit: Entity<TextInput>,
    focus: FocusHandle,
    last: String,
    size: usize,
    color: usize,
    image: Option<Arc<RgbaImage>>,
    preview: Option<Arc<RenderImage>>,
    pending: Option<Task<()>>,
    generation: u64,
    waiting: Option<&'static str>,
    error: String,
    note: String,
    private: bool,
}
pub fn open(source: Option<String>, private: bool, cx: &mut App) {
    let d = cx.active_display().map(|d| d.id());
    let opts = options(Bounds::centered(d, size(px(714.), px(518.)), cx), false);
    let opening = cx.open_window(opts, move |win, cx| {
        win.set_window_title("公式贴图 · NekoPix");
        place(win, cx, 714., 518.);
        cx.new(|cx: &mut Context<Sheet>| {
            float_while_active(win, cx);
            let focus = cx.focus_handle();
            let edit = cx.new(|cx| {
                TextInput::multiline(source.unwrap_or_else(|| PRESETS[0].1.into()), 4, cx)
            });
            edit.update(cx, |f, cx| f.focus_all(win, cx));
            cx.observe_in(&edit, win, |s, f, w, cx| {
                if !f.read(cx).is_composing() && s.last != f.read(cx).text() {
                    s.refresh(w, cx)
                }
            })
            .detach();
            cx.on_release(|s, cx| {
                if let Some(img) = s.preview.take() {
                    cx.drop_image(img, None);
                }
            })
            .detach();
            let mut sheet = Sheet {
                edit,
                focus,
                size: 2,
                color: 0,
                last: String::new(),
                image: None,
                preview: None,
                pending: None,
                generation: 0,
                waiting: None,
                error: String::new(),
                note: String::new(),
                private,
            };
            sheet.refresh(win, cx);
            sheet
        })
    });
    cx.spawn(async move |cx| {
        if let Err(e) = opening.await {
            cx.update(|cx| crate::report(format!("无法打开公式贴图  {e}"), cx))
        }
    })
    .detach()
}
impl Sheet {
    fn refresh(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.generation += 1;
        self.last = self.edit.read(cx).text();
        self.error.clear();
        self.note.clear();
        self.waiting = None;
        self.image = None;
        self.pending = None;
        let (serial, source, size, ink) = (
            self.generation,
            self.last.clone(),
            SIZES[self.size],
            INKS[self.color],
        );
        self.pending = Some(cx.spawn_in(w, async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(118))
                .await;
            let result = cx
                .background_executor()
                .spawn(async move { raster(&source, size, ink) })
                .await;
            let _ = weak.update_in(cx, |s, win, cx| {
                if s.generation != serial {
                    return;
                }
                s.pending = None;
                if let Some(old) = s.preview.take() {
                    let _ = win.drop_image(old);
                }
                match result {
                    Ok(pix) => {
                        s.preview = Some(texture(pix.clone()));
                        s.image = Some(Arc::new(pix));
                        if let Some(op) = s.waiting.take() {
                            s.send(op, win, cx);
                        }
                    }
                    Err(e) => s.error = e.to_string(),
                }
                cx.notify()
            });
        }));
        cx.notify()
    }
    fn publish(&self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> Result<&'static str> {
        if key == "original" {
            ensure!(!self.last.is_empty(), "先输入公式");
            crate::copy_text(self.last.clone(), cx)?;
            return Ok("已复制 LaTeX 源码");
        }
        let image = self.image.as_ref().context("请先修正公式")?;
        match key {
            "pin" => {
                let mut doc = Document::new((**image).clone());
                doc.meta.original = Some(self.last.clone().into());
                doc.meta.private = self.private;
                crate::pin::open(doc, None, cx);
                w.remove_window();
                Ok("")
            }
            "copy" => {
                crate::copy_image((**image).clone(), cx)?;
                Ok("已复制透明图片")
            }
            "save-as" => {
                crate::save_as::open((**image).clone(), cx);
                Ok("")
            }
            _ => bail!("请选择输出方式"),
        }
    }
    fn send(&mut self, key: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        if self.edit.read(cx).is_composing() {
            return;
        }
        if self.edit.read(cx).text() != self.last {
            self.refresh(w, cx)
        }
        if key != "original" && self.pending.is_some() {
            self.waiting = Some(key);
            self.note = "排版后继续…".into()
        } else {
            self.note = match self.publish(key, w, cx) {
                Ok(s) => s.into(),
                Err(e) => e.to_string(),
            }
        }
        cx.notify();
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.edit.read(cx).is_composing() || e.is_held {
            return;
        }
        let k = &e.keystroke;
        let m = k.modifiers;
        match k.key.as_str() {
            "escape" => w.remove_window(),
            "enter" if m.control => self.send("pin", w, cx),
            "enter" => self.edit.update(cx, |v, cx| v.newline(w, cx)),
            "s" if m.control => self.send("save-as", w, cx),
            "c" if m.control && m.shift => self.send("original", w, cx),
            "c" if m.control && m.alt => self.send("copy", w, cx),
            _ => return,
        }
        cx.stop_propagation()
    }
}

impl Render for Sheet {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = f32::from(w.viewport_size().width) < 610.;
        let mut examples = row()
            .gap(px(4.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("LaTeX"))
            .child(spacer());
        for (i, (name, value)) in PRESETS.into_iter().enumerate() {
            if narrow && i > 2 {
                break;
            }
            examples = examples.child(
                dynamic(("example", i), "", name, value == self.last)
                    .h(px(26.))
                    .px(px(7.))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.edit.update(cx, |f, cx| {
                            f.set(value.into(), cx);
                            f.focus_all(w, cx)
                        });
                        s.refresh(w, cx)
                    })),
            )
        }
        let mut style = row().gap(px(4.)).child(muted("字号"));
        for (i, n) in SIZES.into_iter().enumerate() {
            style = style.child(
                dynamic(("em", i), "", n.to_string(), i == self.size)
                    .h(px(27.))
                    .min_w(px(28.))
                    .px(px(5.))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.size = i;
                        s.refresh(w, cx)
                    })),
            )
        }
        style = style
            .child(spacer())
            .when(!narrow, |d| d.child(muted("字色")));
        for (i, n) in INKS.into_iter().enumerate() {
            style = style.child(
                div()
                    .id(("ink", i))
                    .size(px(if narrow { 22. } else { 27. }))
                    .rounded_full()
                    .p(px(2.))
                    .border_2()
                    .border_color(tone(if i == self.color { TEAL } else { WHITE }))
                    .cursor_pointer()
                    .hover(|d| d.border_color(tone(0xa1d8d1)))
                    .child(
                        div()
                            .size_full()
                            .rounded_full()
                            .bg(rgb(n))
                            .border_1()
                            .border_color(rgba(0x8293aa44)),
                    )
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.color = i;
                        s.refresh(w, cx)
                    })),
            )
        }
        let dark = INKS[self.color] == 0xffffff;
        let mut canvas = div()
            .relative()
            .flex()
            .flex_1()
            .min_h(px(95.))
            .items_center()
            .justify_center()
            .p(px(21.))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(rgb(if dark { 0x293644 } else { 0xeff6f6 }));
        if let Some(preview) = self.preview.clone() {
            canvas = canvas.child(
                img(preview)
                    .size_full()
                    .object_fit(ObjectFit::ScaleDown)
                    .when(self.pending.is_some(), |d| d.opacity(0.46)),
            )
        } else if !self.error.is_empty() {
            canvas = canvas.child(
                div()
                    .max_w(px(525.))
                    .text_size(px(14.))
                    .text_color(rgb(if dark { 0xffbb98 } else { 0xa93c37 }))
                    .line_clamp(4)
                    .child(self.error.clone()),
            )
        } else {
            canvas = canvas.child(muted("正在排版…"))
        }
        let note = if !self.note.is_empty() {
            self.note.clone()
        } else if let Some(img) = self.image.as_ref() {
            format!("{} × {} px   ·   透明背景", img.width(), img.height())
        } else {
            "本地排版".into()
        };
        let button = |id: &'static str, glyph, label| {
            action(id, glyph, label, false)
                .px(px(if narrow { 5. } else { 9. }))
                .when(
                    self.pending.is_none() && self.image.is_none() && id != "original",
                    |d| d.opacity(0.45),
                )
                .on_click(cx.listener(move |s, _, w, cx| s.send(id, w, cx)))
        };
        surface(cx)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(titlebar(
                "formula",
                if self.private {
                    "私密公式贴图"
                } else {
                    "公式贴图"
                },
            ))
            .child(
                div()
                    .id("expression-body")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(15.))
                    .gap(px(12.))
                    .child(
                        flat()
                            .flex_none()
                            .px(px(13.))
                            .py(px(10.))
                            .gap(px(7.))
                            .child(examples)
                            .child(self.edit.clone()),
                    )
                    .child(
                        flat()
                            .flex_1()
                            .min_h(px(161.))
                            .p(px(12.))
                            .gap(px(9.))
                            .child(style)
                            .child(canvas),
                    ),
            )
            .child(
                row()
                    .flex_none()
                    .h(px(60.))
                    .px(px(15.))
                    .gap(px(5.))
                    .bg(tone(WHITE))
                    .border_t_1()
                    .border_color(tone(HAIR))
                    .child(muted(note).flex_1().min_w_0().truncate())
                    .child(button("original", "text", "复制源码"))
                    .child(button("save-as", "save-as", "另存为"))
                    .child(button(
                        "pin",
                        "pin",
                        if narrow { "贴图" } else { "贴图  Ctrl ↵" },
                    ))
                    .child(button("copy", "copy", "复制图片")),
            )
    }
}
#[cfg(test)]
mod tests {
    use super::{INKS, PRESETS, raster, strip};
    #[test]
    fn display_examples_have_transparent_margins_and_colored_ink() {
        for (_, s) in PRESETS {
            let img = raster(s, 42, INKS[1]).unwrap();
            assert_eq!(img.get_pixel(0, 0)[3], 0);
            assert!(img.width() > 64 && img.height() > 50);
            assert!(img.pixels().filter(|p| p[3] > 175 && p[1] > p[0]).count() > 75);
        }
    }
    #[test]
    fn syntax_never_invokes_a_tex_engine_and_checks_dimensions() {
        assert_eq!(strip(r"  \[x^2\] ").unwrap(), "x^2");
        assert_eq!(strip("$$x$$").unwrap(), "x");
        for s in [
            "",
            r"{",
            r"x}",
            r"\def\infinite{\infinite}",
            r"\input{file}",
            r"\href{url}{a}",
            r"\notacommand",
            r"\rule{20000pt}{20000pt}",
        ] {
            assert!(raster(s, 32, 0).is_err(), "{s}");
        }
        assert!(raster(&"{".repeat(500), 42, 0).is_err());
    }
}
