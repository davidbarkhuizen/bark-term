//! Finding and replacing in the current document.

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use yoke_core::{NextMatch, Query, Rope, Selection, find_all, replace_all};
use yoke_project::{CHANGED, NOT_UTF8};
use yoke_tui::Field;

use super::{App, Message, Wait};
use crate::command::Command;
use crate::disk::Id;
use crate::prompt::{FindBar, Prompt};

/// Beyond this many, replacements are made as a single change.
const MANY: usize = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub case: bool,
    pub word: bool,
    pub regex: bool,
}

/// Everything that decides what a search finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    id: Id,
    version: u64,
    pattern: String,
    options: Options,
}

/// Where to go once the matches are known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    /// The first match at or after a position.
    From(usize),
    Next,
    Previous,
}

#[derive(Default)]
pub struct Find {
    pub options: Options,
    pub pattern: String,
    pub template: String,
    error: Option<String>,
    found: Option<(Key, Vec<Range<usize>>)>,
    searching: Option<Key>,
    cancel: Arc<AtomicBool>,
    /// Only for the document it was asked in.
    then: Option<(Id, Then)>,
}

impl Find {
    pub fn query(&self) -> Result<Query, String> {
        let Options { case, word, regex } = self.options;
        Query::new(&self.pattern, regex, case, word).map_err(|error| {
            // The last line says what is wrong. The others draw it.
            let error = error.to_string();
            let last = error.lines().last().unwrap_or_default();
            last.trim_start_matches("error: ").to_owned()
        })
    }
}

impl App {
    fn find_key(&self) -> Key {
        let document = &self.documents[self.current];
        Key {
            id: document.id,
            version: document.buffer.version(),
            pattern: self.find.pattern.clone(),
            options: self.find.options,
        }
    }

    /// The matches in the current text, if they are known.
    fn matches(&self) -> Option<&[Range<usize>]> {
        let (key, ranges) = self.find.found.as_ref()?;
        (*key == self.find_key()).then_some(ranges)
    }

    /// The matches to mark on screen.
    pub(super) fn marked(&self) -> Vec<Range<usize>> {
        let Some(Prompt::Find(FindBar {
            in_project: false, ..
        })) = self.prompt
        else {
            return Vec::new();
        };
        let document = &self.documents[self.current];
        let visible = document.view.visible_bytes(&document.buffer);
        let all = self.matches().unwrap_or_default();
        let from = all.partition_point(|m| m.end <= visible.start);
        let to = all.partition_point(|m| m.start < visible.end);
        all[from..to.max(from)].to_vec()
    }

    /// What the find bar says about the search.
    pub(super) fn find_summary(&self) -> String {
        let mut summary = String::new();
        let options = self.find.options;
        for (name, on) in [
            ("case", options.case),
            ("word", options.word),
            ("regex", options.regex),
        ] {
            summary += &if on {
                format!("[{name}] ")
            } else {
                format!(" {name}  ")
            };
        }
        if let Some(error) = &self.find.error {
            return summary + error;
        }
        let in_project = matches!(&self.prompt, Some(Prompt::Find(bar)) if bar.in_project);
        if in_project || self.find.pattern.is_empty() {
            return summary;
        }
        let Some(all) = self.matches() else {
            return summary + "searching";
        };
        let selected = self.primary_bytes();
        match all.binary_search_by_key(&(selected.start, selected.end), |m| (m.start, m.end)) {
            Ok(index) => summary + &format!("{} of {}", index + 1, all.len()),
            Err(_) => summary + &format!("{} found", all.len()),
        }
    }

    fn primary_bytes(&self) -> Range<usize> {
        let buffer = &self.documents[self.current].buffer;
        let range = buffer.primary().range();
        buffer.rope().char_to_byte(range.start)..buffer.rope().char_to_byte(range.end)
    }

    /// Whether the last pattern matches exactly what is selected.
    fn is_match_selected(&self) -> bool {
        let selected = self.primary_bytes();
        let rope = self.documents[self.current].buffer.rope();
        let line = rope.byte_to_line(selected.start);
        let start = rope.line_to_byte(line);
        let text: Vec<u8> = rope.line(line).bytes().collect();
        let mut same = false;
        if !self.find.pattern.is_empty()
            && let Ok(query) = self.find.query()
        {
            query.find(&text, |m| {
                same |= (start + m.start..start + m.end) == selected
            });
        }
        same
    }

    // ---- the bar ----

    pub(super) fn open_find(&mut self, replace: bool, in_project: bool) {
        let document = &self.documents[self.current];
        let range = document.buffer.primary().range();
        let rope = document.buffer.rope();
        let one_line = rope.char_to_line(range.start) == rope.char_to_line(range.end);
        // Keep the pattern if it is what found the selected text.
        if !range.is_empty() && one_line && !self.is_match_selected() {
            self.find.pattern = rope.slice(range.clone()).to_string();
            if self.find.options.regex {
                self.find.pattern = escape(&self.find.pattern);
            }
        }
        let label = if in_project {
            "Find in project"
        } else {
            "Find"
        };
        let mut pattern = Field::new(label, &self.find.pattern);
        // Typing replaces what is there.
        pattern.buffer.select_all();
        let replacement = replace.then(|| Field::new("Replace with", &self.find.template));
        self.prompt = Some(Prompt::Find(FindBar {
            pattern,
            replacement,
            second: false,
            in_project,
            origin: range.start,
        }));
        self.pattern_changed();
    }

    /// The pattern or an option is different now.
    pub(super) fn pattern_changed(&mut self) {
        let Some(Prompt::Find(bar)) = &self.prompt else {
            return;
        };
        self.find.pattern = bar.pattern.text();
        if let Some(field) = &bar.replacement {
            self.find.template = field.text();
        }
        if bar.in_project {
            self.find.error = None;
            if !self.find.pattern.is_empty() {
                self.find.error = self.find.query().err();
            }
        } else {
            let origin = bar.origin;
            self.search(Some(Then::From(origin)));
        }
    }

    pub(super) fn toggle_option(&mut self, command: Command) {
        let options = &mut self.find.options;
        let (name, on) = match command {
            Command::ToggleCase => ("match case", &mut options.case),
            Command::ToggleWord => ("whole word", &mut options.word),
            _ => ("regular expression", &mut options.regex),
        };
        *on = !*on;
        let on = *on;
        if matches!(self.prompt, Some(Prompt::Find(_))) {
            self.pattern_changed();
        } else {
            self.notice = format!("find: {name} {}", if on { "on" } else { "off" });
        }
    }

    /// Enter was pressed in the bar.
    pub(super) fn accept_find(&mut self) {
        let Some(Prompt::Find(bar)) = &self.prompt else {
            return;
        };
        if bar.in_project {
            self.start_project_search();
        } else if bar.second {
            self.replace_one();
        } else {
            self.find_next(false);
        }
    }

    // ---- searching ----

    pub(super) fn find_next(&mut self, back: bool) {
        if self.find.pattern.is_empty() {
            self.notice = "nothing to find yet".into();
            return;
        }
        self.search(Some(if back { Then::Previous } else { Then::Next }));
    }

    fn search(&mut self, then: Option<Then>) {
        self.find.error = None;
        if self.find.pattern.is_empty() {
            self.find.found = None;
            return;
        }
        if let Some(then) = then {
            self.find.then = Some((self.documents[self.current].id, then));
        }
        if self.matches().is_some() {
            self.go_to_match();
            return;
        }
        let key = self.find_key();
        if self.find.searching.as_ref() == Some(&key) {
            return;
        }
        let query = match self.find.query() {
            Ok(query) => query,
            Err(error) => {
                if self.prompt.is_none() {
                    self.notice.clone_from(&error);
                }
                self.find.error = Some(error);
                self.find.then = None;
                return;
            }
        };
        self.find.cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.find.cancel = Arc::clone(&cancel);
        self.find.searching = Some(key.clone());
        let rope = self.documents[self.current].buffer.rope().clone();
        let sender = self.sender.clone();
        thread::spawn(move || {
            if let Some(found) = find_all(&rope, &query, &cancel) {
                let _ = sender.send(Message::Found(key, found));
            }
        });
    }

    pub(super) fn found(&mut self, key: Key, ranges: Vec<Range<usize>>) {
        if self.find.searching.as_ref() != Some(&key) {
            return;
        }
        self.find.searching = None;
        let current = key == self.find_key();
        self.find.found = Some((key, ranges));
        if current {
            self.go_to_match();
        } else if self.find.then.is_some() {
            // The text changed meanwhile.
            self.search(None);
        }
    }

    /// Keeps the marks right while the bar is open and the text changes.
    pub(super) fn refresh_matches(&mut self) {
        let open = matches!(&self.prompt, Some(Prompt::Find(bar)) if !bar.in_project);
        if open && self.find.error.is_none() && self.matches().is_none() {
            self.search(None);
        }
    }

    fn go_to_match(&mut self) {
        let Some((id, then)) = self.find.then.take() else {
            return;
        };
        if id != self.documents[self.current].id {
            return;
        }
        let selected = self.primary_bytes();
        let rope = self.documents[self.current].buffer.rope();
        let all = self.matches().unwrap_or_default();
        let index = match then {
            Then::From(origin) => {
                let origin = rope.char_to_byte(origin.min(rope.len_chars()));
                all.partition_point(|m| m.start < origin)
            }
            Then::Next => {
                // From a match, go to the one after it.
                let from = selected.end;
                all.partition_point(|m| m.start < from)
            }
            Then::Previous => {
                let before = all.partition_point(|m| m.start < selected.start);
                before.checked_sub(1).unwrap_or(all.len())
            }
        };
        // Past the end, start again from the other side.
        let wrapped = match then {
            Then::Previous => all.last(),
            _ => all.first(),
        };
        let Some(found) = all.get(index).or(wrapped).cloned() else {
            if self.prompt.is_none() {
                self.notice = "not found".into();
            }
            return;
        };
        if index >= all.len() && !matches!(then, Then::From(_)) {
            self.notice = "continued from the other end".into();
        }
        let selection = Selection {
            anchor: rope.byte_to_char(found.start),
            head: rope.byte_to_char(found.end),
        };
        let document = self.document();
        document.buffer.set_selections(vec![selection]);
        document.follow = true;
    }

    /// Selects the word at the cursor, or adds the next match of the selection.
    pub(super) fn select_next(&mut self) {
        let document = self.document();
        let id = document.id;
        let Some(search) = document.buffer.select_word_or_search() else {
            return;
        };
        self.wait = Some(Wait::NextMatch);
        let sender = self.sender.clone();
        thread::spawn(move || {
            let found = search.find();
            let _ = sender.send(Message::NextMatch(id, search, found));
        });
    }

    pub(super) fn next_match_found(
        &mut self,
        id: Id,
        search: &NextMatch,
        found: Option<Selection>,
    ) {
        self.wait = None;
        if let Some(index) = self.index(id)
            && let Some(found) = found
        {
            let document = &mut self.documents[index];
            document.buffer.add_match(search, found);
            document.follow = true;
        }
    }

    // ---- replacing ----

    /// Replaces the selected match, if there is one, and goes to the next.
    fn replace_one(&mut self) {
        let selected = self.primary_bytes();
        let all = self.matches().unwrap_or_default();
        let is_match =
            all.binary_search_by_key(&(selected.start, selected.end), |m| (m.start, m.end));
        if is_match.is_ok()
            && let Ok(query) = self.find.query()
        {
            if !self.may_edit() {
                return;
            }
            let template = self.find.template.clone();
            let buffer = &mut self.document().buffer;
            let rope = buffer.rope();
            let line = rope.byte_to_line(selected.start);
            let start = rope.line_to_byte(line);
            let text: Vec<u8> = rope.line(line).bytes().collect();
            let mut new = None;
            query.replace(&text, &template, |(range, text)| {
                if start + range.start == selected.start {
                    new = Some(text);
                }
            });
            if let Some(new) = new {
                let range = buffer.primary().range();
                let end = range.start + new.chars().count();
                buffer.replace(vec![(range, new)]);
                buffer.set_selections(vec![Selection::at(end)]);
            }
        }
        self.search(Some(Then::Next));
    }

    pub(super) fn replace_all_in_document(&mut self) {
        let Some(Prompt::Find(FindBar {
            replacement: Some(_),
            in_project: false,
            ..
        })) = &self.prompt
        else {
            self.notice = "open Replace or Replace in Project first".into();
            return;
        };
        if self.find.pattern.is_empty() || !self.may_edit() {
            return;
        }
        let Ok(query) = self.find.query() else { return };
        let template = self.find.template.clone();
        let current = self.current;
        self.compute_edits(current, Arc::new(query), template, Vec::new(), None);
    }

    /// Works out replacements in the background. `project` is the number of
    /// the project search that they belong to.
    pub(super) fn compute_edits(
        &self,
        index: usize,
        query: Arc<Query>,
        template: String,
        excluded: Vec<usize>,
        project: Option<u64>,
    ) {
        let document = &self.documents[index];
        let (id, version) = (document.id, document.buffer.version());
        let rope = document.buffer.rope().clone();
        let sender = self.sender.clone();
        thread::spawn(move || {
            let (edits, count) = edits(&rope, &query, &template, &excluded);
            let _ = sender.send(Message::Edits(Edits {
                id,
                version,
                edits,
                count,
                project,
            }));
        });
    }

    /// Finds a document as it was when it was searched, or says why its text
    /// cannot be replaced.
    pub(super) fn replaceable(&self, id: Id, version: u64) -> Result<usize, &'static str> {
        let index = self.index(id).ok_or("closed since the search")?;
        let document = &self.documents[index];
        if document.lossy {
            return Err(NOT_UTF8);
        }
        if document.buffer.version() != version {
            return Err(CHANGED);
        }
        Ok(index)
    }

    /// Applies replacements, as one undo step. Returns why not, if so.
    pub(super) fn apply_edits(&mut self, edits: Edits) -> Result<usize, &'static str> {
        let index = self.replaceable(edits.id, edits.version)?;
        let document = &mut self.documents[index];
        document.buffer.end_step();
        document.buffer.replace(edits.edits);
        Ok(edits.count)
    }
}

impl Edits {
    pub fn id(&self) -> Id {
        self.id
    }
}

pub struct Edits {
    id: Id,
    version: u64,
    /// By character position.
    edits: Vec<(Range<usize>, String)>,
    count: usize,
    pub project: Option<u64>,
}

type CharEdits = Vec<(Range<usize>, String)>;

fn edits(rope: &Rope, query: &Query, template: &str, excluded: &[usize]) -> (CharEdits, usize) {
    let all = replace_all(rope, query, template, &AtomicBool::new(false)).unwrap_or_default();
    let mut all: Vec<_> = all
        .into_iter()
        .enumerate()
        .filter(|(number, _)| excluded.binary_search(number).is_err())
        .map(|(_, edit)| edit)
        .collect();
    let count = all.len();
    if count > MANY {
        // One large change is much faster to apply than many small ones.
        let span = all[0].0.start..all[count - 1].0.end;
        let mut text = String::new();
        let mut at = span.start;
        for (range, new) in &all {
            for chunk in rope.byte_slice(at..range.start).chunks() {
                text.push_str(chunk);
            }
            text.push_str(new);
            at = range.end;
        }
        all = vec![(span, text)];
    }
    let chars = |r: Range<usize>| rope.byte_to_char(r.start)..rope.byte_to_char(r.end);
    let all = all.into_iter().map(|(range, new)| (chars(range), new));
    (all.collect(), count)
}

/// Makes text match itself in a regular expression.
fn escape(text: &str) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        if r"\.+*?()|[]{}^$#&-~".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}
