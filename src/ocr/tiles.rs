//! Overlap neighboring tiles for context but own every center pixel once.
//! The extra context avoids splitting a text baseline at a tile boundary.
use super::{OcrResult, Word, needs_space};
use crate::document::Rect;

pub struct Tile {
    pub area: Rect,
    pub core: Rect,
}
pub fn tiles(w: i32, h: i32) -> Vec<Tile> {
    const PAD: i32 = 112;
    if w.max(h) <= 4096 && i64::from(w) * i64::from(h) <= 8_000_000 {
        let all = Rect::new(0, 0, w, h);
        return vec![Tile {
            area: all,
            core: all,
        }];
    }
    let side = if w.min(h) <= 1400 { 3200 } else { 2250 };
    let mut result = vec![];
    for y in (0..h).step_by(side as usize) {
        for x in (0..w).step_by(side as usize) {
            let core = Rect::new(x, y, side.min(w - x), side.min(h - y));
            let area = Rect::new(x - PAD, y - PAD, core.w + 2 * PAD, core.h + 2 * PAD)
                .intersect(Rect::new(0, 0, w, h))
                .unwrap();
            result.push(Tile { area, core })
        }
    }
    result
}
impl Tile {
    pub fn own(&self, mut word: Word) -> Option<Word> {
        let (x, y, w, h) = word.rect;
        let (x, y) = (x + self.area.x, y + self.area.y);
        word.rect = (x, y, w, h);
        self.core
            .contains((x + w as i32 / 2, y + h as i32 / 2))
            .then_some(word)
    }
}
fn middle(w: &Word) -> i32 {
    w.rect.1 + w.rect.3 as i32 / 2
}
/// Reconstitute reading order across tile columns without a quadratic search.
pub fn join(mut words: Vec<Word>) -> OcrResult {
    words.sort_by_key(middle);
    let mut start = 0;
    let mut text = String::new();
    let mut line = 0;
    while start < words.len() {
        let mut end = start + 1;
        let y = middle(&words[start]);
        let height = words[start].rect.3 as i32;
        while end < words.len()
            && middle(&words[end]) - y <= ((height.max(words[end].rect.3 as i32) * 3) / 5).max(3)
        {
            end += 1;
        }
        let row = &mut words[start..end];
        row.sort_by_key(|word| word.rect.0);
        if line > 0 {
            text.push('\n')
        }
        let mut first = true;
        for word in row {
            word.line = line;
            if !first
                && let Some((left, right)) = text.chars().next_back().zip(word.text.chars().next())
                && needs_space(left, right)
            {
                text.push(' ')
            }
            first = false;
            text.push_str(&word.text)
        }
        start = end;
        line += 1;
    }
    OcrResult { text, words }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn word(text: &str, x: i32, y: i32) -> Word {
        Word {
            rect: (x, y, 44, 18),
            text: text.into(),
            line: 0,
        }
    }
    #[test]
    fn centers_in_overlap_are_emitted_once_in_reading_order() {
        for (w, h, x, y) in [
            (920, 48000, 65, 3191),
            (45000, 700, 3178, 78),
            (5824, 7100, 2230, 2241),
        ] {
            let pieces = tiles(w, h);
            let mut found = vec![];
            for tile in pieces {
                let local = word("设备", x - tile.area.x, y - tile.area.y);
                if let Some(w) = tile.own(local) {
                    found.push(w)
                }
            }
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].rect, (x, y, 44, 18));
        }
        let data = join(vec![
            word("Vision", 150, 9),
            word("新行", 2, 45),
            word("Edge", 0, 10),
        ]);
        assert_eq!(data.text, "Edge Vision\n新行");
        assert_eq!(data.words[2].line, 1);
    }
}
