//! Searching and replacing in the whole project, and its results panel.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use bark_term_core::{Query, Selection};
use bark_term_project::{FileMatches, LineMatch, OpenText, Replace, Report, Search, SearchEvent};

use super::find::Edits;
use super::{App, Focus, Message};
use crate::command::{Command, Movement};
use crate::disk::Job;
use crate::prompt::{Action, Prompt};

pub struct Results {
    pub number: u64,
    pub folder: PathBuf,
    pub pattern: String,
    query: Arc<Query>,
    pub template: Option<String>,
    pub files: Vec<FileResult>,
    pub finished: bool,
    cut_short: bool,
    pub incomplete: Vec<(PathBuf, String)>,
    searched: usize,
    pub chosen: usize,
    pub top: usize,
    /// Rows on screen, for moving by a page.
    pub height: usize,
    cancel: Arc<AtomicBool>,
    /// What replacing did, once it is over.
    pub outcome: Option<Vec<String>>,
    report: Report,
    /// Answers still to come.
    waiting: usize,
}

pub struct FileResult {
    pub found: FileMatches,
    pub excluded: BTreeSet<usize>,
}

/// One row of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    File(usize),
    Match(usize, usize),
}

/// A place to go to once its file is open.
pub struct Destination {
    pub path: PathBuf,
    line: usize,
    range: std::ops::Range<usize>,
}

impl Results {
    pub fn rows(&self) -> usize {
        match &self.outcome {
            Some(lines) => lines.len(),
            None => self.files.iter().map(|f| f.found.matches.len() + 1).sum(),
        }
    }

    pub fn row(&self, mut number: usize) -> Option<Row> {
        for (index, file) in self.files.iter().enumerate() {
            match number.checked_sub(1) {
                None => return Some(Row::File(index)),
                Some(m) if m < file.found.matches.len() => return Some(Row::Match(index, m)),
                Some(rest) => number = rest - file.found.matches.len(),
            }
        }
        None
    }

    pub fn matches(&self) -> usize {
        self.files.iter().map(|f| f.found.matches.len()).sum()
    }

    /// Matches that are not left out, and the files they are in.
    fn included(&self) -> (usize, usize) {
        let counts = self.files.iter();
        let counts = counts.map(|f| f.found.matches.len() - f.excluded.len());
        let counts: Vec<_> = counts.filter(|&count| count > 0).collect();
        (counts.iter().sum(), counts.len())
    }

    pub fn title(&self) -> String {
        if self.outcome.is_some() {
            return " Replaced in project".into();
        }
        let mut title = format!(
            " \"{}\": {} in {}",
            bark_term_tui::printable(&self.pattern),
            count(self.matches(), "match", "matches"),
            count(self.files.len(), "file", "files")
        );
        title += if !self.finished {
            ", searching"
        } else if self.cut_short {
            ", stopped early"
        } else {
            ""
        };
        if self.finished {
            title += &format!(" ({} searched)", self.searched);
        }
        if !self.incomplete.is_empty() {
            let files = count(self.incomplete.len(), "file", "files");
            title += &format!(". May be incomplete: {files}");
        }
        title
    }
}

pub fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

impl App {
    pub(super) fn start_project_search(&mut self) {
        let Some(Prompt::Find(bar)) = &self.prompt else {
            return;
        };
        let replace = bar.replacement.is_some();
        let Some(folder) = self.tree.as_ref().map(|tree| tree.root.clone()) else {
            self.notice = "open a folder first".into();
            return;
        };
        if self.find.pattern.is_empty() {
            return;
        }
        if self.is_replacing() {
            return;
        }
        // The bar shows what is wrong with an invalid pattern.
        let Ok(query) = self.find.query() else { return };
        self.stop_search();
        self.last_id += 1;
        let number = self.last_id;
        let query = Arc::new(query);
        let cancel = Arc::new(AtomicBool::new(false));
        let template = replace.then(|| self.find.template.clone());
        self.results = Some(Results {
            number,
            folder: folder.clone(),
            pattern: self.find.pattern.clone(),
            query: Arc::clone(&query),
            template: template.clone(),
            files: Vec::new(),
            finished: false,
            cut_short: false,
            incomplete: Vec::new(),
            searched: 0,
            chosen: 0,
            top: 0,
            height: 1,
            cancel: Arc::clone(&cancel),
            outcome: None,
            report: Report::default(),
            waiting: 0,
        });
        self.prompt = None;
        self.focus = Focus::Results;
        let open: HashMap<PathBuf, OpenText> = self
            .documents
            .iter()
            .filter_map(|d| {
                let text = OpenText {
                    text: d.buffer.rope().clone(),
                    id: d.id,
                    version: d.buffer.version(),
                    lossy: d.lossy,
                };
                Some((d.path.clone()?, text))
            })
            .collect();
        let sender = std::sync::Mutex::new(self.sender.clone());
        thread::spawn(move || {
            let search = Search {
                folder: &folder,
                query: &query,
                template: template.as_deref(),
                open,
                cancel: &cancel,
            };
            search.run(|event| {
                if let Ok(sender) = sender.lock() {
                    let _ = sender.send(Message::Search(number, event));
                }
            });
        });
    }

    pub(super) fn stop_search(&mut self) {
        if let Some(results) = &mut self.results
            && !results.finished
        {
            results.cancel.store(true, Ordering::Relaxed);
            results.finished = true;
            results.cut_short = true;
        }
    }

    /// Whether files are being changed. Their report must not be lost.
    pub(super) fn is_replacing(&mut self) -> bool {
        let replacing = self.results.as_ref().is_some_and(|r| r.waiting > 0);
        if replacing {
            self.notice = "still replacing".into();
        }
        replacing
    }

    pub(super) fn close_results(&mut self) {
        if self.is_replacing() {
            return;
        }
        self.stop_search();
        self.results = None;
        if self.focus == Focus::Results {
            self.focus = Focus::Editor;
        }
    }

    pub(super) fn search_event(&mut self, number: u64, event: SearchEvent) {
        let Some(results) = &mut self.results else {
            return;
        };
        if results.number != number || results.finished {
            return;
        }
        match event {
            SearchEvent::File(found) => results.files.push(FileResult {
                found,
                excluded: BTreeSet::new(),
            }),
            SearchEvent::Finished {
                files,
                cut_short,
                incomplete,
            } => {
                results.finished = true;
                results.searched = files;
                results.cut_short = cut_short;
                results.incomplete = incomplete;
            }
        }
    }

    // ---- the panel ----

    /// Returns false if the key means nothing here.
    pub(super) fn results_key(&mut self, command: Command) -> bool {
        let Some(results) = &mut self.results else {
            return false;
        };
        let last = results.rows().saturating_sub(1);
        let page = results.height.saturating_sub(1).max(1);
        let chosen = results.chosen;
        let next = match command {
            Command::Move(Movement::Up) => chosen.saturating_sub(1),
            Command::Move(Movement::Down) => chosen + 1,
            Command::Move(Movement::PageUp) => chosen.saturating_sub(page),
            Command::Move(Movement::PageDown) => chosen + page,
            Command::Move(Movement::Step(motion)) => match motion {
                bark_term_core::Motion::LineStart | bark_term_core::Motion::FileStart => 0,
                bark_term_core::Motion::LineEnd | bark_term_core::Motion::FileEnd => last,
                _ => return true,
            },
            Command::Newline => {
                self.open_result();
                return true;
            }
            Command::ReplaceAll => {
                self.confirm_replace();
                return true;
            }
            Command::CloseTab => {
                self.close_results();
                return true;
            }
            _ => return false,
        };
        results.chosen = next.min(last);
        true
    }

    /// Leaves a match or a whole file out of a replacement, or puts it back.
    pub(super) fn toggle_result(&mut self) {
        let Some(results) = &mut self.results else {
            return;
        };
        if results.template.is_none() || results.outcome.is_some() {
            return;
        }
        match results.row(results.chosen) {
            Some(Row::File(index)) => {
                let file = &mut results.files[index];
                let all = file.found.matches.len();
                file.excluded = if file.excluded.len() == all {
                    BTreeSet::new()
                } else {
                    (0..all).collect()
                };
            }
            Some(Row::Match(index, m)) => {
                let excluded = &mut results.files[index].excluded;
                if !excluded.remove(&m) {
                    excluded.insert(m);
                }
            }
            None => {}
        }
    }

    pub(super) fn open_result(&mut self) {
        let Some(results) = &self.results else { return };
        if results.outcome.is_some() {
            return;
        }
        let (file, m) = match results.row(results.chosen) {
            Some(Row::File(file)) => (file, 0),
            Some(Row::Match(file, m)) => (file, m),
            None => return,
        };
        let found = &results.files[file].found;
        let LineMatch { line, range, .. } = &found.matches[m];
        self.destination = Some(Destination {
            path: found.path.clone(),
            line: *line,
            range: range.clone(),
        });
        let path = found.path.clone();
        self.open(path, false);
    }

    /// Selects the match that a file was opened for.
    pub(super) fn arrive(&mut self) {
        let path = self.documents[self.current].path.clone();
        let Some(to) = self
            .destination
            .take_if(|to| Some(&to.path) == path.as_ref())
        else {
            return;
        };
        self.focus = Focus::Editor;
        let document = self.document();
        let buffer = &mut document.buffer;
        let rope = buffer.rope();
        // The text may have changed since the search.
        let line = to.line.min(rope.len_lines() - 1);
        let start = rope.line_to_byte(line);
        let end = buffer.line_end(line);
        let at = |byte: usize| {
            let byte = (start + byte).min(rope.len_bytes());
            rope.byte_to_char(byte).min(end)
        };
        let selection = Selection {
            anchor: at(to.range.start),
            head: at(to.range.end),
        };
        buffer.set_selections(vec![selection]);
        document.follow = true;
    }

    // ---- replacing ----

    fn confirm_replace(&mut self) {
        let Some(results) = &self.results else { return };
        let (matches, files) = results.included();
        self.notice = if results.outcome.is_some() || results.waiting > 0 {
            return;
        } else if results.template.is_none() {
            "use Replace in Project in the palette to replace".into()
        } else if !results.finished {
            "still searching".into()
        } else if results.cut_short {
            "the search was not completed, so nothing can be replaced".into()
        } else if matches == 0 {
            "nothing to replace".into()
        } else {
            self.prompt = Some(Prompt::Choice {
                question: format!(
                    "Replace {} in {}? Files that are not open are saved at once, with no undo.",
                    count(matches, "match", "matches"),
                    count(files, "file", "files")
                ),
                options: vec![('r', "Replace", Action::ReplaceInProject)],
            });
            return;
        };
    }

    pub(super) fn replace_in_project(&mut self) {
        let Some(results) = &self.results else {
            return;
        };
        let Some(template) = results.template.clone() else {
            return;
        };
        let (number, query) = (results.number, Arc::clone(&results.query));
        let mut on_disk = Vec::new();
        let mut open = Vec::new();
        let mut skipped = Vec::new();
        for file in &results.files {
            if file.excluded.len() == file.found.matches.len() {
                continue;
            }
            // It may have been opened since the search.
            let same = |d: &&crate::document::Document| d.path.as_ref() == Some(&file.found.path);
            let now = self.documents.iter().find(same);
            let place = match (file.found.open, now) {
                (None, Some(d)) if d.modified() || !d.print.same_text(&file.found.print) => {
                    let why = "changed since the search".to_owned();
                    skipped.push((file.found.path.clone(), why));
                    continue;
                }
                (None, Some(d)) => Some((d.id, d.buffer.version())),
                (place, _) => place,
            };
            match place {
                Some((id, version)) => open.push((id, version, file)),
                None => on_disk.push(Replace {
                    path: file.found.path.clone(),
                    print: file.found.print,
                    excluded: file.excluded.iter().copied().collect(),
                }),
            }
        }
        let mut waiting = 0;
        for (id, version, file) in open {
            let same = |d: &crate::document::Document| d.id == id;
            let index = self.documents.iter().position(same);
            let reason = match index.map(|index| &self.documents[index]) {
                None => "closed since the search",
                Some(d) if d.lossy => "read-only",
                Some(d) if d.buffer.version() != version => "changed since the search",
                Some(_) => {
                    let excluded = file.excluded.iter().copied().collect();
                    let (query, template) = (Arc::clone(&query), template.clone());
                    let index = index.unwrap_or_default();
                    self.compute_edits(index, query, template, excluded, Some(number));
                    waiting += 1;
                    continue;
                }
            };
            skipped.push((file.found.path.clone(), reason.to_owned()));
        }
        if !on_disk.is_empty() {
            waiting += 1;
            self.send(Job::Replace {
                number,
                files: on_disk,
                query,
                template,
            });
        }
        if let Some(results) = &mut self.results {
            results.waiting = waiting;
            results.report.skipped = skipped;
        }
        self.replaced(None);
    }

    /// Edits for an open file are ready.
    pub(super) fn project_edits(&mut self, edits: Edits) {
        let index = self.index(edits.id());
        let path = index.and_then(|i| self.documents[i].path.clone());
        let path = path.unwrap_or_default();
        let mut report = Report::default();
        match self.apply_edits(edits) {
            Ok(count) => report.changed.push((path, count)),
            Err(why) => report.skipped.push((path, why.to_owned())),
        }
        self.replaced(Some(report));
    }

    /// Adds up the reports, and shows the whole when it is complete.
    pub(super) fn replaced(&mut self, report: Option<Report>) {
        let Some(results) = &mut self.results else {
            return;
        };
        if let Some(report) = report {
            results.waiting = results.waiting.saturating_sub(1);
            results.report.changed.extend(report.changed);
            results.report.skipped.extend(report.skipped);
            results.report.failed.extend(report.failed);
        }
        if results.waiting > 0 {
            return;
        }
        let Report {
            changed,
            skipped,
            failed,
        } = std::mem::take(&mut results.report);
        let name = |path: &PathBuf| {
            let path = path.strip_prefix(&results.folder).unwrap_or(path);
            bark_term_tui::printable(&path.to_string_lossy())
        };
        let is_open = |path: &PathBuf| self.documents.iter().any(|d| d.path.as_ref() == Some(path));
        let total = changed.iter().map(|(_, count)| count).sum();
        let mut lines = vec![format!(
            "{} replaced in {}, {} skipped, {} failed",
            count(total, "match", "matches"),
            count(changed.len(), "file", "files"),
            skipped.len(),
            failed.len()
        )];
        // What went wrong comes first, where it will be seen.
        for (what, files) in [("FAILED", &failed), ("skipped", &skipped)] {
            lines.extend(
                files
                    .iter()
                    .map(|(p, why)| format!("{what}: {}: {why}", name(p))),
            );
        }
        lines.extend(changed.iter().map(|(path, number)| {
            let unsaved = if is_open(path) { ", not saved yet" } else { "" };
            format!("changed: {}: {number}{unsaved}", name(path))
        }));
        results.outcome = Some(lines);
        results.chosen = 0;
        results.top = 0;
        if failed.is_empty() && skipped.is_empty() {
            // Quitting may have waited for this.
            self.advance();
        } else {
            self.flow = None;
        }
    }
}
