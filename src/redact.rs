//! Suggest regions, never silently declare an image safe. Candidate contents
//! stay local in memory only while the review is open. The editor commits
//! ordinary opaque masks after explicit confirmation.
use crate::{
    codes::Code,
    document::Rect,
    ocr::{OcrResult, Word},
};
use image::RgbaImage;
use regex::Regex;
use std::{collections::VecDeque, ops::Range, sync::LazyLock};

pub const LIMIT: usize = 384;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Phone,
    Mail,
    Address,
    Site,
    Alias,
    Code,
    Avatar,
    Manual,
}
impl Kind {
    pub const ALL: [Kind; 8] = [
        Self::Phone,
        Self::Mail,
        Self::Address,
        Self::Site,
        Self::Alias,
        Self::Code,
        Self::Avatar,
        Self::Manual,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Phone => "电话",
            Self::Mail => "邮箱",
            Self::Address => "IP",
            Self::Site => "网址",
            Self::Alias => "昵称",
            Self::Code => "条码",
            Self::Avatar => "头像",
            Self::Manual => "手动",
        }
    }
}
#[derive(Clone)]
pub struct Candidate {
    pub kind: Kind,
    pub area: Rect,
    key: String,
    pub enabled: bool,
}
impl Candidate {
    pub fn manual(area: Rect) -> Self {
        Self {
            kind: Kind::Manual,
            key: String::new(),
            area,
            enabled: true,
        }
    }
    pub fn duplicate_of(&self, b: &Self) -> bool {
        self.kind != Kind::Manual && self.kind == b.kind && self.key == b.key
    }
}
fn padded(r: Rect, pad: i32, area: Rect) -> Rect {
    Rect::new(r.x - pad, r.y - pad, r.w + 2 * pad, r.h + 2 * pad)
        .intersect(area)
        .unwrap_or(r)
}
fn normal(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            '！'..='～' => char::from_u32(ch as u32 - 0xfee0).unwrap(),
            '。' => '.',
            _ => ch,
        })
        .collect()
}
fn add(result: &mut Vec<Candidate>, kind: Kind, area: Rect, key: String) {
    if result.len() >= LIMIT
        || result.iter().any(|c| {
            c.kind == kind
                && c.area.intersect(area).is_some_and(|v| {
                    i64::from(v.w) * i64::from(v.h) * 10
                        >= i64::from(area.w) * i64::from(area.h) * 8
                })
        })
    {
        return;
    }
    result.push(Candidate {
        kind,
        area,
        key,
        enabled: true,
    });
}
pub fn from_codes(codes: Vec<Code>) -> Vec<Candidate> {
    codes
        .into_iter()
        .take(LIMIT)
        .map(|c| Candidate {
            kind: Kind::Code,
            key: c.value,
            area: c.bounds,
            enabled: true,
        })
        .collect()
}
static PATTERNS: LazyLock<Vec<(Kind, Regex)>> = LazyLock::new(|| {
    [
        (Kind::Mail,r"(?i)[a-z0-9._%+\-]+@[a-z0-9.-]+\.[a-z]{2,24}"),
        (Kind::Site,r#"(?i)(?:https?://|www\.)[a-z0-9][a-z0-9_.:/?=%&+#@~\-]{2,}"#),
        (Kind::Address,r"(?:[0-9]{1,3}\.){3}[0-9]{1,3}"),
        (Kind::Address,r"(?i)[0-9a-f:]*:[0-9a-f:]*:[0-9a-f:]+"),
        (Kind::Phone,r"(?:\+?86[- ]?)?1[3-9][0-9][- ]?[0-9]{4}[- ]?[0-9]{4}"),
        (Kind::Phone,r"(?:\+[1-9][0-9]{0,2}[- ]?)?(?:\([0-9]{2,4}\)|0[0-9]{2,3}|[0-9]{3})[- ][0-9]{3,4}[- ][0-9]{4}"),
        (Kind::Alias,r"(?i)(?:昵称|暱稱|用户名|联系人|用户|user(?:name)?|name|nickname)\s*[:=]\s*([\p{L}\p{N}._\-]{2,40})"),
        (Kind::Alias,r"@[\p{L}\p{N}._\-]{2,32}"),
    ].into_iter().map(|(k,p)|(k,Regex::new(p).unwrap())).collect()
});
// Conservative geometry: a partial-word match hides the entire word. The
// OCR engine's word bounds are more reliable than per-glyph interpolation.
fn detect_line(out: &mut Vec<Candidate>, words: &[Word], area: Rect) {
    let mut line = String::new();
    let mut offsets: Vec<(Range<usize>, Rect)> = Vec::new();
    for word in words {
        let (x, y, w, h) = word.rect;
        let Some(rect) = Rect::new(x, y, w as i32, h as i32).intersect(area) else {
            continue;
        };
        if let Some((_, prev)) = offsets.last() {
            let gap = x - (prev.x + prev.w);
            if gap > (rect.h.min(prev.h) / 4).max(2) {
                line.push(' ');
            }
        }
        let start = line.len();
        line.push_str(&normal(&word.text));
        offsets.push((start..line.len(), rect));
    }
    let mut used: Vec<Range<usize>> = vec![];
    for (kind, rx) in PATTERNS.iter() {
        for captures in rx.captures_iter(&line) {
            if out.len() >= LIMIT {
                return;
            }
            let found = captures.get(1).unwrap_or_else(|| captures.get(0).unwrap());
            let span = found.range();
            if used
                .iter()
                .any(|r| r.start < span.end && r.end > span.start)
            {
                continue;
            }
            let value = found.as_str();
            if *kind == Kind::Address && value.parse::<std::net::IpAddr>().is_err() {
                continue;
            }
            if matches!(*kind, Kind::Phone | Kind::Address)
                && (line[..span.start].ends_with(|c: char| c.is_ascii_digit())
                    || line[span.end..].starts_with(|c: char| c.is_ascii_digit()))
            {
                continue;
            }
            let key = if *kind == Kind::Phone {
                let number = value
                    .chars()
                    .filter(char::is_ascii_digit)
                    .collect::<String>();
                if number.len() == 13 && number.starts_with("86") {
                    number[2..].into()
                } else {
                    number
                }
            } else {
                value.trim_start_matches('@').to_lowercase()
            };
            let start = offsets.partition_point(|(r, _)| r.end <= span.start);
            let Some(bounds) = offsets[start..]
                .iter()
                .take_while(|(r, _)| r.start < span.end)
                .map(|(_, r)| *r)
                .reduce(|a, b| {
                    let x = a.x.min(b.x);
                    let y = a.y.min(b.y);
                    Rect::new(
                        x,
                        y,
                        (a.x + a.w).max(b.x + b.w) - x,
                        (a.y + a.h).max(b.y + b.h) - y,
                    )
                })
            else {
                continue;
            };
            let pad = (bounds.h / 6).clamp(3, 12);
            add(out, *kind, padded(bounds, pad, area), key);
            used.push(span)
        }
    }
}
/// Look for a compact high-contrast square/circle next to a nickname. Avoid
/// identifying faces or treating arbitrary photos in a page as people.
fn avatar(img: &RgbaImage, anchor: Rect) -> Option<(Rect, String)> {
    let h = anchor.h.clamp(12, 64);
    let size = (h * 6).min(256);
    let box_ =
        Rect::new(anchor.x - size, anchor.y - 2 * h, size - 3, 6 * h).intersect(Rect::of(img))?;
    if box_.w < h || box_.h < h {
        return None;
    }
    let pixel = |x: i32, y: i32| img[((box_.x + x) as u32, (box_.y + y) as u32)].0;
    let mut bins = [0u32; 4096];
    for y in (0..box_.h).step_by(3) {
        for x in (0..box_.w).step_by(3) {
            let [r, g, b, _] = pixel(x, y);
            let code =
                (usize::from(r >> 4) << 8) | (usize::from(g >> 4) << 4) | usize::from(b >> 4);
            bins[code] += 1;
        }
    }
    let bg = bins.iter().enumerate().max_by_key(|(_, n)| *n)?.0;
    let bg = [(bg >> 8) as u8, ((bg >> 4) & 15) as u8, (bg & 15) as u8].map(|v| v * 16 + 7);
    let mut cells = vec![false; (box_.w * box_.h) as usize];
    let index = |x: i32, y: i32| (y * box_.w + x) as usize;
    for y in 0..box_.h {
        for x in 0..box_.w {
            let [r, g, b, a] = pixel(x, y);
            cells[index(x, y)] = a > 192
                && r.abs_diff(bg[0])
                    .max(g.abs_diff(bg[1]))
                    .max(b.abs_diff(bg[2]))
                    > 38;
        }
    }
    let mut best = None;
    let mut weight = 0;
    let mut queue = VecDeque::new();
    for y in 0..box_.h {
        for x in 0..box_.w {
            if !std::mem::take(&mut cells[index(x, y)]) {
                continue;
            }
            queue.push_back((x, y));
            let (mut x0, mut x1, mut y0, mut y1, mut count) = (x, x, y, y, 0);
            while let Some((a, b)) = queue.pop_front() {
                count += 1;
                x0 = x0.min(a);
                y0 = y0.min(b);
                x1 = x1.max(a);
                y1 = y1.max(b);
                for (u, v) in [(a - 1, b), (a + 1, b), (a, b - 1), (a, b + 1)] {
                    if u >= 0
                        && v >= 0
                        && u < box_.w
                        && v < box_.h
                        && std::mem::take(&mut cells[index(u, v)])
                    {
                        queue.push_back((u, v))
                    }
                }
            }
            let (w, t) = (x1 - x0 + 1, y1 - y0 + 1);
            if w < h
                || t < h
                || w > h * 5
                || t > h * 5
                || w * 4 > t * 5
                || t * 4 > w * 5
                || count * 10 < 4 * w * t
                || count < weight
            {
                continue;
            }
            let r = Rect::new(box_.x + x0, box_.y + y0, w, t);
            if r.y > anchor.y + anchor.h || r.y + t < anchor.y || anchor.x - (r.x + w) > h * 3 {
                continue;
            }
            let mut key = String::new();
            for j in 1..=3 {
                for i in 1..=3 {
                    let p = pixel(x0 + i * w / 4, y0 + j * t / 4);
                    for b in &p[..3] {
                        key.push((b'A' + (b >> 4)) as char)
                    }
                }
            }
            best = Some((padded(r, 3, Rect::of(img)), key));
            weight = count;
        }
    }
    best
}
pub fn from_text(ocr: &OcrResult, img: &RgbaImage) -> Vec<Candidate> {
    let mut out = Vec::new();
    for line in ocr.words.chunk_by(|a, b| a.line == b.line) {
        if out.len() >= LIMIT {
            break;
        }
        detect_line(&mut out, line, Rect::of(img));
        if line.is_empty()
            || !out.iter().rev().take(4).any(|c| {
                c.kind == Kind::Alias && {
                    let y = line[0].rect.1;
                    c.area.y < y + line[0].rect.3 as i32 && c.area.y + c.area.h > y
                }
            })
        {
            continue;
        }
        for word in line.iter().take(2) {
            let (x, y, w, h) = word.rect;
            if let Some((rect, key)) = avatar(img, Rect::new(x, y, w as i32, h as i32)) {
                add(&mut out, Kind::Avatar, rect, key);
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    fn sample(words: &[&str]) -> OcrResult {
        OcrResult {
            text: words.join("\n"),
            words: words
                .iter()
                .enumerate()
                .map(|(i, w)| Word {
                    line: i,
                    text: w.to_string(),
                    rect: (90, 15 + 58 * i as i32, 280, 24),
                })
                .collect(),
        }
    }
    #[test]
    fn aliases_are_distinct_from_mail_and_repetitions_can_be_tied() {
        let words = sample(&[
            "Demo@Example.ORG",
            "demo@example.org",
            "192.168.1.55",
            "999.111.1.45",
            "https://example.org",
            "１３８ １２３４ ５６７８",
            "+86 138-1234-5678",
            "name: neko_7",
            "@neko_7",
            "81234567890123",
            "fe80::100",
        ]);
        let mut img = RgbaImage::from_pixel(500, 720, Rgba([255; 4]));
        for x in 20..66 {
            for y in 420..466 {
                img[(x, y)] = Rgba([5, 140, 70, 255])
            }
        }
        let c = from_text(&words, &img);
        use Kind::*;
        assert_eq!(
            c.iter().map(|v| v.kind).collect::<Vec<_>>(),
            [
                Mail, Mail, Address, Site, Phone, Phone, Alias, Avatar, Alias, Address
            ]
        );
        assert!(c[0].duplicate_of(&c[1]));
        assert!(c[4].duplicate_of(&c[5]));
        assert!(c[6].duplicate_of(&c[8]));
        assert!(c[7].area.contains((20, 420)) && c[7].area.contains((65, 465)));
    }
    #[test]
    fn phone_split_into_three_word_boxes_and_edge_padding() {
        let mut words = sample(&["138", "1234", "5678"]);
        for (i, w) in words.words.iter_mut().enumerate() {
            w.line = 0;
            w.rect = (i as i32 * 63, 0, 55, 18)
        }
        let c = from_text(&words, &RgbaImage::new(181, 60));
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].area, Rect::new(0, 0, 181, 21))
    }
}
