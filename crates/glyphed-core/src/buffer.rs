use std::ops::Range;

use ropey::{Rope, RopeSlice};
use unicode_segmentation::UnicodeSegmentation;

/// How far to look for the edge of a character made of several code points.
const GRAPHEME_WINDOW: usize = 64;

/// A cursor and the text it selects, as character positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn at(pos: usize) -> Self {
        Self {
            anchor: pos,
            head: pos,
        }
    }

    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

/// A line number and a byte offset within that line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub row: usize,
    pub column: usize,
}

/// One change, in the byte terms an incremental parser needs.
#[derive(Clone, Copy, Debug)]
pub struct ByteEdit {
    pub start: usize,
    pub old_end: usize,
    pub new_end: usize,
    pub start_point: Point,
    pub old_end_point: Point,
    pub new_end_point: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up(usize),
    Down(usize),
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    FileStart,
    FileEnd,
}

/// A replacement of `start..end` (character positions) by `text`.
#[derive(Clone, Debug)]
struct Change {
    start: usize,
    end: usize,
    text: String,
}

#[derive(Clone, Debug)]
struct Transaction {
    /// Changes that undo (or redo) this step. In order, and not overlapping.
    changes: Vec<Change>,
    before: Vec<Selection>,
    after: Vec<Selection>,
    /// Typed text: the next typed character may join this step.
    typing: bool,
}

/// Text, its cursors and its history. Every change raises `version`.
pub struct Buffer {
    rope: Rope,
    version: u64,
    selections: Vec<Selection>,
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    pending: Vec<ByteEdit>,
}

impl Buffer {
    pub fn new(rope: Rope) -> Self {
        Self {
            rope,
            version: 0,
            selections: vec![Selection::at(0)],
            undo: Vec::new(),
            redo: Vec::new(),
            pending: Vec::new(),
        }
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// Always at least one; sorted, and never overlapping.
    pub fn selections(&self) -> &[Selection] {
        &self.selections
    }

    /// The cursor added last by position, which the view follows.
    pub fn primary(&self) -> Selection {
        *self
            .selections
            .last()
            .expect("a buffer always has a cursor")
    }

    /// Changes since the last call, in the order they were applied.
    pub fn take_edits(&mut self) -> Vec<ByteEdit> {
        std::mem::take(&mut self.pending)
    }

    pub fn set_selections(&mut self, selections: Vec<Selection>) {
        let len = self.rope.len_chars();
        let clamp = |s: Selection| Selection {
            anchor: s.anchor.min(len),
            head: s.head.min(len),
        };
        self.selections = merge(selections.into_iter().map(clamp).collect());
        self.end_typing();
    }

    pub fn select_all(&mut self) {
        self.set_selections(vec![Selection {
            anchor: 0,
            head: self.rope.len_chars(),
        }]);
    }

    pub fn single_cursor(&mut self) {
        let primary = self.primary();
        self.set_selections(vec![primary]);
    }

    fn end_typing(&mut self) {
        if let Some(last) = self.undo.last_mut() {
            last.typing = false;
        }
    }

    // ---- editing ----

    /// Replaces every selection with `text`.
    pub fn insert(&mut self, text: &str) {
        let typing = text.chars().count() == 1 && !text.contains('\n');
        let edits = self.selections.iter().map(|s| (s.range(), text.to_owned()));
        let edits = edits.collect();
        self.edit(edits, typing);
    }

    /// Pastes one piece per cursor if the counts match, otherwise all at each.
    pub fn paste(&mut self, pieces: &[String]) {
        let joined = pieces.join("\n");
        let one_each = pieces.len() == self.selections.len();
        let edits = self
            .selections
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let text = if one_each { &pieces[i] } else { &joined };
                (s.range(), text.clone())
            })
            .collect();
        self.edit(edits, false);
    }

    /// Deletes each selection or, where nothing is selected, up to `motion`.
    pub fn delete(&mut self, motion: Motion) {
        let ranges = self.selections.iter().map(|s| {
            if s.is_empty() {
                Selection {
                    anchor: s.head,
                    head: self.target(s.head, motion),
                }
            } else {
                *s
            }
        });
        let edits = merge(ranges.collect())
            .iter()
            .map(|s| (s.range(), String::new()))
            .collect();
        self.edit(edits, false);
    }

    fn edit(&mut self, edits: Vec<(Range<usize>, String)>, typing: bool) {
        let changes: Vec<Change> = edits
            .into_iter()
            .filter(|(range, text)| !range.is_empty() || !text.is_empty())
            .map(|(range, text)| Change {
                start: range.start,
                end: range.end,
                text,
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        let before = self.selections.clone();
        let inverse = self.apply(&changes);
        self.selections = merge(inverse.iter().map(|c| Selection::at(c.end)).collect());
        self.redo.clear();

        // Join consecutive typing at the same cursors into one undo step.
        if typing
            && let Some(last) = self.undo.last_mut()
            && last.typing
            && last.after == before
            && last.changes.len() == inverse.len()
            && inverse.iter().all(|c| c.text.is_empty())
        {
            for (i, (old, new)) in last.changes.iter_mut().zip(&inverse).enumerate() {
                // Each earlier cursor has added one more character.
                old.start += i;
                old.end = new.end;
            }
            last.after = self.selections.clone();
            return;
        }
        self.undo.push(Transaction {
            changes: inverse,
            before,
            after: self.selections.clone(),
            typing,
        });
    }

    pub fn undo(&mut self) -> bool {
        let Some(step) = self.undo.pop() else {
            return false;
        };
        let changes = self.apply(&step.changes);
        self.selections = step.before.clone();
        self.redo.push(Transaction { changes, ..step });
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(step) = self.redo.pop() else {
            return false;
        };
        let changes = self.apply(&step.changes);
        self.selections = step.after.clone();
        self.undo.push(Transaction {
            changes,
            typing: false,
            ..step
        });
        true
    }

    /// Applies changes (sorted, in current positions) and returns the reverse.
    fn apply(&mut self, changes: &[Change]) -> Vec<Change> {
        let mut inverse = Vec::with_capacity(changes.len());
        let mut shift = 0isize;
        for change in changes {
            let added = change.text.chars().count();
            let start = change.start.strict_add_signed(shift);
            inverse.push(Change {
                start,
                end: start + added,
                text: self.rope.slice(change.start..change.end).to_string(),
            });
            shift += added as isize - (change.end - change.start) as isize;
        }
        // Working backwards keeps the earlier positions valid.
        for change in changes.iter().rev() {
            let start = self.rope.char_to_byte(change.start);
            let old_end = self.rope.char_to_byte(change.end);
            let start_point = self.point(start);
            let old_end_point = self.point(old_end);
            self.rope.remove(change.start..change.end);
            self.rope.insert(change.start, &change.text);
            let new_end = start + change.text.len();
            self.pending.push(ByteEdit {
                start,
                old_end,
                new_end,
                start_point,
                old_end_point,
                new_end_point: self.point(new_end),
            });
        }
        self.version += 1;
        inverse
    }

    fn point(&self, byte: usize) -> Point {
        let row = self.rope.byte_to_line(byte);
        Point {
            row,
            column: byte - self.rope.line_to_byte(row),
        }
    }

    // ---- copying ----

    /// The selected text, one piece per cursor; whole lines where none is.
    pub fn copy(&self) -> Vec<String> {
        self.selections
            .iter()
            .map(|s| {
                let range = if s.is_empty() {
                    self.line_range(s.head)
                } else {
                    s.range()
                };
                self.rope.slice(range).to_string()
            })
            .collect()
    }

    pub fn cut(&mut self) -> Vec<String> {
        let text = self.copy();
        let ranges = self.selections.iter().map(|s| {
            let r = if s.is_empty() {
                self.line_range(s.head)
            } else {
                s.range()
            };
            Selection {
                anchor: r.start,
                head: r.end,
            }
        });
        // Two cursors on one line give the same range twice.
        let edits = merge(ranges.collect())
            .iter()
            .map(|s| (s.range(), String::new()))
            .collect();
        self.edit(edits, false);
        text
    }

    /// The whole line around `pos`, with its line ending.
    fn line_range(&self, pos: usize) -> Range<usize> {
        let line = self.rope.char_to_line(pos);
        self.rope.line_to_char(line)..self.rope.line_to_char(line + 1)
    }

    // ---- moving ----

    pub fn move_all(&mut self, motion: Motion, extend: bool) {
        let moved = self
            .selections
            .iter()
            .map(|s| {
                // Without Shift, Left and Right first collapse a selection.
                let head = match motion {
                    Motion::Left if !extend && !s.is_empty() => s.range().start,
                    Motion::Right if !extend && !s.is_empty() => s.range().end,
                    _ => self.target(s.head, motion),
                };
                Selection {
                    anchor: if extend { s.anchor } else { head },
                    head,
                }
            })
            .collect();
        self.set_selections(moved);
    }

    /// Adds a cursor on the line above the first or below the last.
    pub fn add_cursor(&mut self, below: bool) {
        let from = if below {
            self.selections.last()
        } else {
            self.selections.first()
        };
        let head = from.expect("a buffer always has a cursor").head;
        let motion = if below {
            Motion::Down(1)
        } else {
            Motion::Up(1)
        };
        let new = Selection::at(self.target(head, motion));
        let mut all = self.selections.clone();
        all.push(new);
        self.set_selections(all);
    }

    /// Selects the word at the cursor, or adds the next match of the selection.
    pub fn add_next_match(&mut self) {
        if self.selections.iter().any(Selection::is_empty) {
            let words = self.selections.iter().map(|s| {
                if s.is_empty() {
                    self.word_at(s.head)
                } else {
                    *s
                }
            });
            let words = words.collect();
            self.set_selections(words);
            return;
        }
        let last = self.primary().range();
        let needle = self.rope.slice(last.clone()).to_string();
        let taken = |start: usize| self.selections.iter().any(|s| s.range().start == start);
        let next = self
            .find_from(&needle, last.end)
            .or_else(|| self.find_from(&needle, 0))
            .filter(|&start| !taken(start));
        if let Some(start) = next {
            let mut all = self.selections.clone();
            all.push(Selection {
                anchor: start,
                head: start + needle.chars().count(),
            });
            self.set_selections(all);
        }
    }

    /// Finds single-line text at or after a position.
    fn find_from(&self, needle: &str, from: usize) -> Option<usize> {
        let first = self.rope.char_to_line(from);
        let mut start = from;
        for line in first..self.rope.len_lines() {
            let end = self.rope.line_to_char(line + 1);
            let text = self.rope.slice(start..end);
            let text = std::borrow::Cow::from(text);
            if let Some(byte) = text.find(needle) {
                return Some(start + text[..byte].chars().count());
            }
            start = end;
        }
        None
    }

    fn word_at(&self, pos: usize) -> Selection {
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let back = self.rope.chars_at(pos).reversed();
        let start = pos - back.take_while(|&c| is_word(c)).count();
        let end = pos + self.rope.chars_at(pos).take_while(|&c| is_word(c)).count();
        Selection {
            anchor: start,
            head: end,
        }
    }

    fn target(&self, pos: usize, motion: Motion) -> usize {
        let rope = &self.rope;
        match motion {
            Motion::Left => pos - self.previous_width(pos),
            Motion::Right => pos + self.next_width(pos),
            Motion::Up(n) => self.vertical(pos, |line| line.saturating_sub(n)),
            Motion::Down(n) => self.vertical(pos, |line| line.saturating_add(n)),
            Motion::LineStart => rope.line_to_char(rope.char_to_line(pos)),
            Motion::LineEnd => self.line_end(rope.char_to_line(pos)),
            Motion::FileStart => 0,
            Motion::FileEnd => rope.len_chars(),
            Motion::WordRight => pos + skip_word(rope.chars_at(pos)),
            Motion::WordLeft => pos - skip_word(rope.chars_at(pos).reversed()),
        }
    }

    /// Keeps the character offset within the line. M1 should keep the display
    /// column, which differs when a line has wide characters or tabs.
    fn vertical(&self, pos: usize, to: impl Fn(usize) -> usize) -> usize {
        let line = self.rope.char_to_line(pos);
        let column = pos - self.rope.line_to_char(line);
        let line = to(line).min(self.rope.len_lines() - 1);
        (self.rope.line_to_char(line) + column).min(self.line_end(line))
    }

    /// The position after a line's text, before its line ending.
    pub fn line_end(&self, line: usize) -> usize {
        let start = self.rope.line_to_char(line);
        let mut end = self.rope.line_to_char(line + 1);
        if end > start && self.rope.char(end - 1) == '\n' {
            end -= 1;
            if end > start && self.rope.char(end - 1) == '\r' {
                end -= 1;
            }
        }
        end
    }

    fn next_width(&self, pos: usize) -> usize {
        let end = (pos + GRAPHEME_WINDOW).min(self.rope.len_chars());
        let text = window(self.rope.slice(pos..end));
        text.graphemes(true).next().map_or(0, |g| g.chars().count())
    }

    fn previous_width(&self, pos: usize) -> usize {
        let text = window(self.rope.slice(pos.saturating_sub(GRAPHEME_WINDOW)..pos));
        let last = text.graphemes(true).next_back();
        last.map_or(0, |g| g.chars().count())
    }
}

fn window(slice: RopeSlice) -> String {
    slice.to_string()
}

/// Counts the characters to the far edge of the next word.
fn skip_word(chars: impl Iterator<Item = char>) -> usize {
    let class = |c: char| match c {
        c if c.is_whitespace() => 0,
        c if c.is_alphanumeric() || c == '_' => 1,
        _ => 2,
    };
    let mut count = 0;
    let mut current = 0;
    for c in chars {
        match (current, class(c)) {
            (0, next) => current = next,
            (now, next) if now != next => break,
            _ => {}
        }
        count += 1;
    }
    count
}

/// Sorts selections and joins those that meet.
fn merge(mut selections: Vec<Selection>) -> Vec<Selection> {
    selections.sort_by_key(|s| s.range().start);
    let mut merged: Vec<Selection> = Vec::with_capacity(selections.len());
    for next in selections {
        let Some(last) = merged.last_mut() else {
            merged.push(next);
            continue;
        };
        let (a, b) = (last.range(), next.range());
        let touching = b.start < a.end || (b.start == a.end && (a.is_empty() || b.is_empty()));
        if !touching {
            merged.push(next);
            continue;
        }
        let (start, end) = (a.start, a.end.max(b.end));
        let backwards = last.head < last.anchor || next.head < next.anchor;
        *last = if backwards {
            Selection {
                anchor: end,
                head: start,
            }
        } else {
            Selection {
                anchor: start,
                head: end,
            }
        };
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer(text: &str) -> Buffer {
        Buffer::new(Rope::from_str(text))
    }

    fn cursors(b: &mut Buffer, at: &[usize]) {
        b.set_selections(at.iter().map(|&p| Selection::at(p)).collect());
    }

    #[test]
    fn typing_is_one_undo_step_at_every_cursor() {
        let mut b = buffer("a\nb\nc\n");
        cursors(&mut b, &[1, 3, 5]);
        for c in ["x", "y", "z"] {
            b.insert(c);
        }
        assert_eq!(b.rope().to_string(), "axyz\nbxyz\ncxyz\n");
        let after = b.selections().to_vec();
        assert!(b.undo());
        assert_eq!(b.rope().to_string(), "a\nb\nc\n");
        assert_eq!(b.selections().len(), 3);
        assert!(b.redo());
        assert_eq!(b.rope().to_string(), "axyz\nbxyz\ncxyz\n");
        assert_eq!(b.selections(), after);
    }

    #[test]
    fn moving_ends_the_typing_step() {
        let mut b = buffer("");
        b.insert("a");
        b.move_all(Motion::Left, false);
        b.move_all(Motion::Right, false);
        b.insert("b");
        b.undo();
        assert_eq!(b.rope().to_string(), "a");
    }

    #[test]
    fn random_edits_undo_to_the_original() {
        let original = "fn main() {\r\n    let é = \"日本語 👩‍👩‍👧\";\n}\n\nend";
        for seed in 1..200u64 {
            let mut state = seed;
            let mut random = |n: usize| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                (state >> 33) as usize % n
            };
            let mut b = buffer(original);
            for _ in 0..60 {
                let len = b.rope().len_chars() + 1;
                match random(9) {
                    0 => cursors(&mut b, &[random(len), random(len), random(len)]),
                    1 => b.insert("ab\nc"),
                    2 => b.delete(Motion::Left),
                    3 => b.delete(Motion::WordRight),
                    4 => b.move_all(Motion::Down(1), true),
                    5 => b.add_next_match(),
                    6 => drop(b.cut()),
                    7 => b.paste(&["1".into(), "2".into(), "3".into()]),
                    _ => b.insert("q"),
                }
            }
            let (text, end) = (b.rope().to_string(), b.selections().to_vec());
            while b.undo() {}
            assert_eq!(b.rope().to_string(), original, "seed {seed}");
            while b.redo() {}
            assert_eq!(b.rope().to_string(), text, "seed {seed}");
            assert!(end.iter().all(|s| s.head <= b.rope().len_chars()));
        }
    }

    #[test]
    fn moves_over_whole_characters_and_line_endings() {
        let mut b = buffer("👩‍👩‍👧e\u{301}\r\nx");
        let mut stops = vec![];
        for _ in 0..4 {
            b.move_all(Motion::Right, false);
            stops.push(b.primary().head);
        }
        assert_eq!(stops, [5, 7, 9, 10]);
        b.move_all(Motion::Left, false);
        b.move_all(Motion::Left, false);
        assert_eq!(b.primary().head, 7);
    }

    #[test]
    fn next_match_selects_the_word_then_adds_matches() {
        let mut b = buffer("foo bar foo\nfoo");
        for _ in 0..3 {
            b.add_next_match();
        }
        assert_eq!(b.selections().len(), 3);
        b.add_next_match();
        assert_eq!(b.selections().len(), 3);
        b.insert("z");
        assert_eq!(b.rope().to_string(), "z bar z\nz");
    }

    #[test]
    fn copy_takes_the_line_and_paste_gives_each_cursor_its_piece() {
        let mut b = buffer("one\ntwo");
        assert_eq!(b.copy(), ["one\n"]);
        cursors(&mut b, &[0, 4]);
        b.paste(&["1".into(), "2".into()]);
        assert_eq!(b.rope().to_string(), "1one\n2two");
        b.undo();
        b.paste(&["1".into(), "2".into(), "3".into()]);
        assert_eq!(b.rope().to_string(), "1\n2\n3one\n1\n2\n3two");
    }

    #[test]
    fn only_line_feeds_end_lines() {
        let b = buffer("a\u{b}b\u{c}c\u{85}d\u{2028}e\rf\r\ng\n");
        assert_eq!(b.rope().len_lines(), 3);
        assert_eq!(b.line_end(0), 11);
    }
}
