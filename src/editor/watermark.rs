use super::*;
use anyhow::{Result, ensure};
use image::{Rgba, imageops};
use imageproc::geometric_transformations::{Interpolation, rotate_about_center};
#[derive(Default, Clone, Copy, PartialEq)]
enum Source {
    #[default]
    Text,
    File,
    Clipboard,
}
pub(super) struct Options {
    source: Source,
    tiles: bool,
    diagonal: bool,
    alpha: u8,
    color: u32,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            source: Source::Text,
            tiles: false,
            diagonal: false,
            alpha: 89,
            color: 0x132734,
        }
    }
}
fn rotate(bitmap: &RgbaImage) -> RgbaImage {
    let angle = -0.39f32;
    let (sin, cos) = (angle.sin().abs(), angle.cos());
    let (w, h) = (bitmap.width() as f32, bitmap.height() as f32);
    let (sw, sh) = (
        (w * cos + h * sin).ceil() as u32 + 4,
        (w * sin + h * cos).ceil() as u32 + 4,
    );
    // Pad to avoid clipping the unrotated input before the transform.
    let (pw, ph) = (sw.max(bitmap.width()), sh.max(bitmap.height()));
    let mut padded = RgbaImage::new(pw, ph);
    imageops::overlay(
        &mut padded,
        bitmap,
        ((pw - bitmap.width()) / 2).into(),
        ((ph - bitmap.height()) / 2).into(),
    );
    let rotated = rotate_about_center(&padded, angle, Interpolation::Bilinear, Rgba([0; 4]));
    imageops::crop_imm(&rotated, (pw - sw) / 2, (ph - sh) / 2, sw, sh).to_image()
}
impl Editor {
    pub(super) fn watermark_sheet(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.panel = Some(Panel::Stamp);
        let width = (self.local_area().w / 4).clamp(60, 360);
        self.fields = Fields::new([String::new(), width.to_string()], cx);
        self.fields.focus(0, win, cx);
        self.hidden = false;
        self.notice.clear();
        cx.notify()
    }
    pub(super) fn watermark_insert(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let result = self.make_watermark(cx);
        match result {
            Ok(()) => {
                self.close_panel(w, cx);
                self.notice.clear();
            }
            Err(e) => {
                self.notice = format!("{e:#}");
                cx.notify();
            }
        }
    }
    fn make_watermark(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let area = self.local_area();
        let content = self.fields.text(0, cx);
        let requested = self
            .fields
            .text(1, cx)
            .parse::<u32>()
            .map_err(|_| anyhow::anyhow!("请填写整数宽度"))?;
        ensure!(
            (1..=4096).contains(&requested),
            "水印宽度应为 1 到 4096 像素"
        );
        let image = match self.stamp.source {
            Source::File => crate::read_image(&crate::export::directory(&content)?)?,
            Source::Clipboard => crate::load_pin(None, cx)?.render(),
            Source::Text => {
                ensure!(
                    !content.is_empty() && content.chars().count() <= 90,
                    "请输入 1 到 90 字的水印"
                );
                let (width, height) = crate::annotations::measure_label(&content, 60.);
                let mut image = RgbaImage::new(width + 10, height + 8);
                let [_, r, g, b] = self.stamp.color.to_be_bytes();
                crate::annotations::text(&mut image, (4, 3), &content, 60., [r, g, b, 255]);
                ensure!(image.pixels().any(|p| p[3] > 0), "缺少对应字体");
                image
            }
        };
        let stamp = if self.stamp.diagonal {
            rotate(&thumbnail(&image, 2048, 2048))
        } else {
            image
        };
        let zoom = (requested.min(area.w as u32) as f32 / stamp.width() as f32)
            .min(area.h.min(4096) as f32 / stamp.height() as f32);
        let (width, height) = (
            (zoom * stamp.width() as f32).round().max(1.) as i32,
            (zoom * stamp.height() as f32).round().max(1.) as i32,
        );
        let stamp = crate::export::resize_alpha(&stamp, width as u32, height as u32);
        let (x, y) = if self.stamp.tiles {
            ((area.w - width) / 2, (area.h - height) / 2)
        } else {
            ((area.w - width - 14).max(0), (area.h - height - 14).max(0))
        };
        let style = Style {
            color: [0, 0, 0, self.stamp.alpha],
            filled: self.stamp.tiles,
            ..Style::default()
        };
        self.marks
            .stamp(stamp, Rect::new(x, y, width, height), style);
        self.picked = Some(self.marks.len() - 1);
        self.style = style;
        self.tool = Tool::Move;
        self.dirty = true;
        Ok(())
    }
    pub(super) fn watermark_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Context<Self>) {
        if self.fields.composing(cx) {
            return;
        }
        match k.key.as_str() {
            "escape" => self.close_panel(w, cx),
            "enter" => self.watermark_insert(w, cx),
            "tab" if self.stamp.source != Source::Clipboard => {
                self.fields.advance(k.modifiers.shift, w, cx)
            }
            _ => {}
        }
    }
    pub(super) fn watermark_view(&self, cx: &Context<Self>) -> Div {
        let options = &self.stamp;
        let mut modes = row().gap(px(6.));
        for (key, title, mode) in [
            ("text", "文字", Source::Text),
            ("image", "本机图片", Source::File),
            ("clipboard", "剪贴板", Source::Clipboard),
        ] {
            modes = modes.child(
                action(key, key, title, options.source == mode)
                    .flex_1()
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if s.stamp.source != mode {
                            s.fields.set(0, String::new(), cx)
                        }
                        s.stamp.source = mode;
                        s.notice.clear();
                        if mode != Source::Clipboard {
                            s.fields.focus(0, w, cx)
                        } else {
                            s.focus.focus(w, cx)
                        }
                        cx.notify();
                    })),
            )
        }
        let mut style = row().gap(px(5.));
        if options.source == Source::Text {
            for c in [0x132734, 0xffffff, 0x008578, 0xf75749, 0x478bfc] {
                style = style.child(
                    row()
                        .id(("color", c))
                        .size(px(21.))
                        .rounded_full()
                        .border_1()
                        .border_color(tone(HAIR))
                        .bg(rgb(c))
                        .justify_center()
                        .cursor_pointer()
                        .when(c == options.color, |d| {
                            d.child(icon(
                                "check",
                                if c == 0xffffff { 0x132734 } else { WHITE },
                                15.,
                            ))
                        })
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.stamp.color = c;
                            cx.notify()
                        })),
                );
            }
        }
        style = style.child(spacer()).child(muted("不透明度"));
        for (label, a) in [("20%", 51), ("35%", 89), ("65%", 166), ("100%", 255)] {
            style = style.child(
                chip(label, "", label, a == options.alpha).on_click(cx.listener(
                    move |s, _, _, cx| {
                        s.stamp.alpha = a;
                        cx.notify()
                    },
                )),
            )
        }
        let sheet =
            card()
                .w(px(441.))
                .child(
                    heading("droplet", "添加水印").child(spacer()).child(
                        chip("dismiss", "close", "", false)
                            .on_click(cx.listener(|s, _, w, cx| s.close_panel(w, cx))),
                    ),
                )
                .child(modes)
                .child(
                    row()
                        .gap(px(12.))
                        .when(options.source != Source::Clipboard, |d| {
                            d.child(self.fields.field(
                                0,
                                if options.source == Source::Text {
                                    "水印文字"
                                } else {
                                    "图片绝对路径或 ~/ 路径"
                                },
                            ))
                        })
                        .child(div().w(px(95.)).child(self.fields.field(1, "宽度 px"))),
                )
                .child(style)
                .child(
                    row()
                        .gap(px(6.))
                        .child(
                            chip("grid", "grid", "平铺", options.tiles).on_click(cx.listener(
                                |s, _, _, cx| {
                                    s.stamp.tiles = !s.stamp.tiles;
                                    cx.notify()
                                },
                            )),
                        )
                        .child(chip("angle", "rotate", "倾斜", options.diagonal).on_click(
                            cx.listener(|s, _, _, cx| {
                                s.stamp.diagonal = !s.stamp.diagonal;
                                cx.notify()
                            }),
                        ))
                        .child(spacer())
                        .child(
                            action("ok", "check", "添加", true)
                                .on_click(cx.listener(|s, _, w, cx| s.watermark_insert(w, cx))),
                        ),
                )
                .child(muted(if self.notice.is_empty() {
                    "添加后可拖动、调整大小和撤销。".into()
                } else {
                    self.notice.clone()
                }));
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x22334455))
            .child(sheet)
    }
}
