//! Track selections in source pixels and UTF-8 ranges. Word boxes are
//! supplied by Tesseract. Within a word, grapheme positions are estimates.
use super::{OcrResult, Word};
use crate::document::{Pos, Rect};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug)]
struct Glyph {
    rect: Rect,
    bytes: Range<usize>,
    word: usize,
    line: usize,
}
#[derive(Default)]
pub struct TextMap {
    text: String,
    glyphs: Vec<Glyph>,
    selection: Option<(usize, usize)>,
    // Clicking selects a word. Once the pointer crosses a glyph boundary,
    // dragging back to the anchor must shrink the selection to one glyph.
    anchor: Option<(usize, bool)>,
    pin_origin: Option<Pos>,
}
fn word_rect(w: &Word) -> Rect {
    let (x, y, width, height) = w.rect;
    Rect::new(x, y, width as i32, height as i32)
}
fn weight(g: &str) -> i32 {
    unicode_width::UnicodeWidthStr::width(g).clamp(1, 2) as i32
}
// In some Tesseract versions the first CJK word gets the entire line's
// width and its neighbors have oversized vertical extents. For contiguous,
// fixed-width CJK glyphs, redistribute that run *only* for hit testing.
// Retain the engine's original, conservative boxes for masking and export.
fn correct_overlap(glyphs: &mut [Glyph], text: &str) {
    let ideographic = |g: &Glyph| {
        text[g.bytes.clone()].chars().next().is_some_and(
            |c| matches!(c,'\u{3040}'..='\u{30ff}'|'\u{3400}'..='\u{9fff}'|'\u{ac00}'..='\u{d7af}'),
        )
    };
    for run in glyphs.chunk_by_mut(|a, b| {
        a.line == b.line
            && a.bytes.end == b.bytes.start
            && ideographic(a)
            && ideographic(b)
            && b.rect.x - (a.rect.x + a.rect.w) < a.rect.h.min(b.rect.h).max(4)
    }) {
        if run.len() < 2 {
            continue;
        }
        let left = run.iter().map(|g| g.rect.x).min().unwrap();
        let right = run.iter().map(|g| g.rect.x + g.rect.w).max().unwrap();
        let n = run.len() as i64;
        let width = i64::from(right - left);
        let pitch = (width / n) as i32;
        if pitch < 3
            || !run
                .iter()
                .any(|g| g.rect.w.abs_diff(pitch) > (pitch / 3) as u32 || g.rect.h > pitch * 2)
        {
            continue;
        }
        let nominal = run
            .iter()
            .min_by_key(|g| g.rect.h.abs_diff(pitch))
            .unwrap()
            .rect;
        if nominal.h > pitch * 2 || nominal.h < pitch / 2 {
            continue;
        }
        let edge = |i: i64| left + ((i * width + n / 2) / n) as i32;
        for (i, g) in run.iter_mut().enumerate() {
            g.rect.x = edge(i as i64);
            g.rect.w = edge(i as i64 + 1) - g.rect.x;
            if g.rect.h > pitch * 2 {
                g.rect.y = nominal.y;
                g.rect.h = nominal.h;
            }
        }
    }
}
impl TextMap {
    pub fn new(source: &OcrResult) -> Self {
        let mut glyphs = Vec::new();
        let mut cursor = 0;
        for (word, w) in source.words.iter().enumerate() {
            let Some(skip) = source.text[cursor..].find(&w.text) else {
                continue;
            };
            let start = cursor + skip;
            cursor = start + w.text.len();
            let rect = word_rect(w);
            let weight_sum = w.text.graphemes(true).map(weight).sum::<i32>().max(1);
            let mut units = 0;
            for (index, g) in w.text.grapheme_indices(true) {
                let x = rect.x + (i64::from(rect.w) * units as i64 / weight_sum as i64) as i32;
                units += weight(g);
                let end = rect.x + (i64::from(rect.w) * units as i64 / weight_sum as i64) as i32;
                glyphs.push(Glyph {
                    rect: Rect::new(x, rect.y, (end - x).max(1), rect.h),
                    bytes: start + index..start + index + g.len(),
                    word,
                    line: w.line,
                });
            }
        }
        correct_overlap(&mut glyphs, &source.text);
        Self {
            text: source.text.clone(),
            glyphs,
            ..Default::default()
        }
    }
    pub fn correct(&mut self, index: usize, value: &str) {
        self.clear();
        let mut rows: Vec<_> = self.text.split('\n').collect();
        if index >= rows.len() {
            return;
        }
        rows[index] = value;
        let text = rows.join("\n");
        let mut words = Vec::new();
        let mut i = 0;
        while i < self.glyphs.len() {
            let cur = &self.glyphs[i];
            let mut rect = cur.rect;
            let start = cur.bytes.start;
            i += 1;
            while let Some(next) = self.glyphs.get(i)
                && (next.word == cur.word || (cur.line == index && next.line == index))
            {
                let right = (next.rect.x + next.rect.w).max(rect.x + rect.w);
                let bottom = (next.rect.y + next.rect.h).max(rect.y + rect.h);
                rect.x = rect.x.min(next.rect.x);
                rect.y = rect.y.min(next.rect.y);
                rect.w = right - rect.x;
                rect.h = bottom - rect.y;
                i += 1
            }
            let part = if cur.line == index {
                value
            } else {
                &self.text[start..self.glyphs[i - 1].bytes.end]
            };
            if !part.is_empty() {
                words.push(Word {
                    line: cur.line,
                    text: part.to_string(),
                    rect: (rect.x, rect.y, rect.w as u32, rect.h as u32),
                })
            }
        }
        *self = Self::new(&OcrResult { text, words })
    }
    pub fn hit(&self, p: Pos) -> Option<usize> {
        self.glyphs.iter().position(|g| g.rect.contains(p))
    }
    pub fn start(&mut self, p: Pos, double: bool) -> bool {
        self.clear();
        let Some(index) = self.hit(p) else {
            return false;
        };
        let g = &self.glyphs[index];
        let same = |other: &Glyph| {
            if double {
                g.line == other.line
            } else {
                g.word == other.word
            }
        };
        let first = self.glyphs[..index]
            .iter()
            .rposition(|other| !same(other))
            .map_or(0, |i| i + 1);
        let end = self.glyphs[index..]
            .iter()
            .take_while(|other| same(other))
            .count()
            + index
            - 1;
        self.selection = Some((first, end));
        if !double {
            self.anchor = Some((index, false))
        }
        true
    }
    /// Single clicks on a pin target the image. Only a drag or a
    /// deliberate double click selects text. The OCR editor keeps its
    /// separate click-to-select-a-word behavior.
    pub fn start_pin(&mut self, p: Pos, double: bool) -> bool {
        if double {
            return self.start(p, true);
        }
        self.clear();
        let Some(index) = self.hit(p) else {
            return false;
        };
        self.pin_origin = Some(p);
        self.anchor = Some((index, true));
        true
    }
    pub fn dragging(&self) -> bool {
        self.anchor.is_some()
    }
    pub fn drag(&mut self, (x, y): Pos) {
        let Some((from, moved)) = self.anchor else {
            return;
        };
        if self.pin_origin == Some((x, y)) {
            return;
        }
        self.pin_origin = None;
        let to = self
            .hit((x, y))
            .or_else(|| {
                self.glyphs
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, g)| {
                        let (nx, ny) = g.rect.restrict((x, y));
                        let dx = i64::from(nx) - i64::from(x);
                        let dy = i64::from(ny) - i64::from(y);
                        dx * dx + dy * dy * 5
                    })
                    .map(|v| v.0)
            })
            .unwrap_or(from);
        if moved || from != to {
            self.anchor = Some((from, true));
            self.selection = Some((from.min(to), from.max(to)))
        }
    }
    pub fn end(&mut self) {
        self.pin_origin = None;
        self.anchor = None
    }
    pub fn clear(&mut self) {
        self.end();
        self.selection = None;
    }
    pub fn all(&mut self) {
        self.anchor = None;
        self.selection = self.glyphs.len().checked_sub(1).map(|i| (0, i))
    }
    pub fn selected(&self) -> Option<&str> {
        let (a, b) = self.selection?;
        self.text
            .get(self.glyphs[a].bytes.start..self.glyphs[b].bytes.end)
    }
    pub fn lines(&self) -> Option<std::ops::RangeInclusive<usize>> {
        let (a, b) = self.selection?;
        Some(self.glyphs[a].line..=self.glyphs[b].line)
    }
    pub fn boxes(&self) -> Vec<Rect> {
        let Some((a, b)) = self.selection else {
            return vec![];
        };
        let mut boxes = Vec::new();
        let mut line = None;
        for glyph in &self.glyphs[a..=b] {
            let r = glyph.rect;
            if line == Some(glyph.line)
                && let Some(last) = boxes.last_mut()
            {
                let last: &mut Rect = last;
                let x = last.x.min(r.x);
                let y = last.y.min(r.y);
                last.w = (last.x + last.w).max(r.x + r.w) - x;
                last.h = (last.y + last.h).max(r.y + r.h) - y;
                last.x = x;
                last.y = y;
            } else {
                line = Some(glyph.line);
                boxes.push(r)
            }
        }
        boxes
    }
}
/// Monospace layout estimated from the median advance, including indentation.
/// Pixel coordinates cannot distinguish actual tabs from repeated spaces.
pub fn code_lines(ocr: &OcrResult) -> Vec<String> {
    let mut samples = ocr
        .words
        .iter()
        .filter_map(|w| {
            let n = w.text.graphemes(true).map(weight).sum::<i32>();
            (n >= 2 && w.rect.2 > 0).then_some(w.rect.2 as f32 / n as f32)
        })
        .collect::<Vec<_>>();
    samples.sort_by(f32::total_cmp);
    let pitch = samples
        .get(samples.len() / 2)
        .copied()
        .unwrap_or(9.)
        .max(1.);
    let origin = ocr.words.iter().map(|w| w.rect.0).min().unwrap_or(0);
    let mut rows = Vec::new();
    let mut right = origin;
    for w in &ocr.words {
        if rows.len() <= w.line {
            rows.resize(w.line + 1, String::new());
            right = origin
        }
        let line = &mut rows[w.line];
        let gap = (w.rect.0 - right) as f32 / pitch;
        if gap > 0.55 {
            line.extend(std::iter::repeat_n(' ', (gap.round() as usize).min(160)));
        }
        line.push_str(&w.text);
        right = w.rect.0 + w.rect.2 as i32;
    }
    rows
}
#[cfg(test)]
mod tests {
    use super::*;
    fn word(text: &str, x: i32, y: i32, width: u32, line: usize) -> Word {
        Word {
            text: text.into(),
            rect: (x, y, width, 20),
            line,
        }
    }
    #[test]
    fn returning_to_the_anchor_shrinks_a_drag_but_jitter_keeps_the_word() {
        let ocr = OcrResult {
            text: "output".into(),
            words: vec![word("output", 10, 10, 60, 0)],
        };
        let mut map = TextMap::new(&ocr);
        assert!(map.start((25, 18), false));
        map.drag((26, 18));
        assert_eq!(map.selected(), Some("output"));
        map.drag((55, 18));
        assert_eq!(map.selected(), Some("utpu"));
        map.drag((23, 18));
        assert_eq!(map.selected(), Some("u"));
        map.drag((15, 18));
        assert_eq!(map.selected(), Some("ou"));
    }
    #[test]
    fn reverse_selection_and_multibyte_graphemes() {
        let ocr = OcrResult {
            text: "中日 ABC\ne\u{301}d".into(),
            words: vec![
                word("中日", 10, 0, 40, 0),
                word("ABC", 60, 0, 30, 0),
                word("e\u{301}d", 10, 25, 20, 1),
            ],
        };
        let mut map = TextMap::new(&ocr);
        assert!(!map.start((55, 21), false));
        assert!(map.start((12, 30), false));
        assert_eq!(map.selected(), Some("e\u{301}d"));
        map.drag((36, 8));
        assert_eq!(map.selected(), Some("日 ABC\ne\u{301}"));
        assert_eq!(
            map.boxes(),
            vec![Rect::new(30, 0, 60, 20), Rect::new(10, 25, 10, 20)]
        );
        assert_eq!(map.lines(), Some(0..=1));
        map.end();
        assert!(map.start((75, 13), true));
        assert_eq!(map.selected(), Some("中日 ABC"));
        map.all();
        assert_eq!(map.selected(), Some(ocr.text.as_str()))
    }
    #[test]
    fn first_cjk_box_cannot_steal_selection_from_the_rest_of_the_line() {
        let input = OcrResult {
            text: "设备性能概览".into(),
            words: vec![
                word("设备", 6, 55, 112, 0),
                Word {
                    line: 0,
                    text: "性".into(),
                    rect: (50, 42, 19, 41),
                },
                Word {
                    line: 0,
                    text: "能".into(),
                    rect: (68, 42, 22, 41),
                },
                word("概览", 89, 55, 29, 0),
            ],
        };
        let mut map = TextMap::new(&input);
        assert!(map.start((51, 63), false));
        assert_eq!(map.selected(), Some("性"));
        map.drag((71, 63));
        assert_eq!(map.selected(), Some("性能"));
        assert_eq!(map.boxes(), vec![Rect::new(43, 55, 38, 20)]);
        assert_eq!(input.words[0].rect.2, 112);
    }
    #[test]
    fn monospace_text_reconstitutes_indent_and_punctuation() {
        let o = OcrResult {
            text: String::new(),
            words: vec![
                word("fn", 5, 0, 20, 0),
                word("go()", 35, 0, 40, 0),
                word("return", 45, 24, 60, 1),
                word(";", 105, 24, 9, 1),
            ],
        };
        assert_eq!(code_lines(&o), ["fn go()", "    return;"]);
    }
}
