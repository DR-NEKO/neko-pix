//! Read a deliberately small formatting subset. The reader never loads a
//! stylesheet, interprets a script or follows an image or link URL.
use super::{INK, MAX_LINES, SIZE, WHITE, WIDTH, hex, measure, text};
use anyhow::{Result, ensure};
use image::{Rgba, RgbaImage};
use quick_xml::{Reader, events::Event};
use unicode_segmentation::UnicodeSegmentation;
#[derive(Clone, Copy, Debug, PartialEq)]
struct Style {
    color: [u8; 4],
    bold: bool,
    line: bool,
    hidden: bool,
    code: bool,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            color: INK,
            bold: false,
            line: false,
            hidden: false,
            code: false,
        }
    }
}
impl Style {
    fn add(&mut self, tag: &str, attrs: &str) {
        match tag {
            "script" | "style" | "title" | "head" | "noscript" | "template" | "object"
            | "iframe" | "svg" => self.hidden = true,
            "strong" | "b" | "h1" | "h2" | "h3" | "th" => self.bold = true,
            "code" | "pre" => self.code = true,
            "a" => {
                self.color = [0, 115, 112, 255];
                self.line = true
            }
            "u" => self.line = true,
            _ => {}
        }
        for rule in attrs.split(';') {
            if let Some((name, value)) = rule.split_once(':') {
                let val = value.trim();
                match name.trim() {
                    "font-weight"
                        if val == "bold" || val.parse::<u32>().is_ok_and(|n| n >= 600) =>
                    {
                        self.bold = true
                    }
                    "text-decoration" if val.contains("underline") => self.line = true,
                    "display" if val == "none" => self.hidden = true,
                    "color" => {
                        if let Some([r, g, b]) = hex(val) {
                            self.color = [r, g, b, 255]
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}
fn block(tag: &str) -> bool {
    matches!(
        tag,
        "p" | "div" | "section" | "li" | "h1" | "h2" | "h3" | "tr" | "pre" | "blockquote"
    )
}
fn spans(html: &str) -> Result<Vec<(Style, String)>> {
    ensure!(html.len() <= 256 * 1024, "富文本过大");
    let mut reader = Reader::from_str(html);
    reader.config_mut().check_end_names = false;
    reader.config_mut().allow_unmatched_ends = true;
    let mut style = Style::default();
    let mut stack = vec![];
    let mut out: Vec<(Style, String)> = vec![];
    let mut chars = 0;
    let mut new_line = false;
    loop {
        let event = reader.read_event()?;
        let content = match &event {
            Event::Eof => break,
            Event::Start(v) | Event::Empty(v) => {
                let tag = String::from_utf8_lossy(v.name().as_ref()).to_ascii_lowercase();
                if matches!(tag.as_str(), "br" | "hr") {
                    new_line = !style.hidden;
                    continue;
                }
                if matches!(event, Event::Empty(_))
                    || matches!(
                        tag.as_str(),
                        "img"
                            | "meta"
                            | "input"
                            | "link"
                            | "source"
                            | "wbr"
                            | "col"
                            | "base"
                            | "area"
                            | "embed"
                    )
                {
                    continue;
                }
                ensure!(stack.len() < 128, "富文本嵌套过深");
                stack.push((tag.clone(), style));
                if block(&tag) && !style.hidden {
                    new_line = true
                }
                let mut css = String::new();
                for a in v.attributes().flatten() {
                    if a.key.as_ref().eq_ignore_ascii_case(b"style") {
                        css = String::from_utf8_lossy(&a.value).to_ascii_lowercase()
                    }
                    if a.key.as_ref().eq_ignore_ascii_case(b"color") {
                        css = format!("color:{}", String::from_utf8_lossy(&a.value))
                    }
                }
                style.add(&tag, &css);
                continue;
            }
            Event::End(v) => {
                let tag = String::from_utf8_lossy(v.name().as_ref()).to_ascii_lowercase();
                if let Some(i) = stack.iter().rposition(|(key, _)| *key == tag) {
                    style = stack[i].1;
                    stack.truncate(i)
                }
                if block(&tag) && !style.hidden {
                    new_line = true
                }
                continue;
            }
            _ if style.hidden => continue,
            Event::Text(v) => v.decode()?.into_owned(),
            Event::GeneralRef(v) => {
                let reference = format!("&{};", v.decode()?);
                quick_xml::escape::unescape(&reference)
                    .map(|s| s.into_owned())
                    .unwrap_or(reference)
            }
            _ => continue,
        };
        let mut value = if style.code {
            content.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            content.replace(['\t', '\n', '\r'], " ")
        };
        if value.trim().is_empty() && (new_line || out.is_empty()) {
            continue;
        }
        if new_line && !out.is_empty() {
            value.insert(0, '\n')
        }
        new_line = false;
        chars += value.chars().count();
        ensure!(chars <= 8192, super::TOO_LONG);
        if let Some(last) = out.last_mut()
            && last.0 == style
        {
            last.1.push_str(&value)
        } else {
            out.push((style, value))
        }
    }
    ensure!(!out.is_empty(), "富文本里没有可显示的文字");
    Ok(out)
}
pub fn render(html: &str) -> Result<(RgbaImage, String)> {
    let spans = spans(html)?;
    let mut glyphs = vec![];
    let mut raw = String::new();
    let (mut x, mut width) = (0f32, 0f32);
    let mut line = 0usize;
    for (style, value) in &spans {
        raw.push_str(value);
        for g in value.graphemes(true) {
            if g == "\n" {
                x = 0.;
                line += 1;
                continue;
            }
            let dx = measure(g, SIZE)?;
            if x + dx > WIDTH {
                x = 0.;
                line += 1;
            }
            ensure!(line < MAX_LINES, super::TOO_LONG);
            glyphs.push((*style, g, x.round() as i32, 32 * line as i32, dx));
            x += dx;
            width = width.max(x)
        }
    }
    ensure!(!raw.trim().is_empty(), "富文本为空");
    let mut img = RgbaImage::from_pixel(
        (width.ceil() as u32 + 42).max(84),
        64 + line as u32 * 32,
        WHITE,
    );
    for (style, g, x, y, dx) in glyphs {
        let x = x + 20;
        let y = y + 20;
        if style.code || style.line {
            let mut start = if style.code { y - 2 } else { y + 23 };
            let color = if style.code {
                [231, 240, 242, 255]
            } else {
                style.color
            };
            while start <= y + 23 {
                for xx in x..x + dx.ceil() as i32 {
                    img[(xx as u32, start as u32)] = Rgba(color);
                }
                start += 1;
            }
        }
        text(&mut img, (x, y), g, SIZE, style.color);
        if style.bold {
            text(&mut img, (x + 1, y), g, SIZE, style.color);
        }
    }
    Ok((img, raw))
}
#[cfg(test)]
mod tests {
    use super::{INK, spans};
    #[test]
    fn scripts_images_and_external_metadata_never_become_card_content() {
        let runs=spans(r##"<head><style>a{color:red}</style></head><div><b>Safe</b> &amp; <span style="color:#00f">Blue</span><br><a href="https://example.invalid/">Label</a><script>hidden</script><img src="file:///tmp/missing"></div>"##).unwrap();
        assert_eq!(
            runs.iter().map(|(_, s)| s.as_str()).collect::<String>(),
            "Safe & Blue\nLabel"
        );
        assert!(runs[0].0.bold && runs[0].0.color == INK);
        assert!(
            runs.iter()
                .any(|(s, text)| text == "Blue" && s.color == [0, 0, 255, 255])
        );
    }
}
