use std::ops::Range;

use bark_term_core::{ByteEdit, Rope, RopeSlice};

use crate::scan::{self, Spans, State};
use crate::{Highlights, Language};

/// Lines between saved states.
const GAP: usize = 64;

/// Longer lines, in bytes, are left uncoloured and do not affect later ones.
const LONG_LINE: usize = 100_000;

/// The scanner's state at the start of some lines.
pub struct Cache {
    language: Language,
    /// In line order. The first is always line 0.
    saved: Vec<(usize, State)>,
    /// How many saved states are known to be right.
    right: usize,
    /// The last line changed since the states after `right` were saved. They
    /// are right again if a later one turns out to be unchanged.
    changed: usize,
    line: Vec<u8>,
}

impl Cache {
    pub fn new(language: Language) -> Self {
        Self {
            language,
            saved: vec![(0, State::default())],
            right: 1,
            changed: 0,
            line: Vec::new(),
        }
    }

    pub fn edit(&mut self, edits: &[ByteEdit]) {
        for e in edits {
            let (start, old_end, new_end) =
                (e.start_point.row, e.old_end_point.row, e.new_end_point.row);
            // The state at the start of the first changed line still holds.
            let keep = self.saved.partition_point(|s| s.0 <= start);
            let after = self.saved.partition_point(|s| s.0 <= old_end);
            self.saved.drain(keep..after);
            for (line, _) in &mut self.saved[keep..] {
                *line = *line - old_end + new_end;
            }
            if self.changed > old_end {
                self.changed = self.changed - old_end + new_end;
            }
            self.changed = self.changed.max(new_end);
            self.right = self.right.min(keep);
            if self.right == self.saved.len() {
                self.changed = 0;
            }
        }
    }

    /// Scans up to `target`, or for `limit` lines. Returns whether it arrived.
    pub fn advance(&mut self, rope: &Rope, target: usize, limit: usize) -> bool {
        let (first, mut state) = self.saved[self.right - 1];
        if self.arrived(target) {
            return true;
        }
        let mut last_saved = first;
        let mut spans = Spans::new();
        for (line, text) in (first..).zip(rope.lines_at(first)) {
            if line > first {
                let next = self.saved.get_mut(self.right);
                if let Some(next) = next.filter(|next| next.0 == line) {
                    if line > self.changed && next.1 == state {
                        // Nothing after this line is affected by the changes.
                        self.right = self.saved.len();
                        self.changed = 0;
                        return self.arrived(target) || self.advance(rope, target, limit);
                    }
                    if next.1 != state {
                        // Those after it were saved for the state it had.
                        next.1 = state;
                        self.changed = self.changed.max(line);
                    }
                    self.right += 1;
                    if self.right == self.saved.len() {
                        self.changed = 0;
                    }
                    last_saved = line;
                } else if line - last_saved >= GAP {
                    self.saved.insert(self.right, (line, state));
                    self.right += 1;
                    last_saved = line;
                }
            }
            if line >= target {
                return true;
            }
            if last_saved == line && line - first >= limit {
                return false;
            }
            spans.clear();
            state = self.scan(text, state, &mut spans).unwrap_or(state);
        }
        true
    }

    /// Whether a right state is close enough to `target` to start from.
    fn arrived(&self, target: usize) -> bool {
        self.saved[self.right - 1].0 + GAP > target
    }

    /// Colours a byte range. `advance` must have reached its first line.
    pub fn highlight(&mut self, rope: &Rope, range: Range<usize>) -> Highlights {
        let mut found = Highlights::default();
        let last = rope.byte_to_line(range.end);
        let first = rope.byte_to_line(range.start);
        let from = self.saved[..self.right].partition_point(|s| s.0 <= first) - 1;
        let (from, mut state) = self.saved[from];
        let mut start = rope.line_to_byte(from);
        let mut spans = Spans::new();
        for text in rope.lines_at(from).take(last + 1 - from) {
            spans.clear();
            match self.scan(text, state, &mut spans) {
                Some(next) => state = next,
                None => found.long_line |= start + text.len_bytes() > range.start,
            }
            for (span, kind) in spans.drain(..) {
                let span = span.start + start..span.end + start;
                if span.start < range.end && span.end > range.start {
                    found.spans.push((span, kind));
                }
            }
            start += text.len_bytes();
        }
        found
    }

    /// Returns `None` if the line is too long.
    fn scan(&mut self, text: RopeSlice, state: State, spans: &mut Spans) -> Option<State> {
        if text.len_bytes() > LONG_LINE {
            return None;
        }
        if let Some(text) = text.as_str() {
            return Some(scan::line(self.language, text.as_bytes(), state, spans));
        }
        self.line.clear();
        for chunk in text.chunks() {
            self.line.extend_from_slice(chunk.as_bytes());
        }
        Some(scan::line(self.language, &self.line, state, spans))
    }
}

#[cfg(test)]
mod tests;
