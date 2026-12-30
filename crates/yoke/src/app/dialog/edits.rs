//! Changes to files that a model proposes. They are made in tabs, and only if
//! the user agrees, or in yolo mode, which also saves them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::thread;

use yoke_core::{Format, Selection};
use yoke_llm::Call;
use yoke_tui::printable;
use yoke_workspace::{LoadError, Loaded};

use super::steps::{REFUSED, UNTIL_THEN};
use super::{App, AppMessage, Update};
use crate::app::workspace::count;
use crate::approval::By;
use crate::disk::{Id, Job, Made, NotSaved, Save, SaveAll, SavedFile, load};
use crate::document::Document;
use crate::prompt::Action;
use crate::tools::{self, Change, Outcome, Seen, Workspace};

const MEANWHILE: &str = "the file has changed meanwhile. Read it again";

/// Files that are not open, for changes to them.
pub type Files = HashMap<PathBuf, Result<(Loaded, Format), LoadError>>;

type Options = Vec<(char, &'static str, Action)>;

impl App {
    /// The changes of the last step, for each file in order.
    fn changes(&self, id: Id) -> Vec<(PathBuf, Vec<Change>)> {
        let dialog = self
            .index(id)
            .and_then(|i| self.documents[i].dialog.as_ref());
        let step = dialog.and_then(|d| d.exchanges.last()?.steps.last());
        let outcomes = step.into_iter().flat_map(|step| &step.calls);
        let mut files: Vec<(PathBuf, Vec<Change>)> = Vec::new();
        for change in outcomes.filter_map(|(_, outcome)| outcome.change.clone()) {
            match files.iter_mut().find(|(path, _)| *path == change.path) {
                Some((_, changes)) => changes.push(change),
                None => files.push((change.path.clone(), vec![change])),
            }
        }
        files
    }

    /// What to ask about the changes of the last step.
    pub(super) fn question_about_changes(&self, id: Id) -> (String, Options) {
        let files = self.changes(id);
        let number = files.iter().map(|(_, changes)| changes.len()).sum();
        let changes = count(number, "change", "changes");
        let place = match &files[..] {
            [(_, changes)] => printable(&changes[0].name),
            _ => count(files.len(), "file", "files"),
        };
        let options = vec![
            ('c', "Change", Action::Edits(id, true)),
            ('r', "Refuse", Action::Edits(id, false)),
        ];
        (format!("Make {changes} in {place}?"), options)
    }

    pub(in crate::app) fn answer_about_changes(&mut self, id: Id, agreed: bool) {
        self.decide_changes(id, agreed.then_some(By::User));
    }

    /// Refused if nobody has allowed them.
    pub(super) fn decide_changes(&mut self, id: Id, by: Option<By>) {
        let waiting = |dialog: &&mut super::Dialog| dialog.is_waiting_for_changes();
        if self.dialog(id).filter(waiting).is_none() {
            return;
        }
        if by.is_none() {
            self.refuse_changes(id, REFUSED);
            return;
        }
        for (_, outcome) in self.edits(id) {
            outcome.by = by;
        }
        let closed = self.changes(id).into_iter();
        let closed = closed.filter(|(_, changes)| matches!(changes[0].seen, Seen::Disk(_)));
        let closed: Vec<_> = closed.map(|(path, _)| path).collect();
        if closed.is_empty() {
            self.make_changes(id, Files::new());
            return;
        }
        let sender = self.sender.clone();
        let Some(number) = self.does(id, "changing") else {
            return;
        };
        thread::spawn(move || {
            let files = closed.into_iter().map(|path| {
                let loaded = load(&path);
                (path, loaded)
            });
            let update = Update::Loaded(number, files.collect());
            let _ = sender.send(AppMessage::Dialog(id, update));
        });
    }

    /// Makes all of the changes, or none if a text is not what it was.
    pub(super) fn make_changes(&mut self, id: Id, mut files: Files) {
        let changes = self.changes(id);
        let same = |(path, changes): &(PathBuf, Vec<Change>)| {
            let open = |d: &&Document| d.path.as_ref() == Some(path);
            match (changes[0].seen, self.documents.iter().find(open)) {
                (Seen::Open { id, version }, Some(d)) => {
                    d.id == id && d.buffer.version() == version && !d.lossy
                }
                (Seen::Disk(print), None) => {
                    let loaded = files.get(path).and_then(|loaded| loaded.as_ref().ok());
                    loaded.is_some_and(|(loaded, _)| loaded.print.same_text(&print))
                }
                // It was closed or opened.
                _ => false,
            }
        };
        if !changes.iter().all(same) {
            self.work_out_again(id);
            return;
        }
        let yolo = self.edits(id).any(|(_, o)| o.by == Some(By::Yolo));
        let (mut made, mut saves) = (Vec::new(), Vec::new());
        for (path, changes) in changes {
            if let Some(Ok((loaded, format))) = files.remove(&path) {
                self.open_behind(path.clone(), loaded, format, changes[0].place.start);
            }
            let open = |d: &&mut Document| d.path.as_ref() == Some(&path);
            let Some(document) = self.documents.iter_mut().find(open) else {
                continue;
            };
            document.buffer.end_step();
            // Unsaved text of the user is theirs to save.
            let save = yolo && !document.modified() && document.saving.is_none();
            let before = document.buffer.rope().clone();
            match tools::together(&changes.iter().collect::<Vec<_>>()) {
                Some(edits) => document.buffer.replace(edits),
                None => {
                    let last = changes.last().map(|change| &change.text);
                    last.into_iter()
                        .for_each(|t| document.buffer.replace_all(t));
                }
            }
            document.buffer.end_step();
            let contents = document.buffer.contents();
            made.push(Made {
                id: document.id,
                contents,
            });
            if save && document.modified() {
                document.saving = Some(contents);
                let save = Save {
                    id: document.id,
                    contents,
                    path,
                    text: document.buffer.rope().clone(),
                    bom: document.bom,
                    expected: document.print,
                    others: None,
                    own: None,
                };
                saves.push((save, before));
            }
        }
        if saves.is_empty() {
            self.send_step(id);
            return;
        }
        let number = self.is_saving(id).unwrap_or_default();
        let ids: Vec<_> = saves.iter().map(|(save, _)| save.id).collect();
        let all = SaveAll {
            dialog: id,
            number,
            made,
            saves,
        };
        if self.disk.send(Job::SaveAll(all)).is_err() {
            for id in ids {
                if let Some(index) = self.index(id) {
                    self.documents[index].saving = None;
                }
            }
            self.notice = "NOT saved: the part of yoke that writes files has failed".into();
            self.send_step(id);
        }
    }

    /// Changes were saved, or could not be. Then none of the step is made. The
    /// dialog may be closed by now.
    pub(in crate::app) fn saved_all(
        &mut self,
        id: Id,
        number: u64,
        made: &[Made],
        result: Result<Vec<SavedFile>, NotSaved>,
    ) {
        let late = self.dialog(id).is_none_or(|dialog| dialog.is_late(number));
        match result {
            Ok(files) => {
                let paths: Vec<_> = files.iter().map(|(_, _, path, _)| path.clone()).collect();
                for (id, contents, path, print) in files {
                    self.saved(id, contents, path, Ok(print), false);
                }
                if late {
                    return;
                }
                for (_, outcome) in self.edits(id) {
                    if let Some(change) = &outcome.change
                        && paths.contains(&change.path)
                    {
                        outcome.result = tools::made(change, true);
                    }
                }
                self.send_step(id);
            }
            Err(why) => {
                let mut left = false;
                for Made { id, contents } in made {
                    let Some(index) = self.index(*id) else {
                        continue;
                    };
                    let document = &mut self.documents[index];
                    document.saving = None;
                    document.save_again = false;
                    document.moved_from = None;
                    if document.buffer.contents() == *contents {
                        document.buffer.undo();
                    } else {
                        // The user has typed there meanwhile.
                        left = true;
                    }
                    self.check(index);
                }
                self.flow = None;
                let left = if left {
                    ". Some of it is still in the editor"
                } else {
                    ""
                };
                let NotSaved {
                    for_user,
                    for_model,
                } = why;
                self.notice = printable(&format!("NOT saved: {for_user}{left}"));
                if !late {
                    self.refuse_changes(id, &format!("could not be saved: {for_model}{left}"));
                }
            }
        }
    }

    /// Opens a file in a tab after the others, which stays there.
    fn open_behind(&mut self, path: PathBuf, loaded: Loaded, format: Format, at: usize) {
        self.last_id += 1;
        let mut document = self.loaded(self.last_id, path, loaded, format);
        // Where the user finds the change.
        document.buffer.set_selections(vec![Selection::at(at)]);
        document.follow = true;
        self.documents.push(document);
        self.start_painter(self.documents.len() - 1);
        self.watch();
    }

    /// The user or another program has changed a file, so the changes may not
    /// fit any more.
    fn work_out_again(&mut self, id: Id) {
        let Some(number) = self.does(id, "changing") else {
            return;
        };
        let sender = self.sender.clone();
        let workspace = self.workspace_for_edits();
        let calls: Vec<Call> = self.edits(id).map(|(call, _)| call.clone()).collect();
        thread::spawn(move || {
            let outcomes = match workspace() {
                Some(workspace) => workspace.run(&calls, &AtomicBool::new(false)),
                None => Vec::new(),
            };
            let update = Update::Again(number, outcomes);
            let _ = sender.send(AppMessage::Dialog(id, update));
        });
    }

    pub(super) fn worked_out_again(&mut self, id: Id, outcomes: Vec<Outcome>) {
        if outcomes.is_empty() || outcomes.iter().any(|outcome| outcome.failed) {
            // Nothing about the new text.
            self.refuse_changes(id, MEANWHILE);
            return;
        }
        for ((_, before), outcome) in self.edits(id).zip(outcomes) {
            *before = outcome;
        }
        self.ask_for_changes(id);
        if self.dialog(id).is_some_and(|d| d.is_waiting_for_changes()) {
            self.notice = "the text has changed: look at the changes again".into();
        }
    }

    /// The calls of the last step whose changes wait for the user.
    fn edits(&mut self, id: Id) -> impl Iterator<Item = &mut (Call, Outcome)> {
        let step = self.dialog(id).and_then(|dialog| {
            dialog.version += 1;
            dialog.exchanges.last_mut()?.steps.last_mut()
        });
        let calls = step.into_iter().flat_map(|step| &mut step.calls);
        calls.filter(|(_, outcome)| outcome.change.is_some())
    }

    pub(super) fn refuse_changes(&mut self, id: Id, why: &str) {
        for (call, outcome) in self.edits(id) {
            *outcome = Outcome::refused(call, why);
        }
        self.send_step(id);
    }

    /// Reads the workspace as it is now, on another thread.
    pub(super) fn workspace_for_edits(
        &self,
    ) -> impl FnOnce() -> Option<Workspace> + Send + 'static {
        let root = self.tree.as_ref().map(|tree| tree.root.clone());
        let (open, private) = (self.open_texts(), self.private.clone());
        let copies = self.copies.iter();
        let unsaved = copies
            .filter_map(|copy| copy.details.path.clone())
            .collect();
        move || {
            let workspace = Workspace::new(&root?, &private, open).ok()?;
            Some(workspace.with_edits(unsaved))
        }
    }

    // ---- the setting ----

    pub(in crate::app) fn toggle_edits(&mut self) {
        let Some(start) = self.llm_start() else {
            return;
        };
        if start.tools == crate::llm::Tools::Off {
            self.notice = "turn on tools first: use Change LLM Tools".into();
            return;
        }
        let id = self.document().id;
        let Some(dialog) = self.dialog(id) else {
            return;
        };
        dialog.set_edits(!start.edits);
        self.notice = if start.edits {
            "the model may not propose changes any more"
        } else {
            "the model may propose changes to files, and you agree to each step"
        }
        .into();
        if self.yolo {
            self.notice = UNTIL_THEN.into();
        }
        if start.edits && self.dialog(id).is_some_and(|d| d.is_waiting_for_changes()) {
            self.refuse_changes(id, REFUSED);
        }
    }
}

/// Whether something waits for the user, who has to see all of it.
pub(super) fn is_open(outcome: &Outcome, sent: bool) -> bool {
    !sent && (outcome.change.is_some() || outcome.asks.is_some())
}
