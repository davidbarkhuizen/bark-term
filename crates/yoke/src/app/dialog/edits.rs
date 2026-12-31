//! Changes to files that a model proposes, and new files. They are made and
//! saved only if the user agrees, or in yolo mode.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use yoke_core::{Format, Selection};
use yoke_llm::Call;
use yoke_tui::printable;
use yoke_workspace::{Fingerprint, LoadError, Loaded, is_free};

use super::steps::{REFUSED, UNTIL_THEN};
use super::{App, Dialog, Update};
use crate::app::Focus;
use crate::approval::{About, Approval, By};
use crate::disk::{
    AllSaved, Deletion, Id, Job, Made, NotSaved, Relocation, Save, SaveAll, SavedFile, load,
};
use crate::document::Document;
use crate::prompt::Action;
use crate::tools::{self, Change, Kind, Known, Outcome, Seen, Workspace, is_creating};
use crate::words::count;

const MEANWHILE: &str = "the file has changed meanwhile. Read it again";
const THERE_IS_ONE: &str = "there is a file now. Read it first";

/// Files that are not open, for changes to them. New ones are empty.
pub type Files = HashMap<PathBuf, Result<(Loaded, Format), LoadError>>;

type Options = Vec<(char, &'static str, Action)>;

impl App {
    /// The changes of the last step, for each file in order.
    fn changes(&self, id: Id) -> Vec<(PathBuf, Vec<Change>)> {
        let step = self.dialog_of(id).and_then(Dialog::step);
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
        let is = |kind| move |(_, all): &&(PathBuf, Vec<Change>)| all[0].kind == kind;
        let (moved, rest): (Vec<_>, Vec<_>) = files.iter().partition(is(Kind::Move));
        let (deleted, rest): (Vec<_>, Vec<_>) = rest.into_iter().partition(is(Kind::Delete));
        let (new, rest): (Vec<_>, Vec<_>) = rest.into_iter().partition(|(_, all)| is_new(all));
        let (replaced, changed): (Vec<_>, Vec<_>) =
            rest.into_iter().partition(|(_, all)| replaces(all));
        let all = [&new, &replaced, &changed, &moved, &deleted];
        let several = all.map(|files| usize::from(!files.is_empty()));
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
        match &moved[..] {
            [] => {}
            [(_, all)] if !several => {
                let to = printable(all[0].destination());
                parts.push(format!("move {} to {to}", which(&moved)));
            }
            _ => parts.push(format!("move {}", which(&moved))),
        }
        if !deleted.is_empty() {
            parts.push(format!("move {} to the trash", which(&deleted)));
        }
        let mut question = parts.join(", and ") + "?";
        question[..1].make_ascii_uppercase();
        for (path, all) in &files {
            let open = self.index_of(path);
            if open.is_some_and(|index| self.documents[index].modified()) {
                let then = if replaces(all) {
                    "which is replaced too"
                } else {
                    "so it is changed but not saved"
                };
                let name = printable(&all[0].name);
                question += &format!(" {name} has unsaved text of yours, {then}.");
            }
        }
        let agree = match all.map(|files| files.is_empty()) {
            [false, true, true, true, true] => "Create",
            [true, false, true, true, true] => "Replace",
            [true, true, true, false, true] => "Move",
            [true, true, true, true, false] => "To the trash",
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
        let waiting = |dialog: &&mut Dialog| dialog.is_waiting_for_changes();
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
        // For one that is moved, it does not matter what is in it.
        let closed = closed.filter(|(_, all)| matches!(all[0].seen, Seen::New | Seen::Disk(_)));
        let closed: Vec<_> = closed.map(|(path, all)| (path, is_new(&all))).collect();
        if closed.is_empty() {
            self.make_changes(id, Files::new());
            return;
        }
        let Some(number) = self.does(id, "changing") else {
            return;
        };
        self.in_background(id, move |send| {
            let files = closed.into_iter().map(|(path, new)| {
                let loaded = if new && !is_free(&path) {
                    Err(io::Error::from(io::ErrorKind::AlreadyExists).into())
                } else {
                    load(&path)
                };
                (path, loaded)
            });
            send(Update::Loaded(number, files.collect()));
        });
    }

    /// Makes all of the changes, or none if a text is not what it was.
    pub(super) fn make_changes(&mut self, id: Id, mut files: Files) {
        let changes = self.changes(id);
        let deletes = changes.iter().any(|(_, all)| all[0].kind == Kind::Delete);
        // What this refuses, working out again has to refuse too, or yolo mode
        // would never end.
        let same = |(path, changes): &(PathBuf, Vec<Change>)| {
            let open = self.index_of(path).map(|index| &self.documents[index]);
            if let Some((to, _)) = &changes[0].to {
                return self.index_of(to).is_none() && !open.is_some_and(Document::is_held);
            }
            if deletes && open.is_some_and(Document::is_held) {
                return false;
            }
            match (changes[0].seen, open) {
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
        let workspace = self.root();
        let (mut made, mut saves, mut new) = (Vec::new(), Vec::new(), Vec::new());
        // Files whose changes stay in the editor.
        let mut unsaved = Vec::new();
        let (mut moves, mut deletions) = (Vec::new(), Vec::new());
        for (path, changes) in changes {
            match (changes[0].kind, changes[0].seen, &changes[0].to) {
                (Kind::Move, Seen::Item(disk, number), Some((to, _))) => {
                    moves.push(Relocation {
                        from: path,
                        to: to.clone(),
                        item: (disk, number),
                    });
                    continue;
                }
                (Kind::Delete, seen, _) => {
                    let open = self
                        .index_of(&path)
                        .map(|index| self.documents[index].print);
                    let expected = match seen {
                        Seen::Disk(print) => print,
                        _ => open.unwrap_or(Fingerprint::Absent),
                    };
                    deletions.push(Deletion { path, expected });
                    continue;
                }
                _ => {}
            }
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
            let Some(index) = self.index_of(&path) else {
                continue;
            };
            let document = &mut self.documents[index];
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
        if saves.is_empty() && new.is_empty() && moves.is_empty() && deletions.is_empty() {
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
            moves,
            deletions,
            trash: self.trash.clone(),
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
                let Some(change) = &outcome.change else {
                    continue;
                };
                match change.kind {
                    Kind::Delete | Kind::Move => outcome.refuse(call, "it could not be moved"),
                    _ if change.seen == Seen::New => {
                        outcome.refuse(call, "it could not be written");
                    }
                    _ => {}
                }
            }
            self.cannot_write();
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
        result: Result<AllSaved, NotSaved>,
    ) {
        let late = self.dialog(id).is_none_or(|dialog| dialog.is_late(number));
        match result {
            Ok(AllSaved {
                files,
                moved,
                deleted,
            }) => {
                let mut first = None;
                for file in files {
                    match file.id {
                        Some(id) => {
                            self.saved(id, file.contents, file.path, Ok(file.print), false);
                        }
                        None => {
                            let index = self.open_new(file);
                            first = first.or(Some(self.documents[index].id));
                        }
                    }
                }
                self.went_elsewhere(&moved, &deleted);
                if late {
                    return;
                }
                let agreed = self.edits(id).any(|(_, o)| o.by == Some(By::User));
                // Whoever has just agreed is not typing anywhere else.
                let looks = self.document().id == id && self.prompt.is_none();
                let first = first.filter(|_| agreed && looks);
                if let Some(index) = first.and_then(|id| self.index(id)) {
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
                // Files that went and came back.
                for (path, _) in self.changes(id) {
                    if let Some(index) = self.index_of(&path) {
                        self.check(index);
                    }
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
                    } else if change.kind == Kind::Move && why.changed {
                        there_is_something_at(change.destination())
                    } else if change.kind == Kind::Move {
                        format!("{} could not be moved: {}", change.name, why.for_model)
                    } else if change.kind == Kind::Delete && why.changed {
                        MEANWHILE.to_owned()
                    } else if change.kind == Kind::Delete {
                        // The reason can have paths of the user in it.
                        format!("{} could not be moved to the trash", change.name)
                    } else {
                        format!("{} could not be written: {}", change.name, why.for_model)
                    };
                    outcome.refuse(call, &(error + &left));
                }
                self.send_step(id);
            }
        }
    }

    /// Files were moved, also to the trash.
    fn went_elsewhere(&mut self, moved: &[Relocation], deleted: &[PathBuf]) {
        for Relocation { from, to, .. } in moved {
            self.tabs_follow(from, to);
        }
        for path in deleted {
            let Some(index) = self.index_of(path) else {
                continue;
            };
            let document = &mut self.documents[index];
            if document.is_as_saved() {
                let id = document.id;
                self.close_document(id);
            } else {
                // The user has typed there meanwhile.
                document.file_deleted(Instant::now());
            }
        }
        let places = moved.iter().flat_map(|moved| [&moved.from, &moved.to]);
        let folders = places.chain(deleted).filter_map(|path| path.parent());
        let folders: HashSet<_> = folders.map(Path::to_owned).collect();
        for folder in folders {
            self.send(Job::List(folder));
        }
        self.watch();
    }

    /// Opens a file that was just created. Returns its tab.
    fn open_new(&mut self, file: SavedFile) -> usize {
        if let Some(index) = self.index_of(&file.path) {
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
        let workspace = self.workspace_for_edits(id);
        let calls: Vec<Call> = self.edits(id).map(|(call, _)| call.clone()).collect();
        self.in_background(id, move |send| {
            let outcomes = match workspace() {
                Some(workspace) => workspace.run(&calls, &AtomicBool::new(false)),
                None => Vec::new(),
            };
            send(Update::WorkedOut(number, outcomes));
        });
    }

    pub(super) fn worked_out_again(&mut self, id: Id, outcomes: Vec<Outcome>) {
        if outcomes.is_empty() || outcomes.iter().any(|outcome| outcome.failed) {
            // Nothing about the new text.
            let mut taken = Vec::new();
            for ((call, before), outcome) in self.edits(id).zip(&outcomes) {
                let own = outcome.failed && outcome.error() != Some(tools::NOT_MADE);
                // One that could not be created anywhere has a reason of its own.
                let failed = outcome.why.is_some().then(|| outcome.clone());
                let change = before.change.as_ref();
                taken.push(match change.map(|change| change.kind) {
                    _ if !own => None,
                    Some(Kind::Move) => Some(failed.unwrap_or_else(|| {
                        let to = change.map_or("", Change::destination);
                        Outcome::refused(call, &there_is_something_at(to))
                    })),
                    Some(Kind::Delete) => failed,
                    _ if is_creating(call) => {
                        Some(failed.unwrap_or_else(|| Outcome::refused(call, THERE_IS_ONE)))
                    }
                    _ => None,
                });
            }
            let any = taken.iter().any(Option::is_some);
            for ((call, outcome), taken) in self.edits(id).zip(taken) {
                *outcome = match taken {
                    Some(failed) => failed,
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
        self.rule(id, About::Changes);
        if self.dialog(id).is_some_and(|d| d.is_waiting_for_changes()) {
            self.notice = "the text has changed: look at the changes again".into();
        }
    }

    /// The calls of the last step whose changes wait for the user.
    fn edits(&mut self, id: Id) -> impl Iterator<Item = &mut (Call, Outcome)> {
        let step = self.dialog(id).and_then(|dialog| {
            dialog.version += 1;
            dialog.step_mut()
        });
        let calls = step.into_iter().flat_map(|step| &mut step.calls);
        calls.filter(|(_, outcome)| outcome.change.is_some())
    }

    pub(super) fn refuse_changes(&mut self, id: Id, why: &str) {
        for (call, outcome) in self.edits(id) {
            outcome.refuse(call, why);
        }
        self.send_step(id);
    }

    /// Reads the workspace as it is now, on another thread.
    pub(super) fn workspace_for_edits(
        &self,
        id: Id,
    ) -> impl FnOnce() -> Option<Workspace> + Send + 'static {
        let root = self.root();
        let (open, private) = (self.open_texts(), self.private.clone());
        let copies = self.copies.iter();
        let unsaved = copies
            .filter_map(|copy| copy.details.path.clone())
            .collect();
        let held = self.documents.iter().filter(|d| d.is_held());
        let held = held.filter_map(|d| d.path.clone()).collect();
        let messages = self.dialog_of(id).map_or(Vec::new(), Dialog::messages);
        move || {
            let workspace = Workspace::new(&root?, &private, open).ok()?;
            let workspace = workspace.with_known(Known::of(&messages));
            Some(workspace.with_edits(unsaved).with_held(held))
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
        if self.approval == Approval::Yolo {
            self.notice = UNTIL_THEN.into();
        }
        if start.edits && self.dialog(id).is_some_and(|d| d.is_at(About::Changes)) {
            self.refuse_changes(id, REFUSED);
        }
    }
}

fn there_is_something_at(place: &str) -> String {
    format!("there is something at {place} now")
}

/// Whether these changes of a step to one file begin with creating it.
fn is_new(changes: &[Change]) -> bool {
    changes.first().is_some_and(|first| first.seen == Seen::New)
}

/// Whether all of an old text goes.
fn replaces(changes: &[Change]) -> bool {
    changes.iter().any(|change| change.kind == Kind::Replace)
}

/// Whether something waits for the user, who has to see all of it.
pub(super) fn is_open(outcome: &Outcome, sent: bool) -> bool {
    !sent && (outcome.change.is_some() || outcome.asks.is_some())
}
