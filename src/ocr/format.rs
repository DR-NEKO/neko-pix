//! Post-processing never changes OCR coordinates or the user's editable text.
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Space {
    #[default]
    Original,
    Clean,
    None,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Punctuation {
    #[default]
    Original,
    Chinese,
    Ascii,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Format {
    pub space: Space,
    pub punctuation: Punctuation,
    pub merge: bool,
}
impl Format {
    pub fn cycle_space(&mut self) {
        self.space = match self.space {
            Space::Original => Space::Clean,
            Space::Clean => Space::None,
            Space::None => Space::Original,
        };
    }
    pub fn cycle_punctuation(&mut self) {
        self.punctuation = match self.punctuation {
            Punctuation::Original => Punctuation::Chinese,
            Punctuation::Chinese => Punctuation::Ascii,
            Punctuation::Ascii => Punctuation::Original,
        };
    }
    pub fn space_title(self) -> &'static str {
        match self.space {
            Space::Original => "原空格",
            Space::Clean => "智能空格",
            Space::None => "去空格",
        }
    }
    pub fn punctuation_title(self) -> &'static str {
        match self.punctuation {
            Punctuation::Original => "原标点",
            Punctuation::Chinese => "中文标点",
            Punctuation::Ascii => "英文标点",
        }
    }
    pub fn apply(self, input: &str) -> String {
        if self == Self::default() {
            return input.to_owned();
        }
        let mut out = String::with_capacity(input.len());
        for (index, line) in input.split('\n').enumerate() {
            if index > 0 && !self.merge {
                out.push('\n')
            }
            let line = if self.merge { line.trim() } else { line };
            if self.merge
                && let (Some(a), Some(b)) = (out.chars().next_back(), line.chars().next())
                && self.space != Space::None
                && super::needs_space(a, b)
            {
                out.push(' ');
            }
            let mut chars = line.chars().peekable();
            let mut gap = false;
            let mut previous = None;
            while let Some(mut ch) = chars.next() {
                if ch.is_whitespace() && self.space != Space::Original {
                    gap = self.space == Space::Clean;
                    continue;
                }
                let next = chars.peek().copied();
                const LATIN: &str = ",.!?;:()";
                const HAN: &str = "，。！？；：（）";
                if self.punctuation == Punctuation::Ascii {
                    if let Some(i) = HAN.chars().position(|p| p == ch) {
                        ch = LATIN.as_bytes()[i] as char;
                    }
                } else if self.punctuation == Punctuation::Chinese {
                    let is_ascii = |p: char| p.is_ascii_alphanumeric() || "_/-".contains(p);
                    // Keep numeric separators and common URL/email punctuation.
                    let inside_token =
                        !gap && previous.is_some_and(is_ascii) && next.is_some_and(is_ascii);
                    if !inside_token && let Some(i) = LATIN.chars().position(|p| p == ch) {
                        ch = HAN.chars().nth(i).unwrap();
                    }
                }
                if gap && previous.is_some_and(|p| super::needs_space(p, ch)) {
                    out.push(' ')
                }
                out.push(ch);
                previous = Some(ch);
                gap = false;
            }
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_ocr_styles_preserve_numbers_and_line_breaks() {
        let mut f = Format::default();
        let text = "  例 子 :  3.14,  你好!\nhttp://example.org/  email@example.org";
        assert_eq!(f.apply(text), text);
        f.cycle_space();
        f.cycle_punctuation();
        assert_eq!(
            f.apply(text),
            "例子： 3.14，你好！\nhttp://example.org/ email@example.org"
        );
        f.cycle_punctuation();
        f.cycle_space();
        assert_eq!(f.apply("代 码： A （B）\nC"), "代码:A(B)\nC");
        f.merge = true;
        assert_eq!(f.apply("中文\n别名\nA B"), "中文别名AB");
    }
    #[test]
    fn merging_uses_word_boundaries_in_additional_languages() {
        let f = Format {
            merge: true,
            ..Default::default()
        };
        assert_eq!(f.apply("café\nété\n世界\n你好"), "café été 世界你好");
    }
}
