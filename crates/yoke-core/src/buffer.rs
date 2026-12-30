use std::ops::Range;

use ropey::{Rope, RopeSlice};
use unicode_segmentation::UnicodeSegmentation;

use crate::search::find_text;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Typed text. The next typed character may join the same undo step.
    Typing {
        after_space: bool,
    },
    DeletingLeft,
    DeletingRight,
    Other,
}

#[derive(Clone, Debug)]
struct Transaction {
    /// Changes that undo (or redo) this step. In order, and not overlapping.
    changes: Vec<Change>,
    before: Cursors,
    after: Cursors,
    /// The contents on each side, as given by `Buffer::contents`.
    from: u64,
    to: u64,
    step: Step,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Cursors {
    /// Sorted, and never overlapping.
    all: Vec<Selection>,
    /// The one the view follows.
    primary: usize,
}

/// What happens to the cursors after an edit.
enum After {
    /// One cursor after each new piece of text. The view follows this one.
    Collapse(usize),
    /// Every selection keeps its text.
    Keep,
}

/// A search for the next text that is the same as the selection. It has its own
/// snapshot of the text, so it can run on another thread.
pub struct NextMatch {
    rope: Rope,
    version: u64,
    selected: Selection,
}

impl NextMatch {
    /// Searches to the end of the text, and then from its start.
    pub fn find(&self) -> Option<Selection> {
        let range = self.selected.range();
        let needle = self.rope.slice(range.clone()).to_string();
        let from = self.rope.char_to_byte(range.end);
        let found = find_text(&self.rope, &needle, from);
        let found = found.or_else(|| find_text(&self.rope, &needle, 0))?;
        let start = self.rope.byte_to_char(found);
        Some(Selection {
            anchor: start,
            head: start + range.len(),
        })
    }
}

/// Text, its cursors and its history. Every change raises `version`.
pub struct Buffer {
    rope: Rope,
    version: u64,
    /// Identifies the text: undoing a change brings the old number back.
    contents: u64,
    last_contents: u64,
    cursors: Cursors,
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    pending: Vec<ByteEdit>,
}

impl Buffer {
    pub fn new(rope: Rope) -> Self {
        Self {
            rope,
            version: 0,
            contents: 0,
            last_contents: 0,
            cursors: Cursors {
                all: vec![Selection::at(0)],
                primary: 0,
            },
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

    /// A number for the current text. Undoing to earlier text gives its
    /// number again, so this can tell whether anything needs saving.
    pub fn contents(&self) -> u64 {
        self.contents
    }

    /// Always at least one; sorted, and never overlapping.
    pub fn selections(&self) -> &[Selection] {
        &self.cursors.all
    }

    /// The cursor added last, which the view follows.
    pub fn primary(&self) -> Selection {
        self.cursors.all[self.cursors.primary]
    }

    /// Changes since the last call, in the order they were applied.
    pub fn take_edits(&mut self) -> Vec<ByteEdit> {
        std::mem::take(&mut self.pending)
    }

    /// Sets the cursors. The last one given is the one the view follows.
    pub fn set_selections(&mut self, selections: Vec<Selection>) {
        let len = self.rope.len_chars();
        let clamp = |s: Selection| Selection {
            anchor: s.anchor.min(len),
            head: s.head.min(len),
        };
        let all: Vec<_> = selections.into_iter().map(clamp).collect();
        let primary = all.len().saturating_sub(1);
        self.set_cursors(all, primary);
    }

    fn set_cursors(&mut self, all: Vec<Selection>, primary: usize) {
        self.cursors = merge(all, primary);
        self.end_step();
    }

    pub fn add_selection(&mut self, new: Selection) {
        let mut all = self.cursors.all.clone();
        all.push(new);
        self.set_selections(all);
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

    /// The next edit starts a new undo step.
    pub fn end_step(&mut self) {
        if let Some(last) = self.undo.last_mut() {
            last.step = Step::Other;
        }
    }

    // ---- editing ----

    /// Replaces every selection with `text`.
    pub fn insert(&mut self, text: &str) {
        let mut chars = text.chars();
        let step = match (chars.next(), chars.next()) {
            (Some(c), None) if c != '\n' => Step::Typing {
                after_space: c.is_whitespace(),
            },
            _ => Step::Other,
        };
        self.replace_selections(step, |_, _| text.to_owned());
    }

    /// Replaces each selection with a text that may depend on it.
    pub fn insert_each(&mut self, text: impl Fn(&Rope, &Selection) -> String) {
        self.replace_selections(Step::Other, text);
    }

    fn replace_selections(&mut self, step: Step, text: impl Fn(&Rope, &Selection) -> String) {
        let edits = self.cursors.all.iter();
        let edits = edits.map(|s| (s.range(), text(&self.rope, s))).collect();
        self.edit(edits, step, After::Collapse(self.cursors.primary));
    }

    /// Pastes one piece per cursor if the counts match, otherwise all at each,
    /// joined with `ending`.
    pub fn paste(&mut self, pieces: &[String], ending: &str) {
        let joined = join(pieces, ending);
        let one_each = pieces.len() == self.cursors.all.len();
        let edits = self
            .cursors
            .all
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let text = if one_each { &pieces[i] } else { &joined };
                (s.range(), text.clone())
            })
            .collect();
        self.edit(edits, Step::Other, After::Collapse(self.cursors.primary));
    }

    /// Deletes each selection or, where nothing is selected, up to `motion`.
    pub fn delete(&mut self, motion: Motion) {
        let step = if self.cursors.all.iter().any(|s| !s.is_empty()) {
            Step::Other
        } else {
            match motion {
                Motion::Left => Step::DeletingLeft,
                Motion::Right => Step::DeletingRight,
                _ => Step::Other,
            }
        };
        let ranges = self.cursors.all.iter().map(|s| {
            if s.is_empty() {
                Selection {
                    anchor: s.head,
                    head: self.target(s.head, motion),
                }
            } else {
                *s
            }
        });
        let ranges = ranges.collect();
        self.delete_ranges(ranges, step);
    }

    fn delete_ranges(&mut self, ranges: Vec<Selection>, step: Step) {
        let ranges = merge(ranges, self.cursors.primary);
        let edits = ranges.all.iter().map(|s| (s.range(), String::new()));
        self.edit(edits.collect(), step, After::Collapse(ranges.primary));
    }

    /// Replaces some ranges, in order and not overlapping, as one undo step.
    /// The cursors stay with the text around them.
    pub fn replace(&mut self, edits: Vec<(Range<usize>, String)>) {
        self.edit(edits, Step::Other, After::Keep);
    }

    /// Changes the whole text as one undo step, touching only what differs.
    pub fn replace_all(&mut self, new: &Rope) {
        let same = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| {
            a.zip(b).take_while(|(a, b)| a == b).count()
        };
        let (old_len, new_len) = (self.rope.len_chars(), new.len_chars());
        let start = same(&mut self.rope.chars(), &mut new.chars());
        let end = same(
            &mut self.rope.chars_at(old_len).reversed(),
            &mut new.chars_at(new_len).reversed(),
        );
        let end = end.min(old_len.min(new_len) - start);
        let text = new.slice(start..new_len - end).to_string();
        self.replace(vec![(start..old_len - end, text)]);
    }

    /// Adds `unit` at the start of every line with a selection.
    pub fn indent(&mut self, unit: &str) {
        let lines = self.selected_lines();
        let filled = lines.into_iter().filter(|&line| {
            // Do not give empty lines trailing spaces.
            self.line_end(line) > self.rope.line_to_char(line)
        });
        let edits = filled.map(|line| {
            let start = self.rope.line_to_char(line);
            (start..start, unit.to_owned())
        });
        let edits = edits.collect();
        self.replace(edits);
    }

    /// Removes a tab, or up to `width` spaces, from every selected line.
    pub fn outdent(&mut self, width: usize) {
        let lines = self.selected_lines().into_iter();
        let edits = lines.map(|line| {
            let start = self.rope.line_to_char(line);
            let mut chars = self.rope.chars_at(start);
            let count = match chars.next() {
                Some('\t') => 1,
                Some(' ') => 1 + chars.take(width - 1).take_while(|&c| c == ' ').count(),
                _ => 0,
            };
            (start..start + count, String::new())
        });
        let edits = edits.collect();
        self.replace(edits);
    }

    /// Every line touched by a selection, once.
    pub fn selected_lines(&self) -> Vec<usize> {
        let mut lines = Vec::new();
        for s in &self.cursors.all {
            let range = s.range();
            let first = self.rope.char_to_line(range.start);
            let mut last = self.rope.char_to_line(range.end);
            // A selection that ends at the start of a line does not touch it.
            if last > first && self.rope.line_to_char(last) == range.end {
                last -= 1;
            }
            let from = lines.last().map_or(first, |&l: &usize| first.max(l + 1));
            lines.extend(from..=last);
        }
        lines
    }

    fn edit(&mut self, edits: Vec<(Range<usize>, String)>, step: Step, after: After) {
        let places: Vec<Range<usize>> = edits.iter().map(|(range, _)| range.clone()).collect();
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
        let before = self.cursors.clone();
        let from = self.contents;
        let inverse = self.apply(&changes);
        self.last_contents += 1;
        self.contents = self.last_contents;
        self.cursors = match after {
            After::Collapse(primary) => {
                // A cursor with nothing to change stays where it was.
                let end = |place: &Range<usize>| {
                    let key = (place.start, place.end);
                    match changes.binary_search_by_key(&key, |c| (c.start, c.end)) {
                        Ok(i) => inverse[i].end,
                        Err(_) => carry(place.end, &changes, &inverse),
                    }
                };
                let all: Vec<_> = places.iter().map(|p| Selection::at(end(p))).collect();
                merge(all, primary)
            }
            After::Keep => {
                let keep = |s: &Selection| Selection {
                    anchor: carry(s.anchor, &changes, &inverse),
                    head: carry(s.head, &changes, &inverse),
                };
                merge(before.all.iter().map(keep).collect(), before.primary)
            }
        };
        self.redo.clear();
        if self.join(step, &before, &inverse) {
            return;
        }
        self.undo.push(Transaction {
            changes: inverse,
            before,
            after: self.cursors.clone(),
            from,
            to: self.contents,
            step,
        });
    }

    /// Adds typing or deleting to the step before it, if they belong together.
    fn join(&mut self, step: Step, before: &Cursors, inverse: &[Change]) -> bool {
        let Some(last) = self.undo.last_mut() else {
            return false;
        };
        if last.after != *before || last.changes.len() != inverse.len() {
            return false;
        }
        let pairs = last.changes.iter_mut().zip(inverse);
        match (last.step, step) {
            // A new word starts a new step.
            (Step::Typing { after_space: true }, Step::Typing { after_space: false }) => {
                return false;
            }
            (Step::Typing { .. }, Step::Typing { .. }) => {
                if inverse.iter().any(|c| !c.text.is_empty()) {
                    return false;
                }
                for (i, (old, new)) in pairs.enumerate() {
                    // Each earlier cursor has added one more character.
                    old.start += i;
                    old.end = new.end;
                }
            }
            (Step::DeletingLeft, Step::DeletingLeft) => {
                for (old, new) in pairs {
                    let text = new.text.clone() + &old.text;
                    *old = Change {
                        text,
                        ..new.clone()
                    };
                }
            }
            (Step::DeletingRight, Step::DeletingRight) => {
                for (old, new) in pairs {
                    let text = std::mem::take(&mut old.text) + &new.text;
                    *old = Change {
                        text,
                        ..new.clone()
                    };
                }
            }
            _ => return false,
        }
        last.after = self.cursors.clone();
        last.to = self.contents;
        last.step = step;
        true
    }

    pub fn undo(&mut self) -> bool {
        let Some(step) = self.undo.pop() else {
            return false;
        };
        let changes = self.apply(&step.changes);
        self.cursors = step.before.clone();
        self.contents = step.from;
        self.redo.push(Transaction { changes, ..step });
        self.end_step();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(step) = self.redo.pop() else {
            return false;
        };
        let changes = self.apply(&step.changes);
        self.cursors = step.after.clone();
        self.contents = step.to;
        self.undo.push(Transaction {
            changes,
            step: Step::Other,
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
    /// Cursors that share a line give it once.
    pub fn copy(&self) -> Vec<String> {
        let mut last_line = None;
        let pieces = self.cursors.all.iter().filter_map(|s| {
            let range = if s.is_empty() {
                let line = self.line_range(s.head);
                if last_line.replace(line.clone()) == Some(line.clone()) {
                    return None;
                }
                line
            } else {
                s.range()
            };
            Some(self.rope.slice(range).to_string())
        });
        pieces.collect()
    }

    pub fn cut(&mut self) -> Vec<String> {
        let text = self.copy();
        let ranges = self.cursors.all.iter().map(|s| {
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
        let ranges = ranges.collect();
        self.delete_ranges(ranges, Step::Other);
        text
    }

    /// The whole line around `pos`, with its line ending.
    fn line_range(&self, pos: usize) -> Range<usize> {
        let line = self.rope.char_to_line(pos);
        self.rope.line_to_char(line)..self.rope.line_to_char(line + 1)
    }

    // ---- moving ----

    pub fn move_all(&mut self, motion: Motion, extend: bool) {
        let heads: Vec<usize> = self
            .cursors
            .all
            .iter()
            // Without Shift, Left and Right first collapse a selection.
            .map(|s| match motion {
                Motion::Left if !extend && !s.is_empty() => s.range().start,
                Motion::Right if !extend && !s.is_empty() => s.range().end,
                _ => self.target(s.head, motion),
            })
            .collect();
        self.move_heads(&heads, extend);
    }

    /// Moves each cursor to its own place.
    pub fn move_heads(&mut self, heads: &[usize], extend: bool) {
        let moved = self
            .cursors
            .all
            .iter()
            .zip(heads)
            .map(|(s, &head)| Selection {
                anchor: if extend { s.anchor } else { head },
                head,
            });
        let moved = moved.collect();
        self.set_cursors(moved, self.cursors.primary);
    }

    /// Selects the word at each cursor without a selection. If there is none,
    /// returns the search for the next match of the selection.
    pub fn select_word_or_search(&mut self) -> Option<NextMatch> {
        if self.cursors.all.iter().any(Selection::is_empty) {
            let words = self.cursors.all.iter().map(|s| {
                if s.is_empty() {
                    self.word_at(s.head)
                } else {
                    *s
                }
            });
            let words = words.collect();
            self.set_cursors(words, self.cursors.primary);
            return None;
        }
        Some(NextMatch {
            rope: self.rope.clone(),
            version: self.version,
            selected: self.primary(),
        })
    }

    /// Adds what a search found, unless it is selected already, or the text or
    /// the selection has changed since the search began.
    pub fn add_match(&mut self, search: &NextMatch, found: Selection) {
        let same = search.version == self.version && search.selected == self.primary();
        let start = found.range().start;
        let taken = self.cursors.all.iter().any(|s| s.range().start == start);
        if same && !taken {
            self.add_selection(found);
        }
    }

    fn word_at(&self, pos: usize) -> Selection {
        let back = self.rope.chars_at(pos).reversed();
        let start = pos - count_class(back, Some(Class::Word));
        let end = pos + count_class(self.rope.chars_at(pos), Some(Class::Word));
        // A mark at the end is not counted.
        let end = self.boundary(end);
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
            Motion::LineStart => rope.line_to_char(rope.char_to_line(pos)),
            Motion::LineEnd => self.line_end(rope.char_to_line(pos)),
            Motion::FileStart => 0,
            Motion::FileEnd => rope.len_chars(),
            // Neither may stop inside a joined emoji.
            Motion::WordRight => self.boundary(pos + skip_word(rope.chars_at(pos))),
            Motion::WordLeft => {
                let to = pos - skip_word(rope.chars_at(pos).reversed());
                match self.boundary(to) {
                    late if late > to => late - self.previous_width(late),
                    exact => exact,
                }
            }
        }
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

    /// The nearest boundary between characters at or after `pos`.
    pub fn boundary(&self, pos: usize) -> usize {
        let len = self.rope.len_chars();
        if pos >= len {
            return len;
        }
        let from = pos.saturating_sub(GRAPHEME_WINDOW);
        let end = (pos + GRAPHEME_WINDOW).min(len);
        let mut at = from;
        for g in window(self.rope.slice(from..end)).graphemes(true) {
            if at >= pos {
                break;
            }
            at += g.chars().count();
        }
        at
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

/// Whether a character belongs to a word by itself.
pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Blank,
    Word,
    Other,
}

impl Class {
    /// None for a mark that belongs to the character before it.
    fn of(c: char) -> Option<Self> {
        if c.is_whitespace() {
            Some(Self::Blank)
        } else if is_word(c) {
            Some(Self::Word)
        } else if !c.is_ascii() && ['a', c].iter().collect::<String>().graphemes(true).count() == 1
        {
            None
        } else {
            Some(Self::Other)
        }
    }
}

/// Counts the characters to the far edge of the next word.
fn skip_word(chars: impl Iterator<Item = char> + Clone) -> usize {
    let blanks = count_class(chars.clone(), Some(Class::Blank));
    blanks + count_class(chars.skip(blanks), None)
}

/// Counts the characters of one class, with their marks. Without a class, it
/// is that of the first character. Going back, marks come before the character
/// that they belong to, and then count only if it does.
fn count_class(chars: impl Iterator<Item = char>, mut class: Option<Class>) -> usize {
    let (mut count, mut marks) = (0, 0);
    for c in chars {
        match Class::of(c) {
            None => marks += 1,
            Some(next) if *class.get_or_insert(next) == next => {
                count += marks + 1;
                marks = 0;
            }
            Some(_) => break,
        }
    }
    count
}

/// Where a position ends up after some changes.
fn carry(pos: usize, changes: &[Change], inverse: &[Change]) -> usize {
    let before = changes.partition_point(|c| c.start <= pos);
    let Some(i) = before.checked_sub(1) else {
        return pos;
    };
    let (old, new) = (&changes[i], &inverse[i]);
    if pos >= old.end {
        pos - old.end + new.end
    } else {
        new.start + (pos - old.start).min(new.end - new.start)
    }
}

/// Sorts selections and joins those that meet, keeping track of one of them.
fn merge(selections: Vec<Selection>, primary: usize) -> Cursors {
    let mut sorted: Vec<_> = selections.into_iter().enumerate().collect();
    sorted.sort_by_key(|(_, s)| (s.range().start, s.range().end));
    let mut all: Vec<Selection> = Vec::with_capacity(sorted.len());
    let mut kept = 0;
    for (index, next) in sorted {
        let meets = all.last().is_some_and(|last| {
            let (a, b) = (last.range(), next.range());
            b.start < a.end || b.start == a.end && (a.is_empty() || b.is_empty())
        });
        if meets {
            let last = all.last_mut().expect("something was met");
            let (start, end) = (last.range().start, last.range().end.max(next.range().end));
            let backwards = last.head < last.anchor || next.head < next.anchor;
            let (anchor, head) = if backwards {
                (end, start)
            } else {
                (start, end)
            };
            *last = Selection { anchor, head };
        } else {
            all.push(next);
        }
        if index == primary {
            kept = all.len() - 1;
        }
    }
    Cursors { all, primary: kept }
}

/// The text of several pieces, each on a line of its own.
pub fn join(pieces: &[String], ending: &str) -> String {
    let mut text = String::new();
    for piece in pieces {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push_str(ending);
        }
        text.push_str(piece);
    }
    text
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
        assert_eq!(b.primary().head, 14);
        let after = b.selections().to_vec();
        assert!(b.undo());
        assert_eq!(b.rope().to_string(), "a\nb\nc\n");
        assert_eq!(b.selections().len(), 3);
        assert!(b.redo());
        assert_eq!(b.rope().to_string(), "axyz\nbxyz\ncxyz\n");
        assert_eq!(b.selections(), after);
    }

    #[test]
    fn a_combining_mark_belongs_to_the_character_before_it() {
        for (text, right, left) in [
            ("cafe\u{301}s x", 6, 0),
            ("a e\u{301}", 1, 2),
            ("s\u{2764}\u{fe0f}t", 1, 3),
            ("!\u{301}a", 2, 2),
        ] {
            let mut b = buffer(text);
            b.move_all(Motion::WordRight, false);
            assert_eq!(b.primary().head, right, "right in {text}");
            let word = text.trim_end_matches(" x").chars().count();
            cursors(&mut b, &[word]);
            b.move_all(Motion::WordLeft, false);
            assert_eq!(b.primary().head, left, "left in {text}");
        }
        assert_eq!(buffer("e\u{301} x").word_at(0).range(), 0..2);
        for at in [0, 5, 6] {
            assert_eq!(buffer("cafe\u{301}s x").word_at(at).range(), 0..6, "{at}");
        }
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
                match random(12) {
                    0 => cursors(&mut b, &[random(len), random(len), random(len)]),
                    1 => b.insert("ab\nc"),
                    2 => b.delete(Motion::Left),
                    3 => b.delete(Motion::WordRight),
                    4 => b.move_all(Motion::WordRight, true),
                    5 => add_next_match(&mut b),
                    6 => drop(b.cut()),
                    7 => b.paste(&["1".into(), "2".into(), "3".into()], "\n"),
                    8 => b.indent("  "),
                    9 => b.outdent(2),
                    10 => b.delete(Motion::Right),
                    _ => b.insert("q"),
                }
                assert!(b.selections().is_sorted_by_key(|s| s.range().start));
            }
            assert_eq!(b.contents() == 0, b.version() == 0);
            let (text, end) = (b.rope().to_string(), b.selections().to_vec());
            while b.undo() {}
            assert_eq!(b.rope().to_string(), original, "seed {seed}");
            assert_eq!(b.contents(), 0);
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

    fn add_next_match(b: &mut Buffer) {
        if let Some(search) = b.select_word_or_search()
            && let Some(found) = search.find()
        {
            b.add_match(&search, found);
        }
    }

    #[test]
    fn a_match_is_not_added_to_a_changed_text_or_selection() {
        let mut b = buffer("foo bar foo");
        add_next_match(&mut b);
        let search = b.select_word_or_search().unwrap();
        let found = search.find().unwrap();
        cursors(&mut b, &[4]);
        b.add_match(&search, found);
        assert_eq!(b.selections(), [Selection::at(4)]);
        b.select_all();
        let search = b.select_word_or_search().unwrap();
        b.insert("x");
        b.select_all();
        b.add_match(&search, Selection::at(0));
        assert_eq!(b.selections().len(), 1);
        assert_eq!(b.primary().range(), 0..1);
    }

    #[test]
    fn next_match_selects_the_word_then_adds_matches() {
        let mut b = buffer("foo bar foo\nfoo");
        for _ in 0..3 {
            add_next_match(&mut b);
        }
        assert_eq!(b.selections().len(), 3);
        add_next_match(&mut b);
        assert_eq!(b.selections().len(), 3);
        b.insert("z");
        assert_eq!(b.rope().to_string(), "z bar z\nz");
    }

    #[test]
    fn copy_takes_the_line_and_paste_gives_each_cursor_its_piece() {
        let mut b = buffer("one\ntwo");
        assert_eq!(b.copy(), ["one\n"]);
        cursors(&mut b, &[0, 4]);
        b.paste(&["1".into(), "2".into()], "\n");
        assert_eq!(b.rope().to_string(), "1one\n2two");
        b.undo();
        b.paste(&["1".into(), "2".into(), "3".into()], "\r\n");
        assert_eq!(b.rope().to_string(), "1\r\n2\r\n3one\n1\r\n2\r\n3two");
        // Whole lines already have their endings.
        let mut b = buffer("");
        b.paste(&["1\n".into(), "2\n".into()], "\n");
        assert_eq!(b.rope().to_string(), "1\n2\n");
    }

    #[test]
    fn only_line_feeds_end_lines() {
        let b = buffer("a\u{b}b\u{c}c\u{85}d\u{2028}e\rf\r\ng\n");
        assert_eq!(b.rope().len_lines(), 3);
        assert_eq!(b.line_end(0), 11);
    }

    #[test]
    fn words_and_runs_of_deleting_are_undo_steps() {
        let mut b = buffer("");
        for c in "one two".chars() {
            b.insert(&c.to_string());
        }
        let typed = b.contents();
        for _ in 0..3 {
            b.delete(Motion::Left);
        }
        assert_eq!(b.rope().to_string(), "one ");
        b.undo();
        assert_eq!(b.rope().to_string(), "one two");
        assert_eq!(b.contents(), typed);
        b.undo();
        assert_eq!(b.rope().to_string(), "one ");
        b.move_all(Motion::FileStart, false);
        b.delete(Motion::Right);
        b.delete(Motion::Right);
        b.undo();
        assert_eq!(b.rope().to_string(), "one ");
        assert_eq!(b.primary().head, 0);
    }

    #[test]
    fn indenting_keeps_the_selection() {
        let mut b = buffer("a\n\n  b\n\tc\nd");
        b.set_selections(vec![Selection { anchor: 0, head: 9 }]);
        b.indent("    ");
        assert_eq!(b.rope().to_string(), "    a\n\n      b\n    \tc\nd");
        b.outdent(4);
        b.outdent(4);
        assert_eq!(b.rope().to_string(), "a\n\nb\nc\nd");
        assert_eq!(b.selected_lines(), [0, 1, 2, 3]);
    }

    #[test]
    fn replacing_everything_changes_only_the_difference() {
        for (old, new) in [
            ("one two three", "one 2 three"),
            ("aaa", "aa"),
            ("aa", "aaaa"),
            ("", "x"),
            ("x", ""),
            ("same", "same"),
        ] {
            let mut b = buffer(old);
            b.set_selections(vec![Selection::at(old.len())]);
            b.replace_all(&Rope::from_str(new));
            assert_eq!(b.rope().to_string(), new);
            assert_eq!(b.primary().head, new.len());
            assert_eq!(b.undo(), old != new);
            assert_eq!(b.rope().to_string(), old);
        }
    }

    #[test]
    fn cutting_shared_lines_keeps_the_right_cursor() {
        let mut b = buffer("aaaa\nbbbb\ncccc\ndddd\n");
        // Two on the first line, and the view follows the one on the second.
        cursors(&mut b, &[1, 3, 16, 6]);
        assert_eq!(b.cut(), ["aaaa\n", "bbbb\n", "dddd\n"]);
        assert_eq!(b.rope().to_string(), "cccc\n");
        let heads: Vec<_> = b.selections().iter().map(|s| s.head).collect();
        assert_eq!(heads, [0, 5]);
        assert_eq!(b.primary().head, 0);
    }

    #[test]
    fn a_cursor_with_nothing_to_delete_stays() {
        let mut b = buffer("a\nb\nc");
        cursors(&mut b, &[0, 3, 5]);
        b.delete(Motion::Left);
        assert_eq!(b.rope().to_string(), "a\n\n");
        let heads: Vec<_> = b.selections().iter().map(|s| s.head).collect();
        assert_eq!(heads, [0, 2, 3]);
    }

    #[test]
    fn character_boundaries_do_not_split_joined_emoji() {
        let b = buffer("ab👩‍👩‍👧c");
        assert_eq!(b.boundary(1), 1);
        assert_eq!(b.boundary(2), 2);
        for inside in 3..=7 {
            assert_eq!(b.boundary(inside), 7);
        }
        assert_eq!(b.boundary(99), 8);
    }

    #[test]
    fn words_never_end_inside_a_character() {
        let mut b = buffer("a 👩‍👩‍👧👩‍👩‍👧 e\u{301}x\u{301} 🇿🇦b");
        for motion in [Motion::WordRight, Motion::WordLeft] {
            let mut last = usize::MAX;
            while b.primary().head != last {
                last = b.primary().head;
                assert_eq!(b.boundary(last), last, "{motion:?}");
                b.move_all(motion, false);
            }
        }
        assert_eq!(b.primary().head, 0);
    }
}
