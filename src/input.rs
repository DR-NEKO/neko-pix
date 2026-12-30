//! Text input for settings, labels and multiline annotations. GPUI's native input API uses UTF-16, while the document
//! and shaped glyph indices use UTF-8 bytes. Keep conversions at the API edge.

use gpui::{
    Action, App, Bounds, ContentMask, Context, CursorStyle, ElementInputHandler,
    EntityInputHandler, FocusHandle, Focusable, KeyBinding, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, ShapedLine, TextAlign, TextRun, UTF16Selection, Window, canvas,
    div, fill, point, prelude::*, px, size,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, PartialEq, Debug, Action)]
#[action(namespace = neko_input, no_json)]
enum Edit {
    Left,
    Up,
    Down,
    ExtendUp,
    ExtendDown,
    Undo,
    Redo,
    Right,
    Home,
    End,
    ExtendLeft,
    ExtendRight,
    ExtendHome,
    ExtendEnd,
    SelectAll,
    Copy,
    Cut,
    Paste,
    Backspace,
    Delete,
}

pub fn init(cx: &mut App) {
    let commands = [
        ("left", Edit::Left),
        ("up", Edit::Up),
        ("down", Edit::Down),
        ("shift-up", Edit::ExtendUp),
        ("shift-down", Edit::ExtendDown),
        ("ctrl-z", Edit::Undo),
        ("ctrl-y", Edit::Redo),
        ("ctrl-shift-z", Edit::Redo),
        ("right", Edit::Right),
        ("home", Edit::Home),
        ("end", Edit::End),
        ("shift-left", Edit::ExtendLeft),
        ("shift-right", Edit::ExtendRight),
        ("shift-home", Edit::ExtendHome),
        ("shift-end", Edit::ExtendEnd),
        ("ctrl-a", Edit::SelectAll),
        ("ctrl-c", Edit::Copy),
        ("ctrl-x", Edit::Cut),
        ("ctrl-v", Edit::Paste),
        ("backspace", Edit::Backspace),
        ("delete", Edit::Delete),
    ];
    cx.bind_keys(commands.map(|(key, edit)| KeyBinding::new(key, edit, Some("NekoInput"))));
}

fn one_line(text: &str) -> String {
    text.replace("\r\n", " ")
        .replace(['\r', '\n', '\u{2028}', '\u{2029}'], " ")
}

fn bytes(text: &str, units: Range<usize>) -> Range<usize> {
    // Clamp out-of-range requests and never cut a UTF-16 surrogate pair in half.
    let offset = |mut remaining: usize| {
        for (index, ch) in text.char_indices() {
            if remaining < ch.len_utf16() {
                return index;
            }
            remaining -= ch.len_utf16();
        }
        text.len()
    };
    let start = offset(units.start);
    start..offset(units.end).max(start)
}

#[derive(Clone)]
struct Buffer {
    multiline: bool,
    value: String,
    anchor: usize,
    cursor: usize,
    preedit: Option<Range<usize>>,
}

impl Buffer {
    fn new(text: &str) -> Self {
        let value = one_line(text);
        let end = value.len();
        Self {
            multiline: false,
            value,
            anchor: end,
            cursor: end,
            preedit: None,
        }
    }

    fn row(&self) -> Range<usize> {
        let start = self.value[..self.cursor].rfind('\n').map_or(0, |i| i + 1);
        let end = self.value[self.cursor..]
            .find('\n')
            .map_or(self.value.len(), |n| self.cursor + n);
        start..end
    }
    fn vertical(&self, up: bool) -> usize {
        let row = self.row();
        let col = self.value[row.start..self.cursor].graphemes(true).count();
        let target = if up {
            if row.start == 0 {
                return 0;
            }
            let end = row.start - 1;
            self.value[..end].rfind('\n').map_or(0, |i| i + 1)..end
        } else {
            if row.end == self.value.len() {
                return self.value.len();
            }
            let start = row.end + 1;
            start
                ..self.value[start..]
                    .find('\n')
                    .map_or(self.value.len(), |i| start + i)
        };
        self.value[target.clone()]
            .grapheme_indices(true)
            .nth(col)
            .map_or(target.end, |(i, _)| target.start + i)
    }
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    fn units(&self, range: Range<usize>) -> Range<usize> {
        let start = self.value[..range.start].encode_utf16().count();
        start..start + self.value[range].encode_utf16().count()
    }

    fn previous(&self) -> usize {
        self.value[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        self.cursor
            + self.value[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }

    fn replace(
        &mut self,
        target: Option<Range<usize>>,
        text: &str,
        composing: bool,
        selection: Option<Range<usize>>,
    ) {
        let range = target
            .map(|utf16| bytes(&self.value, utf16))
            .or_else(|| self.preedit.take())
            .unwrap_or_else(|| self.selection());
        let inserted = if self.multiline {
            text.replace("\r\n", "\n")
                .replace(['\r', '\u{2028}', '\u{2029}'], "\n")
        } else {
            one_line(text)
        };
        let start = range.start;
        self.value.replace_range(range, &inserted);
        self.preedit = (composing && !inserted.is_empty()).then_some(start..start + inserted.len());
        // A preedit selection is relative to the new composition, not the document.
        let local = selection
            .map(|r| bytes(&inserted, r))
            .unwrap_or(inserted.len()..inserted.len());
        self.anchor = start + local.start;
        self.cursor = start + local.end;
    }
}

/// XIM can send an empty preedit before *or* after the final commit. A cancelled
/// conversion must restore even a backwards selection and preserve redo history.
#[derive(Default)]
struct History {
    original: Option<Buffer>,
    past: Vec<Buffer>,
    future: Vec<Buffer>,
}

impl History {
    fn cancel(&mut self, b: &mut Buffer) -> bool {
        if let Some(saved) = self.original.take() {
            *b = saved;
            true
        } else {
            false
        }
    }

    fn mark(
        &mut self,
        b: &mut Buffer,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
    ) -> bool {
        if text.is_empty() {
            return self.cancel(b);
        }
        self.original.get_or_insert_with(|| b.clone());
        b.replace(range, text, true, selected);
        true
    }

    fn commit(&mut self, b: &mut Buffer, range: Option<Range<usize>>, text: &str) -> bool {
        // On X11 the focus-out callback deletes the marked range. It is a
        // cancellation, even when the composition had replaced selected text.
        if text.is_empty() && b.preedit.is_some() {
            return self.cancel(b);
        }
        let saved = self.original.take().unwrap_or_else(|| b.clone());
        b.replace(range, text, false, None);
        if saved.value != b.value {
            self.future.clear();
            if self.past.len() >= 64 {
                self.past.remove(0);
            }
            self.past.push(saved);
        }
        true
    }

    fn step(&mut self, b: &mut Buffer, undo: bool) -> bool {
        if self.original.is_some() {
            return false;
        }
        let (from, to) = if undo {
            (&mut self.past, &mut self.future)
        } else {
            (&mut self.future, &mut self.past)
        };
        if let Some(old) = from.pop() {
            to.push(std::mem::replace(b, old));
            true
        } else {
            false
        }
    }
}

pub struct TextInput {
    buffer: Buffer,
    handle: FocusHandle,
    dragging: bool,
    scroll: Pixels,
    layout: Vec<(Bounds<Pixels>, usize, ShapedLine)>,
    // XIM also queries text geometry outside the paint pass, without the
    // field's inherited font. Always measure against the displayed typeface.
    font: Option<gpui::Font>,
    first_row: usize,
    max_rows: usize,
    history: History,
}

impl TextInput {
    pub fn new(text: String, cx: &mut Context<Self>) -> Self {
        Self {
            buffer: Buffer::new(&text),
            handle: cx.focus_handle(),
            dragging: false,
            scroll: px(0.),
            layout: Vec::new(),
            font: None,
            first_row: 0,
            max_rows: 1,
            history: History::default(),
        }
    }

    pub fn multiline(text: String, rows: usize, cx: &mut Context<Self>) -> Self {
        let mut me = Self::new(String::new(), cx);
        me.max_rows = rows.max(1);
        me.buffer.multiline = true;
        me.buffer.replace(None, &text, false, None);
        me
    }
    pub fn newline(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.replace_text_in_range(None, "\n", win, cx)
    }
    pub fn focus_all(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.focus(win, cx);
        self.select(0, self.buffer.value.len(), win, cx)
    }
    pub fn set(&mut self, text: String, cx: &mut Context<Self>) {
        if self.history.cancel(&mut self.buffer) || text != self.buffer.value {
            let end = self.buffer.value.encode_utf16().count();
            self.history.commit(&mut self.buffer, Some(0..end), &text);
            self.scroll = px(0.);
            cx.notify()
        }
    }
    pub fn text(&self) -> String {
        // Callers (settings, OCR, labels, export) only see committed text.
        self.history
            .original
            .as_ref()
            .unwrap_or(&self.buffer)
            .value
            .clone()
    }

    pub fn is_composing(&self) -> bool {
        self.buffer.preedit.is_some()
    }

    pub fn focus(&self, win: &mut Window, cx: &mut App) {
        win.focus(&self.handle, cx);
        win.invalidate_character_coordinates();
    }

    fn changed(&mut self, win: &Window, cx: &mut Context<Self>) {
        win.notify_text_input_changed(&self.handle);
        if !self.is_composing() {
            win.invalidate_character_coordinates();
        }
        cx.notify();
    }

    fn select(&mut self, anchor: usize, cursor: usize, win: &Window, cx: &mut Context<Self>) {
        self.buffer.anchor = anchor;
        self.buffer.cursor = cursor;
        win.notify_text_selection_changed(&self.handle);
        win.invalidate_character_coordinates();
        cx.notify();
    }

    fn edit(&mut self, action: &Edit, win: &mut Window, cx: &mut Context<Self>) {
        use Edit::*;
        if self.is_composing() {
            // Let the native IME handle its own selection, deletion and undo.
            cx.stop_propagation();
            return;
        }
        let b = &mut self.buffer;
        let range = b.selection();
        let extend = matches!(
            action,
            ExtendLeft | ExtendRight | ExtendHome | ExtendEnd | ExtendUp | ExtendDown
        );
        let cursor = match action {
            Copy | Cut => {
                if !range.is_empty()
                    && crate::copy_text(b.value[range].to_owned(), cx).is_ok()
                    && *action == Cut
                {
                    self.replace_text_in_range(None, "", win, cx);
                }
                return;
            }
            Paste => {
                if let Some(item) = cx.read_from_clipboard() {
                    self.paste(item, win, cx);
                }
                return;
            }
            Backspace | Delete => {
                if range.is_empty() {
                    b.anchor = if *action == Backspace {
                        b.previous()
                    } else {
                        b.next()
                    };
                }
                self.replace_text_in_range(None, "", win, cx);
                return;
            }
            Left if !range.is_empty() => range.start,
            Right if !range.is_empty() => range.end,
            Left | ExtendLeft => b.previous(),
            Right | ExtendRight => b.next(),
            Home | ExtendHome => b.row().start,
            End | ExtendEnd => b.row().end,
            SelectAll => b.value.len(),
            Up | ExtendUp => b.vertical(true),
            Down | ExtendDown => b.vertical(false),
            Undo | Redo => {
                if self.history.step(b, *action == Undo) {
                    self.changed(win, cx);
                }
                return;
            }
        };
        let anchor = if *action == SelectAll {
            0
        } else if extend {
            b.anchor
        } else {
            cursor
        };
        self.select(anchor, cursor, win, cx);
    }

    fn hit(&self, position: Point<Pixels>) -> Option<usize> {
        let (bounds, start, line) = self
            .layout
            .iter()
            .find(|(b, _, _)| position.y < b.bottom())
            .or_else(|| self.layout.last())?;
        let text = line.text.as_ref();
        if self.buffer.value.get(*start..*start + text.len()) != Some(text) {
            return None;
        }
        let index = line.closest_index_for_x(position.x - bounds.left() + self.scroll);
        Some(
            start
                + text
                    .grapheme_indices(true)
                    .find(|(i, _)| *i >= index)
                    .map_or(text.len(), |(i, _)| i),
        )
    }

    fn press(&mut self, event: &MouseDownEvent, win: &mut Window, cx: &mut Context<Self>) {
        self.focus(win, cx);
        cx.stop_propagation();
        self.dragging = event.click_count == 1;
        if event.click_count > 1 {
            self.edit(&Edit::SelectAll, win, cx);
        } else if let Some(cursor) = self.hit(event.position) {
            let anchor = if event.modifiers.shift {
                self.buffer.anchor
            } else {
                cursor
            };
            self.select(anchor, cursor, win, cx);
        }
    }

    fn drag(&mut self, event: &MouseMoveEvent, win: &mut Window, cx: &mut Context<Self>) {
        if self.dragging
            && event.dragging()
            && let Some(cursor) = self.hit(event.position)
        {
            self.select(self.buffer.anchor, cursor, win, cx);
            cx.stop_propagation();
        }
    }

    fn shape(&mut self, bounds: Bounds<Pixels>, win: &Window) {
        let text = &self.buffer.value;
        let n = text[..self.buffer.cursor]
            .bytes()
            .filter(|b| *b == b'\n')
            .count();
        self.first_row = self
            .first_row
            .min(n)
            .max((n + 1).saturating_sub(self.max_rows));
        self.layout.clear();
        let mut start = 0;
        for (row, s) in text
            .split('\n')
            .take(self.first_row + self.max_rows)
            .enumerate()
        {
            if row >= self.first_row {
                let run = TextRun {
                    len: s.len(),
                    font: self.font.clone().unwrap_or_else(|| win.text_style().font()),
                    color: crate::ui::tone(0x192d36).into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = win
                    .text_system()
                    .shape_line(s.to_owned().into(), px(15.), &[run], None);
                if row == n {
                    let cursor = line.x_for_index(self.buffer.cursor - start);
                    let visible = (bounds.size.width - px(2.)).max(px(0.));
                    self.scroll = self
                        .scroll
                        .min(line.width() - visible)
                        .min(cursor)
                        .max(cursor - visible)
                        .max(px(0.));
                }
                let box_row = Bounds::new(
                    point(
                        bounds.left(),
                        bounds.top() + px(24. * (row - self.first_row) as f32),
                    ),
                    size(bounds.size.width, px(24.)),
                );
                self.layout.push((box_row, start, line));
            }
            start += s.len() + 1;
        }
    }
    fn paint(&mut self, bounds: Bounds<Pixels>, win: &mut Window, cx: &mut App) {
        self.font = Some(win.text_style().font());
        self.shape(bounds, win);
        let focused = self.handle.is_focused(win);
        let selected = self.buffer.selection();
        win.with_content_mask(Some(ContentMask { bounds }), |win| {
            for (b, start, line) in &self.layout {
                let end = *start + line.text.len();
                let x = |i: usize| {
                    b.left() - self.scroll + line.x_for_index(i.clamp(*start, end) - start)
                };
                if focused && selected.start <= end && selected.end > *start && !selected.is_empty()
                {
                    let p = x(selected.start);
                    let q = x(selected.end) + if selected.end > end { px(4.) } else { px(0.) };
                    win.paint_quad(fill(
                        Bounds::from_corners(point(p, b.top()), point(q, b.bottom())),
                        crate::ui::tone(0xbceddf),
                    ));
                }
                let _ = line.paint(
                    point(x(*start), b.top()),
                    b.size.height,
                    TextAlign::Left,
                    None,
                    win,
                    cx,
                );
                if let Some(span) = &self.buffer.preedit
                    && span.start <= end
                    && span.end > *start
                {
                    win.paint_quad(fill(
                        Bounds::from_corners(
                            point(x(span.start), b.bottom() - px(2.)),
                            point(x(span.end), b.bottom() - px(1.)),
                        ),
                        crate::ui::tone(0x08796e),
                    ));
                }
                if focused && selected.is_empty() && (*start..=end).contains(&selected.start) {
                    win.paint_quad(fill(
                        Bounds::new(
                            point(x(selected.start), b.top() + px(2.)),
                            size(px(1.5), b.size.height - px(4.)),
                        ),
                        crate::ui::tone(0x08796e),
                    ));
                }
            }
        });
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let span = bytes(&self.buffer.value, range);
        *actual = Some(self.buffer.units(span.clone()));
        Some(self.buffer.value[span].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.buffer.units(self.buffer.selection()),
            reversed: self.buffer.cursor < self.buffer.anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let span = bytes(&self.buffer.value, range);
        self.select(span.start, span.end, win, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.buffer.value.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.buffer
            .preedit
            .clone()
            .map(|span| self.buffer.units(span))
    }

    fn unmark_text(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        // GPUI's X11 backend resets XIM on mouse-down, before on_click.
        // Treat this as dismissal; only replace_text_in_range accepts a word.
        if self.history.cancel(&mut self.buffer) {
            self.changed(win, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        content: &str,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.history.commit(&mut self.buffer, range, content) {
            self.changed(win, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        content: &str,
        selected: Option<Range<usize>>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .history
            .mark(&mut self.buffer, range, content, selected)
        {
            self.changed(win, cx);
        }
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        win: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // XIM can ask for the new candidate position before the next paint.
        self.shape(bounds, win);
        let span = bytes(&self.buffer.value, range);
        let (b, start, line) = self
            .layout
            .iter()
            .find(|(_, i, line)| (*i..=*i + line.text.len()).contains(&span.start))
            .or_else(|| self.layout.last())?;
        let x = |i: usize| {
            (b.left() - self.scroll
                + line.x_for_index((i.saturating_sub(*start)).min(line.text.len())))
            .clamp(b.left(), b.right())
        };
        Some(Bounds::from_corners(
            point(x(span.start), b.top()),
            point(x(span.end), b.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.layout
            .iter()
            .find(|(b, _, _)| b.localize(&position).is_some())?;
        let index = self.hit(position)?;
        Some(self.buffer.value[..index].encode_utf16().count())
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.handle.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let target = cx.entity();
        let handle = self.handle.clone();
        let active = handle.is_focused(win);
        let rows = self.buffer.value.split('\n').take(self.max_rows).count();
        div()
            .key_context("NekoInput")
            .track_focus(&handle)
            .cursor(CursorStyle::IBeam)
            .w_full()
            .min_w_0()
            .px(px(9.))
            .py(px(5.))
            .bg(crate::ui::tone(0xffffff))
            .rounded(px(7.))
            .border_1()
            .border_color(crate::ui::tone(if active { 0x08796e } else { 0xc9d9df }))
            .on_action(cx.listener(Self::edit))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if this.is_composing()
                    && (key.key_char.is_none()
                        || key.modifiers.control
                        || key.modifiers.alt
                        || key.modifiers.platform)
                {
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.dragging = false;
                    cx.stop_propagation();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), win, cx| {
                        win.handle_input(
                            &handle,
                            ElementInputHandler::new(bounds, target.clone()),
                            cx,
                        );
                        target.update(cx, |this, cx| this.paint(bounds, win, cx));
                    },
                )
                .w_full()
                .h(px(24. * rows as f32)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Buffer, History, bytes};

    #[test]
    fn xim_empty_draw_on_either_side_of_commit_is_one_edit() {
        for clear_first in [false, true] {
            let mut b = Buffer::new("旧标题");
            b.cursor = 0;
            let mut history = History::default();
            for value in ["n", "ni", "ni hao", "你好"] {
                history.mark(&mut b, None, value, None);
            }
            if clear_first {
                history.mark(&mut b, None, "", None);
            }
            history.commit(&mut b, None, "你好");
            history.mark(&mut b, None, "", None);
            assert_eq!(b.value, "你好");
            assert_eq!(b.cursor, b.value.len());
            assert!(history.step(&mut b, true));
            assert_eq!(b.value, "旧标题");
            assert_eq!((b.anchor, b.cursor), (b.value.len(), 0));
            assert!(!history.step(&mut b, true));
            assert!(history.step(&mut b, false));
            assert_eq!(b.value, "你好");
        }
    }

    #[test]
    fn xim_cancellation_restores_selection_without_truncating_redo() {
        for reset in 0..3 {
            let mut b = Buffer::new("前🙂后");
            b.anchor = "前🙂".len();
            b.cursor = "前".len();
            let mut history = History::default();
            history.commit(&mut b, None, "猫");
            assert!(history.step(&mut b, true));
            history.mark(&mut b, None, "pinyin", Some(2..2));
            assert_eq!(history.original.as_ref().unwrap().value, "前🙂后");
            assert_eq!(b.value, "前pinyin后");
            assert!(!history.step(&mut b, false));
            match reset {
                0 => history.cancel(&mut b),
                1 => history.mark(&mut b, None, "", None),
                _ => history.commit(&mut b, Some(1..7), ""),
            };
            assert_eq!(b.value, "前🙂后");
            assert_eq!((b.anchor, b.cursor), ("前🙂".len(), "前".len()));
            assert!(b.preedit.is_none());
            assert!(history.step(&mut b, false));
            assert_eq!(b.value, "前猫后");
        }
    }

    #[test]
    fn composition_replaces_marked_text_and_uses_local_utf16_offsets() {
        let mut b = Buffer::new("前🙂后");
        b.replace(Some(1..3), "ni", true, None);
        b.replace(None, "你🙂", true, Some(1..3));
        assert_eq!(&b.value[b.selection()], "🙂");
        assert_eq!(b.units(b.selection()), 2..4);
        b.replace(None, "你好", false, None);
        assert_eq!(b.value, "前你好后");
        assert!(b.preedit.is_none());
        assert_eq!(b.cursor, "前你好".len());
    }

    #[test]
    fn multiline_navigation_preserves_graphemes() {
        let mut b = Buffer::new("");
        b.multiline = true;
        b.replace(None, "猫🌳后\r\n猫\n末尾", false, None);
        assert_eq!(&b.value, "猫🌳后\n猫\n末尾");
        b.cursor = b.vertical(true);
        assert_eq!(&b.value[..b.cursor], "猫🌳后\n猫");
        b.cursor = b.vertical(true);
        assert_eq!(b.cursor, "猫".len());
        assert_eq!(b.vertical(false), "猫🌳后\n猫".len());
    }
    #[test]
    fn graphemes_and_single_line_paste() {
        let mut b = Buffer::new("甲\r\n乙\ne\u{301}👩‍💻");
        assert_eq!(b.value, "甲 乙 e\u{301}👩‍💻");
        b.cursor = b.previous();
        assert_eq!(&b.value[b.selection()], "👩‍💻");
        assert_eq!(b.next(), b.value.len());
        assert_eq!(b.previous(), "甲 乙 ".len());
        assert_eq!(bytes("🙂中", 1..usize::MAX), 0..7);
    }
}
