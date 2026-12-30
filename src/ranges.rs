//! Non-destructive, ordered excerpts of a strip or timeline. Input locations are
//! always in the visible result. Stored intervals refer to the immutable source.
use anyhow::{Result, ensure};
use std::{collections::VecDeque, ops::Range};
type Spans = Vec<Range<u32>>;
const MAX_EDITS: usize = 96;
const MAX_PARTS: usize = 512;

pub struct Excerpts {
    source: u32,
    spans: Spans,
    back: VecDeque<Spans>,
    forward: Vec<Spans>,
}

fn push(spans: &mut Spans, next: Range<u32>) {
    if next.is_empty() {
        return;
    }
    if let Some(last) = spans.last_mut()
        && last.end == next.start
    {
        last.end = next.end;
    } else {
        spans.push(next)
    }
}
fn slice(spans: &[Range<u32>], selection: Range<u32>, result: &mut Spans) {
    let mut offset = 0;
    for r in spans {
        let len = r.end - r.start;
        let low = selection.start.saturating_sub(offset).min(len);
        let high = selection.end.saturating_sub(offset).min(len);
        if low < high {
            push(result, r.start + low..r.start + high);
        }
        offset += len;
        if offset >= selection.end {
            break;
        }
    }
}

impl Excerpts {
    pub fn new(source: u32) -> Self {
        let mut spans = Vec::new();
        push(&mut spans, 0..source);
        Self {
            source,
            spans,
            back: Default::default(),
            forward: Vec::new(),
        }
    }
    pub fn restore(source: u32, spans: Spans) -> Result<Self> {
        ensure!(
            !spans.is_empty() && spans.len() <= MAX_PARTS,
            "选段数量无效"
        );
        let mut end = 0;
        for r in &spans {
            ensure!(
                !r.is_empty() && r.start >= end && r.end <= source,
                "选段边界无效"
            );
            end = r.end;
        }
        let mut cuts = Self::new(source);
        if cuts.spans != spans {
            cuts.back
                .push_back(std::mem::replace(&mut cuts.spans, spans))
        }
        Ok(cuts)
    }
    pub fn len(&self) -> u32 {
        self.spans.iter().map(|r| r.end - r.start).sum()
    }
    pub fn identity(&self) -> bool {
        self.len() == self.source
    }
    pub fn subslice(&self, selection: Range<u32>) -> Spans {
        let mut next = Vec::new();
        slice(&self.spans, selection, &mut next);
        next
    }
    pub fn edit(&mut self, range: Range<u32>, keep: bool) -> Result<()> {
        ensure!(
            !range.is_empty() && range.end <= self.len(),
            "请先拖选要处理的区间"
        );
        let mut next = Vec::new();
        if keep {
            slice(&self.spans, range, &mut next)
        } else {
            slice(&self.spans, 0..range.start, &mut next);
            slice(&self.spans, range.end..self.len(), &mut next)
        }
        ensure!(!next.is_empty(), "需保留一部分内容");
        ensure!(next.len() <= MAX_PARTS, "已到分段上限");
        if next != self.spans {
            if self.back.len() >= MAX_EDITS {
                self.back.pop_front();
            }
            self.back
                .push_back(std::mem::replace(&mut self.spans, next));
            self.forward.clear();
        }
        Ok(())
    }
    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.back.pop_back() {
            self.forward.push(std::mem::replace(&mut self.spans, prev));
            true
        } else {
            false
        }
    }
    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.forward.pop() {
            self.back
                .push_back(std::mem::replace(&mut self.spans, next));
            true
        } else {
            false
        }
    }
    pub fn can_undo(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.forward.is_empty()
    }
    // New content is included after all edits. When a capture step is undone,
    // no cut can continue to reference pixels that no longer exist.
    pub fn resize(&mut self, source: u32) {
        if source == self.source {
            return;
        }
        for spans in std::iter::once(&mut self.spans)
            .chain(self.back.iter_mut())
            .chain(self.forward.iter_mut())
        {
            if source > self.source {
                push(spans, self.source..source)
            } else {
                spans.retain(|r| r.start < source);
                if let Some(last) = spans.last_mut() {
                    last.end = last.end.min(source)
                } else {
                    push(spans, 0..source);
                }
            }
        }
        self.source = source;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pixels(e: &Excerpts) -> Vec<u32> {
        e.subslice(0..e.len()).into_iter().flatten().collect()
    }
    #[test]
    fn edit_coordinates_are_always_relative_to_the_last_result() {
        let mut e = Excerpts::new(100);
        e.edit(5..80, true).unwrap();
        e.edit(30..40, false).unwrap();
        assert_eq!(e.len(), 65);
        assert_eq!(e.subslice(27..33), vec![32..35, 45..48]);
        e.edit(29..33, false).unwrap();
        assert_eq!(pixels(&e), (5..34).chain(48..80).collect::<Vec<_>>());
        e.resize(127);
        assert!(e.undo());
        assert_eq!(e.len(), 92);
        assert!(e.undo());
        assert_eq!(e.len(), 102);
        assert!(e.redo());
        assert!(e.redo());
        assert_eq!(e.len(), 88);
        e.resize(48);
        assert_eq!(pixels(&e), (5..34).collect::<Vec<_>>());
        assert!(e.undo());
        e.edit(0..6, false).unwrap();
        assert!(!e.redo());
    }
    #[test]
    fn deleting_everything_does_not_lose_pixels_or_undo() {
        let mut e = Excerpts::new(32);
        assert!(e.edit(0..32, false).is_err());
        assert!(e.edit(9..35, true).is_err());
        assert!(e.edit(0..0, false).is_err());
        assert!(e.identity());
        assert!(!e.can_undo());
        e.edit(30..32, true).unwrap();
        e.resize(16);
        assert!(e.identity());
        assert_eq!(e.len(), 16);
    }
}
