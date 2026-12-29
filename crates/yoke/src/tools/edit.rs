//! What a model wants to change in a file. It is only worked out here, and
//! made elsewhere if the user agrees.

use std::ops::Range;
use std::path::PathBuf;

use yoke_core::{Format, Rope};

/// Larger files are not changed.
const LARGEST: usize = 10_000_000;

/// The places that are named if there are several.
const PLACES: usize = 10;

/// Lines that are shown before and after a change.
const AROUND: usize = 2;

/// A replacement in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The real one.
    pub path: PathBuf,
    /// Where it is for the user.
    pub name: String,
    /// The first line that differs, from 1.
    pub line: usize,
    /// The lines that differ and some around them. Each starts with `-`, `+`
    /// or a space, and is not safe to show as it is.
    pub shown: Vec<String>,
    /// The whole file afterwards.
    pub text: Rope,
}

/// A text with LF alone at the end of each line.
struct Flat {
    text: String,
    /// Where a CR was left out: before the LF at these places.
    cut: Vec<usize>,
}

impl Flat {
    fn new(rope: &Rope) -> Self {
        let whole = rope.to_string();
        let mut parts = whole.split("\r\n");
        let mut text = parts.next().unwrap_or_default().to_owned();
        let mut cut = Vec::new();
        for part in parts {
            cut.push(text.len());
            text.push('\n');
            text += part;
        }
        Self { text, cut }
    }

    /// A place in the original, in bytes.
    fn original(&self, at: usize) -> usize {
        at + self.cut.partition_point(|cut| *cut < at)
    }

    fn line(&self, at: usize) -> usize {
        self.text[..at].matches('\n').count() + 1
    }

    /// Everywhere that a text is, also where that overlaps.
    fn places(&self, text: &str) -> Vec<usize> {
        let mut places = Vec::new();
        let mut from = 0;
        let step = text.chars().next().map_or(1, char::len_utf8);
        while let Some(found) = self.text[from..].find(text) {
            places.push(from + found);
            from += found + step;
        }
        places
    }
}

/// Works out the replacement of `old`, which must be there exactly once.
/// Returns what to tell the model if it is not.
pub fn replace(
    rope: &Rope,
    (path, name): (PathBuf, &str),
    old: &str,
    new: &str,
) -> Result<Change, String> {
    if rope.len_bytes() > LARGEST {
        return Err(format!("{name} is too large to be changed"));
    }
    let (old, new) = (old.replace("\r\n", "\n"), new.replace("\r\n", "\n"));
    if old == new {
        return Err("old_text and new_text are the same".into());
    }
    let flat = Flat::new(rope);
    let places = flat.places(&old);
    let start = match places[..] {
        [] => {
            return Err(format!(
                "old_text is not in {name}. Read the file again, and copy the text exactly, \
                 without the line numbers"
            ));
        }
        [start] => start,
        _ => {
            let mut lines: Vec<_> = places.iter().map(|at| flat.line(*at).to_string()).collect();
            lines.dedup();
            let more = if lines.len() > PLACES { ", ..." } else { "" };
            lines.truncate(PLACES);
            return Err(format!(
                "old_text is in {name} {} times, at line {}{more}. Add the lines around it",
                places.len(),
                lines.join(", ")
            ));
        }
    };

    // What stays the same is not touched, so its line ends stay too.
    let before = same(old.chars(), new.chars());
    let after = same(old[before..].chars().rev(), new[before..].chars().rev());
    let changed = start + before..start + old.len() - after;
    let new = &new[before..new.len() - after];
    let (line, shown) = show(&flat.text, changed.clone(), new);

    let mut text = rope.clone();
    let place = |at| rope.byte_to_char(flat.original(at));
    let range = place(changed.start)..place(changed.end);
    text.remove(range.clone());
    let new = if Format::of(rope).crlf {
        new.replace('\n', "\r\n")
    } else {
        new.to_owned()
    };
    text.insert(range.start, &new);
    Ok(Change {
        path,
        name: name.to_owned(),
        line,
        shown,
        text,
    })
}

/// How many bytes are the same.
fn same(one: impl Iterator<Item = char>, other: impl Iterator<Item = char>) -> usize {
    let both = one.zip(other).take_while(|(a, b)| a == b);
    both.map(|(a, _)| a.len_utf8()).sum()
}

/// The first line that differs, and the lines to show.
fn show(text: &str, changed: Range<usize>, new: &str) -> (usize, Vec<String>) {
    let start = text[..changed.start].rfind('\n').map_or(0, |at| at + 1);
    let end = text[changed.end..].find('\n');
    let end = end.map_or(text.len(), |at| changed.end + at);
    let after = [&text[start..changed.start], new, &text[changed.end..end]].concat();
    let old: Vec<_> = text[start..end].split('\n').collect();
    let new: Vec<_> = after.split('\n').collect();
    let alike = |pairs: &mut dyn Iterator<Item = (&&str, &&str)>| {
        pairs.take_while(|(one, other)| one == other).count()
    };
    let head = alike(&mut old.iter().zip(&new));
    let tail = alike(&mut old[head..].iter().rev().zip(new[head..].iter().rev()));

    let mut before: Vec<_> = text[..start].split('\n').collect();
    // What follows the last line end is the line that was changed.
    before.pop();
    let line = before.len() + head + 1;
    before.extend(&old[..head]);
    let rest = text[end..].split('\n').skip(1);
    let below = old[old.len() - tail..].iter().copied().chain(rest);
    let mut below: Vec<_> = below.take(AROUND + 1).collect();
    if below.len() > AROUND {
        below.pop();
    } else if below.last() == Some(&"") {
        // There is no line after the last line end.
        below.pop();
    }
    let around = |line: &&str| format!("  {line}");
    let mut shown: Vec<_> = before[before.len().saturating_sub(AROUND)..]
        .iter()
        .map(around)
        .collect();
    let marked = |mark: char| move |line: &&str| format!("{mark} {}", visible(line));
    shown.extend(old[head..old.len() - tail].iter().map(marked('-')));
    shown.extend(new[head..new.len() - tail].iter().map(marked('+')));
    shown.extend(below.iter().map(around));
    (line, shown)
}

/// Shows tabs, and spaces at the end.
fn visible(line: &str) -> String {
    let text = line.trim_end_matches(' ');
    text.replace('\t', "→") + &"·".repeat(line.len() - text.len())
}
