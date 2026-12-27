use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

use grep_matcher::Matcher;
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use ropey::Rope;

/// Text is searched in pieces of about this size, always ending at a line end.
const BLOCK: usize = 1 << 20;

pub type SearchError = grep_regex::Error;

/// A compiled pattern. Matches never span lines.
pub struct Query(RegexMatcher);

impl Query {
    pub fn new(
        pattern: &str,
        regex: bool,
        match_case: bool,
        whole_word: bool,
    ) -> Result<Self, SearchError> {
        RegexMatcherBuilder::new()
            .multi_line(true)
            .line_terminator(Some(b'\n'))
            .fixed_strings(!regex)
            .case_insensitive(!match_case)
            .word(whole_word)
            .build(pattern)
            .map(Query)
    }
}

/// Finds every match, as byte ranges. Returns `None` if cancelled.
pub fn find_all(rope: &Rope, query: &Query, cancel: &AtomicBool) -> Option<Vec<Range<usize>>> {
    let mut found = Vec::new();
    let mut block: Vec<u8> = Vec::with_capacity(BLOCK + (1 << 16));
    let mut offset = 0;
    let mut search = |block: &[u8], offset: usize| {
        let _ = query.0.find_iter(block, |m| {
            if m.start() != m.end() {
                found.push(offset + m.start()..offset + m.end());
            }
            true
        });
    };
    for chunk in rope.chunks() {
        let searched = block.len();
        block.extend_from_slice(chunk.as_bytes());
        if block.len() < BLOCK {
            continue;
        }
        // Only the new part can hold a line end if the block is one long line.
        let new = &block[if searched < BLOCK { 0 } else { searched }..];
        let Some(end) = new.iter().rposition(|&b| b == b'\n') else {
            continue;
        };
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let end = block.len() - new.len() + end + 1;
        search(&block[..end], offset);
        offset += end;
        block.drain(..end);
    }
    search(&block, offset);
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(text: &str, pattern: &str, regex: bool, case: bool, word: bool) -> Vec<Range<usize>> {
        let query = Query::new(pattern, regex, case, word).unwrap();
        find_all(&Rope::from_str(text), &query, &AtomicBool::new(false)).unwrap()
    }

    #[test]
    fn options() {
        assert_eq!(find("Foo foo food", "foo", false, true, false).len(), 2);
        assert_eq!(find("Foo foo food", "foo", false, false, false).len(), 3);
        assert_eq!(find("Foo foo food", "foo", false, false, true).len(), 2);
        assert_eq!(find("a.c abc", "a.c", false, true, false), vec![0..3; 1]);
        assert_eq!(find("a.c abc", "a.c", true, true, false).len(), 2);
        assert_eq!(find("ab\nab", "^a", true, true, false), [0..1, 3..4]);
        assert!(Query::new("(", true, true, false).is_err());
    }

    #[test]
    fn matches_do_not_span_lines() {
        assert!(find("a\nb", r"a\sb", true, true, false).is_empty());
    }

    #[test]
    fn blocks_agree_with_a_plain_search() {
        let line = "some text with a needle in it, naïve 日本語\n";
        let mut text = line.repeat(60_000);
        text.push_str(&"x needle ".repeat(300_000));
        text.push_str("\nneedle");
        let expected: Vec<_> = text
            .match_indices("needle")
            .map(|(i, m)| i..i + m.len())
            .collect();
        assert_eq!(find(&text, "needle", false, true, false), expected);
    }
}
