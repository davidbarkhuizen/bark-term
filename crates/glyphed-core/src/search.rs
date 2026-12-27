use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

use grep_matcher::{Captures, Matcher};
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use ropey::Rope;

/// Text is searched in pieces of about this size, always ending at a line end.
const BLOCK: usize = 1 << 20;

pub type SearchError = grep_regex::Error;

/// A compiled pattern. Matches never span lines.
pub struct Query {
    matcher: RegexMatcher,
    regex: bool,
}

/// Text to put in place of a match, by its byte range.
pub type Replacement = (Range<usize>, String);

impl Query {
    pub fn new(
        pattern: &str,
        regex: bool,
        match_case: bool,
        whole_word: bool,
    ) -> Result<Self, SearchError> {
        let matcher = RegexMatcherBuilder::new()
            .multi_line(true)
            // Lets `$` match before CR LF.
            .crlf(true)
            .fixed_strings(!regex)
            .case_insensitive(!match_case)
            .word(whole_word)
            .build(pattern)?;
        Ok(Self { matcher, regex })
    }

    /// Finds every match in some whole lines, as byte ranges.
    pub fn find(&self, text: &[u8], mut found: impl FnMut(Range<usize>)) {
        // The matcher itself cannot fail.
        let _ = self.matcher.find_iter(text, |m| {
            if m.start() != m.end() {
                found(m.start()..m.end());
            }
            true
        });
    }

    /// Like `find`, but also gives the text to put in place of each match. In
    /// a regular expression search, `$1` or `${name}` stands for a group.
    pub fn replace(&self, text: &[u8], template: &str, mut found: impl FnMut(Replacement)) {
        if !self.regex {
            self.find(text, |range| found((range, template.to_owned())));
            return;
        }
        let Ok(mut groups) = self.matcher.new_captures() else {
            return;
        };
        let _ = self.matcher.captures_iter(text, &mut groups, |groups| {
            let Some(whole) = groups.get(0) else {
                return true;
            };
            if whole.start() != whole.end() {
                let mut new = Vec::new();
                let index = |name: &str| self.matcher.capture_index(name);
                groups.interpolate(index, text, template.as_bytes(), &mut new);
                let new = String::from_utf8_lossy(&new).into_owned();
                found((whole.start()..whole.end(), new));
            }
            true
        });
    }
}

/// Finds every match, as byte ranges. Returns `None` if cancelled.
pub fn find_all(rope: &Rope, query: &Query, cancel: &AtomicBool) -> Option<Vec<Range<usize>>> {
    let mut found = Vec::new();
    in_blocks(rope, cancel, |block, offset| {
        query.find(block, |m| found.push(offset + m.start..offset + m.end));
    })?;
    Some(found)
}

/// Finds what to put in place of every match. The matches are the same as
/// those of `find_all`. Returns `None` if cancelled.
pub fn replace_all(
    rope: &Rope,
    query: &Query,
    template: &str,
    cancel: &AtomicBool,
) -> Option<Vec<Replacement>> {
    let mut found = Vec::new();
    in_blocks(rope, cancel, |block, offset| {
        query.replace(block, template, |(m, new)| {
            found.push((offset + m.start..offset + m.end, new));
        });
    })?;
    Some(found)
}

/// Passes on the text in pieces that end at line ends, with their positions.
fn in_blocks(rope: &Rope, cancel: &AtomicBool, mut search: impl FnMut(&[u8], usize)) -> Option<()> {
    let mut block: Vec<u8> = Vec::with_capacity(BLOCK + (1 << 16));
    let mut offset = 0;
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
    Some(())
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

    #[test]
    fn line_ends_match_whatever_their_kind() {
        assert_eq!(find("a;\r\nb;\nc;", ";$", true, true, false).len(), 3);
        assert_eq!(find("a\r\nb", "^b", true, true, false), vec![3..4; 1]);
    }

    fn replaced(text: &str, pattern: &str, regex: bool, template: &str) -> String {
        let query = Query::new(pattern, regex, true, false).unwrap();
        let rope = Rope::from_str(text);
        let never = AtomicBool::new(false);
        let edits = replace_all(&rope, &query, template, &never).unwrap();
        let found: Vec<_> = edits.iter().map(|e| e.0.clone()).collect();
        assert_eq!(found, find_all(&rope, &query, &never).unwrap());
        let mut text = text.to_owned();
        for (range, new) in edits.into_iter().rev() {
            text.replace_range(range, &new);
        }
        text
    }

    #[test]
    fn replacements_can_use_groups() {
        let text = "let a = 1;\nlet bé = 2;\n";
        let swapped = replaced(text, r"let (\w+) = (?<value>\d)", true, "$value: ${1}!$$");
        assert_eq!(swapped, "1: a!$;\n2: bé!$;\n");
        // Only regular expressions have groups.
        assert_eq!(replaced("a.b", ".", false, "$1"), "a$1b");
        assert_eq!(replaced("aaa", "a", false, ""), "");
        assert_eq!(replaced("ab\nab", "^a|b$", true, "x"), "xx\nxx");
        let long = "one two\n".repeat(200_000);
        let expected = "two one\n".repeat(200_000);
        assert!(replaced(&long, r"(\w+) (\w+)", true, "$2 $1") == expected);
    }
}
