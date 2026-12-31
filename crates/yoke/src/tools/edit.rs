//! What a model wants to change in a file. It is only worked out here, and
//! made elsewhere if the user agrees.

use std::ops::Range;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use yoke_core::{Format, Rope, with_line_ends};
use yoke_workspace::Fingerprint;

/// Larger files are not changed.
const LARGEST: usize = 10_000_000;

/// The places that are named if there are several.
const PLACES: usize = 10;

/// Lines that are shown before and after a change.
const AROUND: usize = 2;

/// The text that a change was worked out for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// There is no file yet.
    New,
    Open {
        id: u64,
        version: u64,
    },
    Disk(Fingerprint),
    /// Only which file it is, by its disk and number, for one that is moved.
    Item(u64, u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A piece of a file. Also all of one that the same step creates.
    Edit,
    Create,
    /// The whole text of a file.
    Replace,
    /// To the trash.
    Delete,
    /// To `Change::to`.
    Move,
}

/// A replacement in a file, a new one, or one that goes elsewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub kind: Kind,
    /// The highest of the folders that are created with it, for the user.
    pub folder: Option<String>,
    /// The real one.
    pub path: PathBuf,
    /// Where a file is moved, and what that is for the user.
    pub to: Option<(PathBuf, String)>,
    /// The text before the first change of its step.
    pub seen: Seen,
    /// Where it is for the user.
    pub name: String,
    /// The first line that differs, from 1.
    pub line: usize,
    /// The lines that differ and some around them. Each starts with `-`, `+`
    /// or a space, and is not safe to show as it is.
    pub shown: Vec<String>,
    /// What is replaced, in characters, after the earlier changes of its step.
    pub place: Range<usize>,
    pub new: String,
    /// The whole file afterwards. Empty for one that goes elsewhere.
    pub text: Rope,
}

impl Change {
    /// Where a file is moved, for the user.
    pub fn destination(&self) -> &str {
        self.to.as_ref().map_or("", |(_, name)| name)
    }
}

/// A text with LF alone at the end of each line.
struct Flat {
    text: String,
    /// Where a CR was left out: before the LF at these places.
    cut: Vec<usize>,
}

impl Flat {
    fn new(rope: &Rope, name: &str) -> Result<Self, String> {
        is_small(rope, name)?;
        let whole = rope.to_string();
        let mut parts = whole.split("\r\n");
        let mut text = parts.next().unwrap_or_default().to_owned();
        let mut cut = Vec::new();
        for part in parts {
            cut.push(text.len());
            text.push('\n');
            text += part;
        }
        Ok(Self { text, cut })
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

/// The error is for the model.
pub fn is_small(rope: &Rope, name: &str) -> Result<(), String> {
    if rope.len_bytes() > LARGEST {
        return Err(format!("{name} is too large to be changed"));
    }
    Ok(())
}

/// Works out the replacement of `old`, which must be there exactly once.
/// Returns what to tell the model if it is not.
pub fn replace(
    (rope, seen): (&Rope, Seen),
    (path, name): (PathBuf, &str),
    old: &str,
    new: &str,
) -> Result<Change, String> {
    let flat = Flat::new(rope, name)?;
    let (old, new) = (with_line_ends(old, false), with_line_ends(new, false));
    if old == new {
        return Err("old_text and new_text are the same".into());
    }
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
    let new = with_line_ends(new, Format::of(rope).crlf);
    text.insert(range.start, &new);
    Ok(Change {
        kind: Kind::Edit,
        folder: None,
        path,
        to: None,
        seen,
        place: range,
        new,
        name: name.to_owned(),
        line,
        shown,
        text,
    })
}

/// A new file. The text has LF alone at the end of each line.
pub fn create((path, name): (PathBuf, &str), text: &str, folder: Option<String>) -> Change {
    let shown = all_of(text, '+');
    Change {
        kind: Kind::Create,
        folder,
        path,
        to: None,
        seen: Seen::New,
        name: name.to_owned(),
        line: 1,
        shown,
        place: 0..0,
        new: text.to_owned(),
        text: Rope::from_str(text),
    }
}

/// Adds all of a text to the end of a file, on a line of its own. It gets the
/// line ends of the file, if that has any text.
pub fn append(
    (rope, seen): (&Rope, Seen),
    (path, name): (PathBuf, &str),
    (added, from): (&Rope, &str),
) -> Result<Change, String> {
    let old = Flat::new(rope, name)?.text;
    let added_text = Flat::new(added, from)?.text;
    let format = Format::of(if old.is_empty() { added } else { rope });
    let lines: Vec<_> = old.lines().collect();
    let around = &lines[lines.len().saturating_sub(AROUND)..];
    let mut shown: Vec<_> = around.iter().map(|line| marked(' ', line)).collect();
    shown.extend(all_of(&added_text, '+'));
    let ends = old.is_empty() || old.ends_with('\n');
    let new = if ends { "" } else { "\n" }.to_owned() + &added_text;
    let new = with_line_ends(&new, format.crlf);
    let end = rope.len_chars();
    let mut text = rope.clone();
    text.insert(end, &new);
    is_small(&text, &format!("{name} with {from}"))?;
    Ok(Change {
        kind: Kind::Edit,
        folder: None,
        path,
        to: None,
        seen,
        name: name.to_owned(),
        line: lines.len() + 1,
        shown,
        place: end..end,
        new,
        text,
    })
}

/// All lines of a text, with their marks.
fn all_of(text: &str, mark: char) -> Vec<String> {
    let mut shown: Vec<_> = text.lines().map(|l| marked(mark, l)).collect();
    if shown.is_empty() {
        shown.push("(empty)".into());
    }
    shown
}

/// A file that goes to the trash.
pub fn delete(
    (rope, seen): (&Rope, Seen),
    (path, name): (PathBuf, &str),
) -> Result<Change, String> {
    let shown = all_of(&Flat::new(rope, name)?.text, '-');
    Ok(Change {
        kind: Kind::Delete,
        folder: None,
        path,
        to: None,
        seen,
        name: name.to_owned(),
        line: 1,
        shown,
        place: 0..0,
        new: String::new(),
        text: Rope::new(),
    })
}

/// A file that gets another place or name.
pub fn relocate(
    (path, name): (PathBuf, &str),
    to: (PathBuf, String),
    folder: Option<String>,
    (disk, number): (u64, u64),
) -> Change {
    Change {
        kind: Kind::Move,
        folder,
        path,
        to: Some(to),
        seen: Seen::Item(disk, number),
        name: name.to_owned(),
        line: 1,
        shown: Vec::new(),
        place: 0..0,
        new: String::new(),
        text: Rope::new(),
    }
}

/// Which file is at a place, by its disk and number. None if it is anything
/// else than a file, also a link to one.
pub fn item(path: &Path) -> Option<(u64, u64)> {
    let meta = path.symlink_metadata().ok()?;
    meta.is_file().then(|| (meta.dev(), meta.ino()))
}

/// A new text for a file. It gets the line ends of the old one.
pub fn replace_all(
    (rope, seen): (&Rope, Seen),
    (path, name): (PathBuf, &str),
    new: &str,
) -> Result<Change, String> {
    let old = Flat::new(rope, name)?.text;
    if old == new {
        return Err(format!("{name} has this text already"));
    }
    let (line, mut shown) = differences(&old, new);
    if !old.is_empty() && !new.is_empty() && old.ends_with('\n') != new.ends_with('\n') {
        let now = if new.ends_with('\n') { "a" } else { "no" };
        shown.push(format!("[the last line has {now} line end now]"));
    }
    let new = with_line_ends(new, Format::of(rope).crlf);
    Ok(Change {
        kind: Kind::Replace,
        folder: None,
        path,
        to: None,
        seen,
        name: name.to_owned(),
        line,
        shown,
        place: 0..rope.len_chars(),
        text: Rope::from_str(&new),
        new,
    })
}

/// Beyond this many pairs of lines, everything between the first and the last
/// difference is shown as replaced.
const PAIRS: usize = 4_000_000;

/// The first line that differs, and every line that goes or comes, with some
/// around them.
fn differences(old: &str, new: &str) -> (usize, Vec<String>) {
    let (old, new): (Vec<_>, Vec<_>) = (old.lines().collect(), new.lines().collect());
    let alike = |a: &[&str], b: &[&str]| a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let head = alike(&old, &new);
    let (a, b) = (&old[head..], &new[head..]);
    let tail = a.iter().rev().zip(b.iter().rev());
    let tail = tail.take_while(|(a, b)| a == b).count();
    let (a, b) = (&a[..a.len() - tail], &b[..b.len() - tail]);

    // All lines with their marks, and their numbers in the old text.
    let mut all: Vec<(char, &str, usize)> = Vec::new();
    all.extend((0..head).map(|i| (' ', old[i], i + 1)));
    let (mut i, mut j) = (0, 0);
    if a.len().saturating_mul(b.len()) <= PAIRS {
        // How many lines the rests from i and j on have in common, at most.
        let width = b.len() + 1;
        let mut common = vec![0_u32; (a.len() + 1) * width];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                common[i * width + j] = if a[i] == b[j] {
                    common[(i + 1) * width + j + 1] + 1
                } else {
                    common[(i + 1) * width + j].max(common[i * width + j + 1])
                };
            }
        }
        while i < a.len() && j < b.len() {
            if a[i] == b[j] {
                all.push((' ', a[i], head + i + 1));
                (i, j) = (i + 1, j + 1);
            } else if common[(i + 1) * width + j] >= common[i * width + j + 1] {
                all.push(('-', a[i], head + i + 1));
                i += 1;
            } else {
                all.push(('+', b[j], head + i + 1));
                j += 1;
            }
        }
    }
    all.extend((i..a.len()).map(|i| ('-', a[i], head + i + 1)));
    all.extend(b[j..].iter().map(|line| ('+', *line, head + a.len() + 1)));
    let below = old.len() - tail;
    all.extend((below..old.len()).map(|i| (' ', old[i], i + 1)));

    let mut near = vec![false; all.len()];
    for at in (0..all.len()).filter(|at| all[*at].0 != ' ') {
        let end = (at + AROUND + 1).min(all.len());
        near[at.saturating_sub(AROUND)..end].fill(true);
    }
    let mut shown = Vec::new();
    for (at, (mark, line, number)) in all.iter().enumerate().filter(|(at, _)| near[*at]) {
        if at > 0 && !near[at - 1] && !shown.is_empty() {
            shown.push(format!("[line {number}]"));
        }
        shown.push(marked(*mark, line));
    }
    (head + 1, shown)
}

/// The changes of a step to one file as replacements in the text before them,
/// in order. None if one is in what another has put there.
pub fn together(changes: &[&Change]) -> Option<Vec<(Range<usize>, String)>> {
    // Where each is now, where it was, and its text.
    let mut all: Vec<(Range<usize>, Range<usize>, &str)> = Vec::new();
    for change in changes {
        let Range { start, end } = change.place;
        let before = all.iter().take_while(|(now, ..)| now.end <= start).count();
        if all.get(before).is_some_and(|(now, ..)| now.start < end) {
            return None;
        }
        // What the ones before it have added or taken away.
        let was = |at: usize| match all[..before].last() {
            Some((now, was, _)) => was.end + (at - now.end),
            None => at,
        };
        let was = was(start)..was(end);
        let added = start + change.new.chars().count();
        for (now, ..) in &mut all[before..] {
            *now = now.start - end + added..now.end - end + added;
        }
        all.insert(before, (start..added, was, &change.new));
    }
    let edits = all.into_iter().map(|(_, was, new)| (was, new.to_owned()));
    Some(edits.collect())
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
    let around = |line: &&str| marked(' ', line);
    let mut shown: Vec<_> = before[before.len().saturating_sub(AROUND)..]
        .iter()
        .map(around)
        .collect();
    let gone = old[head..old.len() - tail].iter();
    shown.extend(gone.map(|line| marked('-', line)));
    let come = new[head..new.len() - tail].iter();
    shown.extend(come.map(|line| marked('+', line)));
    shown.extend(below.iter().map(around));
    (line, shown)
}

/// A line that goes (`-`), comes (`+`) or stays (a space).
pub fn marked(mark: char, line: &str) -> String {
    match mark {
        ' ' => format!("  {line}"),
        _ => format!("{mark} {}", visible(line)),
    }
}

/// Shows tabs, and spaces at the end.
fn visible(line: &str) -> String {
    let text = line.trim_end_matches(' ');
    text.replace('\t', "→") + &"·".repeat(line.len() - text.len())
}
