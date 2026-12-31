//! Changes to files that a model proposes, and new files. They are made and
//! saved only if the user agrees, or in yolo mode.

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::thread;

use yoke_core::{Format, Selection};
use yoke_llm::Call;
use yoke_tui::printable;
use yoke_workspace::{Fingerprint, LoadError, Loaded, is_free};

use super::steps::{REFUSED, UNTIL_THEN};
use super::{App, AppMessage, Update};
use crate::app::Focus;
use crate::app::workspace::count;
use crate::approval::By;
use crate::disk::{Id, Job, Made, NotSaved, Save, SaveAll, SavedFile, load};
use crate::document::Document;
use crate::prompt::Action;
use crate::tools::{self, Change, Kind, Known, Outcome, Seen, Workspace, is_creating};

const MEANWHILE: &str = "the file has changed meanwhile. Read it again";
const THERE_IS_ONE: &str = "there is a file now. Read it first";

/// Files that are not open, for changes to them. New ones are empty.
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
        let (new, rest): (Vec<_>, Vec<_>) = files.iter().partition(|(_, all)| is_new(all));
        let (replaced, changed): (Vec<_>, Vec<_>) =
            rest.into_iter().partition(|(_, all)| replaces(all));
        let several = [&new, &replaced, &changed].map(|files| usize::from(!files.is_empty()));
        let several = several.iter().sum::<usize>() > 1;
        // A file is named if the question is only about that.
        let which = |files: &[&(PathBuf, Vec<Change>)]| match files {
            [(_, all)] if !several => printable(&all[0].name),
            _ => count(files.len(), "file", "files"),
        };
        let mut parts = Vec::new();
        if !changed.is_empty() {
            let number = changed.iter().map(|(_, all)| all.len()).sum();
            let place = match &changed[..] {
                [(_, all)] => printable(&all[0].name),
                files => count(files.len(), "file", "files"),
            };
            let changes = count(number, "change", "changes");
            parts.push(format!("make {changes} in {place}"));
        }
        if !replaced.is_empty() {
            parts.push(format!("replace {}", which(&replaced)));
        }
        if !new.is_empty() {
            parts.push(format!("create {}", which(&new)));
        }
        let mut question = parts.join(", and ") + "?";
        question[..1].make_ascii_uppercase();
        for (path, all) in &files {
            let open = self.documents.iter();
            let mut open = open.filter(|d| d.path.as_ref() == Some(path) && d.modified());
            if open.next().is_some() {
                let then = if replaces(all) {
                    "which is replaced too"
                } else {
                    "so it is changed but not saved"
                };
                let name = printable(&all[0].name);
                question += &format!(" {name} has unsaved text of yours, {then}.");
            }
        }
        let agree = match (new.is_empty(), replaced.is_empty(), changed.is_empty()) {
            (false, true, true) => "Create",
            (true, false, true) => "Replace",
            _ => "Change",
        };
        let options = vec![
            ('c', agree, Action::Edits(id, true)),
            ('r', "Refuse", Action::Edits(id, false)),
        ];
        (question, options)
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
        let closed = closed.filter(|(_, all)| !matches!(all[0].seen, Seen::Open { .. }));
        let closed: Vec<_> = closed.map(|(path, all)| (path, is_new(&all))).collect();
        if closed.is_empty() {
            self.make_changes(id, Files::new());
            return;
        }
        let sender = self.sender.clone();
        let Some(number) = self.does(id, "changing") else {
            return;
        };
        thread::spawn(move || {
            let files = closed.into_iter().map(|(path, new)| {
                let loaded = if new && !is_free(&path) {
                    Err(io::Error::from(io::ErrorKind::AlreadyExists).into())
                } else {
                    load(&path)
                };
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
                (Seen::New, None) => {
                    let loaded = files.get(path).and_then(|loaded| loaded.as_ref().ok());
                    loaded.is_some_and(|(loaded, _)| loaded.print == Fingerprint::Absent)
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
        let agreed = self.edits(id).any(|(_, o)| o.by == Some(By::User));
        let workspace = self.tree.as_ref().map(|tree| tree.root.clone());
        let (mut made, mut saves, mut new) = (Vec::new(), Vec::new(), Vec::new());
        // Files whose changes stay in the editor.
        let mut unsaved = Vec::new();
        for (path, changes) in changes {
            if is_new(&changes) {
                let last = changes.last().map(|change| change.text.clone());
                new.push(Save {
                    id,
                    contents: 0,
                    path,
                    text: last.unwrap_or_default(),
                    bom: false,
                    expected: Fingerprint::Absent,
                    others: None,
                    own: None,
                    workspace: workspace.clone(),
                });
                continue;
            }
            if let Some(Ok((loaded, format))) = files.remove(&path) {
                self.open_behind(path.clone(), loaded, format, changes[0].place.start);
            }
            let open = |d: &&mut Document| d.path.as_ref() == Some(&path);
            let Some(document) = self.documents.iter_mut().find(open) else {
                continue;
            };
            document.buffer.end_step();
            // Unsaved text of the user is theirs to save, unless they have
            // agreed that it is replaced.
            let own = document.modified() && !(agreed && replaces(&changes));
            let save = !own && document.saving.is_none();
            let edits = tools::together(&changes.iter().collect::<Vec<_>>());
            match edits.filter(|_| !replaces(&changes)) {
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
            if save {
                document.saving = Some(contents);
                saves.push(Save {
                    id: document.id,
                    contents,
                    path,
                    text: document.buffer.rope().clone(),
                    bom: document.bom,
                    expected: document.print,
                    others: None,
                    own: None,
                    workspace: workspace.clone(),
                });
            } else {
                unsaved.push(path);
            }
        }
        self.are_not_saved(id, &unsaved);
        if saves.is_empty() && new.is_empty() {
            self.send_step(id);
            return;
        }
        let number = self.is_saving(id).unwrap_or_default();
        let ids: Vec<_> = saves
            .iter()
            .map(|save| (save.id, save.path.clone()))
            .collect();
        let all = SaveAll {
            dialog: id,
            number,
            made,
            saves,
            new,
        };
        if self.disk.send(Job::SaveAll(all)).is_err() {
            let (ids, paths): (Vec<_>, Vec<_>) = ids.into_iter().unzip();
            for id in ids {
                if let Some(index) = self.index(id) {
                    self.documents[index].saving = None;
                }
            }
            self.are_not_saved(id, &paths);
            for (call, outcome) in self.edits(id) {
                if outcome.change.as_ref().is_some_and(|c| c.seen == Seen::New) {
                    *outcome = Outcome::refused(call, "it could not be written");
                }
            }
            self.notice = "NOT saved: the part of yoke that writes files has failed".into();
            self.send_step(id);
        }
    }

    /// The model is told which changes are only in the editor.
    fn are_not_saved(&mut self, id: Id, paths: &[PathBuf]) {
        for (_, outcome) in self.edits(id) {
            if let Some(change) = &outcome.change
                && paths.contains(&change.path)
            {
                outcome.result = tools::made(change, false);
            }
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
                let mut first = None;
                for file in files {
                    match file.id {
                        Some(id) => {
                            self.saved(id, file.contents, file.path, Ok(file.print), false);
                        }
                        None => {
                            let index = self.open_new(file);
                            first = first.or(Some(index));
                        }
                    }
                }
                if late {
                    return;
                }
                let agreed = self.edits(id).any(|(_, o)| o.by == Some(By::User));
                // Whoever has just agreed is not typing anywhere else.
                let looks = self.document().id == id && self.prompt.is_none();
                if let Some(index) = first.filter(|_| agreed && looks) {
                    self.show(index);
                    self.focus = Focus::Editor;
                }
                self.send_step(id);
            }
            Err(why) => {
                let mut left = why.left;
                let mut stays = "";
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
                        stays = ". Some of it is still in the editor";
                    }
                    self.check(index);
                }
                self.flow = None;
                self.notice = printable(&format!("NOT saved: {}{stays}", why.for_user));
                if late {
                    return;
                }
                left += stays;
                for (call, outcome) in self.edits(id) {
                    let Some(change) = &outcome.change else {
                        continue;
                    };
                    let error = if change.path != why.path {
                        tools::NOT_MADE.to_owned()
                    } else if change.seen == Seen::New && why.changed {
                        THERE_IS_ONE.to_owned()
                    } else {
                        format!("{} could not be written: {}", change.name, why.for_model)
                    };
                    *outcome = Outcome::refused(call, &(error + &left));
                }
                self.send_step(id);
            }
        }
    }

    /// Opens a file that was just created. Returns its tab.
    fn open_new(&mut self, file: SavedFile) -> usize {
        let open = |d: &Document| d.path.as_ref() == Some(&file.path);
        if let Some(index) = self.documents.iter().position(open) {
            // The user was faster.
            self.check(index);
            return index;
        }
        let format = Format::of(&file.text);
        let loaded = Loaded {
            text: file.text,
            bom: false,
            lossy: false,
            binary: false,
            print: file.print,
        };
        self.open_behind(file.path, loaded, format, 0);
        self.documents.len() - 1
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
        let workspace = self.workspace_for_edits(id);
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
            let mut taken = Vec::new();
            for ((call, _), outcome) in self.edits(id).zip(&outcomes) {
                let own = is_creating(call) && outcome.failed && outcome.result != not_made();
                // One that could not be created anywhere has a reason of its own.
                let there = own && outcome.why.is_none();
                taken.push(own.then(|| (!there).then(|| outcome.clone())));
            }
            let any = taken.iter().any(Option::is_some);
            for ((call, outcome), taken) in self.edits(id).zip(taken) {
                *outcome = match taken {
                    Some(Some(failed)) => failed,
                    Some(None) => Outcome::refused(call, THERE_IS_ONE),
                    None if any => Outcome::refused(call, tools::NOT_MADE),
                    None => Outcome::refused(call, MEANWHILE),
                };
            }
            self.send_step(id);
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
        id: Id,
    ) -> impl FnOnce() -> Option<Workspace> + Send + 'static {
        let root = self.tree.as_ref().map(|tree| tree.root.clone());
        let (open, private) = (self.open_texts(), self.private.clone());
        let copies = self.copies.iter();
        let unsaved = copies
            .filter_map(|copy| copy.details.path.clone())
            .collect();
        let dialog = self.index(id).map(|index| &self.documents[index]);
        let dialog = dialog.and_then(|document| document.dialog.as_ref());
        let messages = dialog.map_or(Vec::new(), |dialog| dialog.messages());
        move || {
            let workspace = Workspace::new(&root?, &private, open).ok()?;
            let workspace = workspace.with_known(Known::of(&messages));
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

/// Whether these changes of a step to one file begin with creating it.
fn is_new(changes: &[Change]) -> bool {
    changes.first().is_some_and(|first| first.seen == Seen::New)
}

/// Whether all of an old text goes.
fn replaces(changes: &[Change]) -> bool {
    changes.iter().any(|change| change.kind == Kind::Replace)
}

fn not_made() -> String {
    format!("error: {}", tools::NOT_MADE)
}

/// Whether something waits for the user, who has to see all of it.
pub(super) fn is_open(outcome: &Outcome, sent: bool) -> bool {
    !sent && (outcome.change.is_some() || outcome.asks.is_some())
}
