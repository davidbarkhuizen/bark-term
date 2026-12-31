//! Work that can wait for a disk, on two threads: one for files, and one for
//! recovery copies, so that a slow save cannot delay those.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use notify::event::ModifyKind;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use yoke_core::{Format, Query, Rope};
use yoke_workspace::tree::{self, Entry};
use yoke_workspace::{
    Copy, Details, Fingerprint, LoadError, Loaded, Replace, Report, SaveError, Store,
    create_folders, remove_folders, replace_files, save_with_folders,
};

use crate::config::{self, Settings};
use crate::themes::{self, Found};
use crate::tools::item;

/// Identifies an open document, whatever its tab or path.
pub type Id = u64;

pub enum Job {
    Open {
        request: u64,
        path: PathBuf,
        /// Files that are open already.
        open: Vec<PathBuf>,
        accept_binary: bool,
        /// Do not begin a new file if there is none.
        must_exist: bool,
        /// Text to begin with if there is no file.
        template: Option<String>,
    },
    Reload {
        id: Id,
        path: PathBuf,
        /// The buffer's contents when this was asked for.
        contents: u64,
    },
    Save(Save),
    Export(Export),
    SaveAll(SaveAll),
    Check {
        id: Id,
        path: PathBuf,
        known: Fingerprint,
    },
    Complete {
        typed: String,
        path: PathBuf,
        folders_only: bool,
    },
    FindCopies,
    Claim {
        id: Option<Id>,
        copy: Copy,
    },
    DeleteCopy(Copy),
    /// This is to be opened again at the next start.
    Remember(PathBuf),
    /// Report changes to these files and in these folders, and no others.
    Watch(Watched),
    List(PathBuf),
    Tree(TreeJob),
    /// Lists the user's own themes.
    ListThemes(Option<PathBuf>),
    ReadSettings(PathBuf),
    FindTheme {
        request: u64,
        folder: Option<PathBuf>,
        name: String,
    },
    /// Answers when everything before it is done.
    Finish(Sender<()>),
    ChangeSetting(Change),
    Replace {
        number: u64,
        files: Vec<Replace>,
        query: Arc<Query>,
        template: String,
    },
}

#[derive(Default)]
pub struct Watched {
    pub files: HashSet<PathBuf>,
    pub folders: HashSet<PathBuf>,
}

/// A setting changed by a command.
pub struct Change {
    pub path: PathBuf,
    pub name: &'static str,
    /// As it is written in the file.
    pub value: String,
    /// What the user was told.
    pub notice: String,
    pub in_use: Settings,
}

/// Changes made in the workspace tree.
#[derive(Clone, Debug)]
pub enum TreeJob {
    CreateFile(PathBuf),
    CreateFolder(PathBuf),
    Rename(PathBuf, PathBuf),
    Trash(PathBuf),
    Delete(PathBuf),
}

pub struct Save {
    pub id: Id,
    pub contents: u64,
    pub path: PathBuf,
    pub text: Rope,
    pub bom: bool,
    pub expected: Fingerprint,
    /// For Save As: the path is as typed, and other open files are refused.
    pub others: Option<Vec<PathBuf>>,
    /// The document's own file, which Save As may choose again.
    pub own: Option<(PathBuf, Fingerprint)>,
    /// A new file in this folder gets the folders that it needs.
    pub workspace: Option<PathBuf>,
}

/// A text without a tab.
pub struct Export {
    /// As it was typed.
    pub path: PathBuf,
    pub text: Rope,
    pub expected: Fingerprint,
    /// Files that are open, which it may not replace.
    pub open: Vec<PathBuf>,
    /// A new file in this folder gets the folders that it needs.
    pub workspace: Option<PathBuf>,
}

/// A change to an open file that a model has made.
pub struct Made {
    pub id: Id,
    /// The contents after it.
    pub contents: u64,
}

/// Files that are saved together, or not at all.
pub struct SaveAll {
    pub dialog: Id,
    /// Of what the dialog is doing.
    pub number: u64,
    /// Everything that was changed, also what is not saved.
    pub made: Vec<Made>,
    /// Files that are open.
    pub saves: Vec<Save>,
    /// New files, which have no document yet.
    pub new: Vec<Save>,
    /// After everything is written.
    pub moves: Vec<Relocation>,
    /// Last of all, as this is the hardest to take back.
    pub deletions: Vec<Deletion>,
    pub trash: Trash,
}

/// Moves a file to the trash. The tests have others.
pub type Trash = Arc<dyn Fn(&Path) -> io::Result<()> + Send + Sync>;

/// A file that gets another place.
#[derive(Clone)]
pub struct Relocation {
    pub from: PathBuf,
    pub to: PathBuf,
    /// Which file it is.
    pub item: (u64, u64),
}

/// A file that goes to the trash if it still has this text.
pub struct Deletion {
    pub path: PathBuf,
    pub expected: Fingerprint,
}

/// What was done together.
pub struct AllSaved {
    pub files: Vec<SavedFile>,
    pub moved: Vec<Relocation>,
    pub deleted: Vec<PathBuf>,
}

/// Why nothing was saved.
pub struct NotSaved {
    /// The file that could not be written.
    pub path: PathBuf,
    /// Another program has changed or created it.
    pub changed: bool,
    pub for_user: String,
    /// Without the folders of the user.
    pub for_model: String,
    /// Files that could not get their old text back, for the model.
    pub left: String,
}

pub struct SavedFile {
    /// None for a new file.
    pub id: Option<Id>,
    pub contents: u64,
    pub path: PathBuf,
    pub print: Fingerprint,
    pub text: Rope,
}

pub enum Done {
    SavedAll {
        dialog: Id,
        number: u64,
        made: Vec<Made>,
        result: Result<AllSaved, NotSaved>,
    },
    Opened {
        request: u64,
        path: PathBuf,
        result: Opened,
    },
    Reloaded {
        id: Id,
        path: PathBuf,
        contents: u64,
        result: Result<(Loaded, Format), LoadError>,
    },
    Saved {
        id: Id,
        contents: u64,
        path: PathBuf,
        result: Result<Fingerprint, SaveError>,
        save_as: bool,
    },
    Exported {
        path: PathBuf,
        text: Rope,
        result: Result<(), SaveError>,
    },
    Checked {
        id: Id,
        path: PathBuf,
        known: Fingerprint,
        found: Fingerprint,
    },
    Completed {
        typed: String,
        names: Vec<String>,
    },
    Copies(Vec<Copy>),
    Claimed {
        id: Option<Id>,
        copy: Copy,
        result: io::Result<(PathBuf, Rope)>,
    },
    /// These files may have changed.
    Changed(Vec<PathBuf>),
    /// Something was added to or removed from these folders.
    FoldersChanged(HashSet<PathBuf>),
    Listed {
        folder: PathBuf,
        result: io::Result<Vec<Entry>>,
    },
    Tree {
        job: TreeJob,
        result: io::Result<()>,
    },
    Replaced {
        number: u64,
        report: Report,
    },
    /// The text of the settings file, if there is one.
    Settings(Result<Option<String>, String>),
    Theme {
        request: u64,
        name: String,
        found: Found,
    },
    Themes(Vec<String>),
    /// The settings file's new text, after a change.
    SettingChanged {
        notice: String,
        result: Result<String, String>,
    },
}

pub enum Opened {
    Folder,
    Already,
    Binary,
    Failed(String),
    Loaded {
        loaded: Box<Loaded>,
        format: Format,
        copies: Vec<Copy>,
        /// The text is a template, not a file.
        template: bool,
    },
}

pub fn start_disk(
    store: Option<Store>,
    report: impl Fn(Done) + Clone + Send + 'static,
) -> Sender<Job> {
    let (sender, jobs) = channel();
    thread::spawn(move || {
        let mut watch = Watch::new(report.clone());
        while let Ok(job) = jobs.recv() {
            if let Job::Watch(wanted) = job {
                // They may have changed since they were loaded.
                report(Done::Changed(watch.set(wanted)));
            } else if let Some(done) = work(job, store.as_ref()) {
                report(done);
            }
        }
    });
    sender
}

/// Reads a file, and finds how it is laid out.
pub fn load(path: &Path) -> Result<(Loaded, Format), LoadError> {
    let loaded = yoke_workspace::load(path)?;
    let format = Format::of(&loaded.text);
    Ok((loaded, format))
}

fn work(job: Job, store: Option<&Store>) -> Option<Done> {
    Some(match job {
        Job::Open {
            request,
            path,
            open,
            accept_binary,
            must_exist,
            template,
        } => {
            let (path, result) = match yoke_workspace::resolve(&path) {
                Ok(real) if must_exist && is_gone(&real) => {
                    (real, Opened::Failed("it is not there any more".into()))
                }
                Ok(real) if open.contains(&real) => (real, Opened::Already),
                Ok(real) => {
                    let result = open_file(&real, accept_binary, template, store);
                    (real, result)
                }
                Err(error) => (path, Opened::Failed(error.to_string())),
            };
            Done::Opened {
                request,
                path,
                result,
            }
        }
        Job::Reload { id, path, contents } => Done::Reloaded {
            id,
            contents,
            result: load(&path),
            path,
        },
        Job::Save(save) => run_save(save, store),
        Job::Export(export) => run_export(export, store),
        Job::SaveAll(all) => save_all(all, store),
        Job::Check { id, path, known } => Done::Checked {
            id,
            known,
            // If it cannot be read, saving will say so.
            found: Fingerprint::of(&path, &known).ok()?,
            path,
        },
        Job::Complete {
            typed,
            path,
            folders_only,
        } => Done::Completed {
            typed,
            names: names(&path, folders_only),
        },
        Job::FindCopies => Done::Copies(store.map(Store::abandoned).unwrap_or_default()),
        Job::Claim { id, copy } => Done::Claimed {
            id,
            result: match store {
                Some(store) => store.claim(&copy),
                None => Err(io::Error::other("no folder for recovery copies")),
            },
            copy,
        },
        Job::DeleteCopy(copy) => {
            if let Some(store) = store
                && let Ok((file, _)) = store.claim(&copy)
            {
                store.remove(&file);
            }
            return None;
        }
        Job::Remember(path) => {
            // If this fails, the next start opens what was opened before.
            let _ = store.map(|store| store.set_last_location(&path));
            return None;
        }
        Job::Watch(_) => return None,
        Job::Finish(done) => {
            let _ = done.send(());
            return None;
        }
        Job::List(folder) => Done::Listed {
            result: tree::list(&folder),
            folder,
        },
        Job::Tree(job) => Done::Tree {
            result: match &job {
                TreeJob::CreateFile(path) => tree::create_file(path),
                TreeJob::CreateFolder(path) => tree::create_folder(path),
                TreeJob::Rename(from, to) => tree::rename(from, to),
                TreeJob::Trash(path) => tree::trash(path),
                TreeJob::Delete(path) => tree::delete(path),
            },
            job,
        },
        Job::FindTheme {
            request,
            folder,
            name,
        } => Done::Theme {
            request,
            found: themes::find(folder.as_deref(), &name),
            name,
        },
        Job::ListThemes(folder) => {
            Done::Themes(folder.map(|f| themes::list(&f)).unwrap_or_default())
        }
        Job::ReadSettings(path) => Done::Settings(config::read(&path)),
        Job::ChangeSetting(change) => Done::SettingChanged {
            result: config::change_setting(
                &change.path,
                change.name,
                &change.value,
                &change.in_use,
                store,
            ),
            notice: change.notice,
        },
        Job::Replace {
            number,
            files,
            query,
            template,
        } => Done::Replaced {
            number,
            report: replace_files(files, &query, &template, store),
        },
    })
}

fn is_gone(path: &Path) -> bool {
    fs::metadata(path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

fn open_file(
    path: &Path,
    accept_binary: bool,
    template: Option<String>,
    store: Option<&Store>,
) -> Opened {
    if path.is_dir() {
        return Opened::Folder;
    }
    let mut loaded = match yoke_workspace::load(path) {
        Ok(loaded) => loaded,
        Err(error) => return Opened::Failed(error.to_string()),
    };
    if loaded.binary && !accept_binary {
        return Opened::Binary;
    }
    let mut from_template = false;
    if let Some(text) = template
        && loaded.print == Fingerprint::Absent
    {
        // Saving would otherwise fail. If this does too, saving will say why.
        let _ = path.parent().map(fs::create_dir_all);
        loaded.text = Rope::from_str(&text);
        from_template = true;
    }
    let copies = store.map(Store::abandoned).unwrap_or_default();
    let here = |copy: &Copy| copy.details.path.as_deref() == Some(path);
    Opened::Loaded {
        // A template may have taken the place of the text.
        format: Format::of(&loaded.text),
        loaded: Box::new(loaded),
        copies: copies.into_iter().filter(here).collect(),
        template: from_template,
    }
}

/// What a file is now, and the folders that were created for it.
fn write(save: &Save, store: Option<&Store>) -> Result<(Fingerprint, Vec<PathBuf>), SaveError> {
    let Save {
        path,
        text,
        bom,
        expected,
        workspace,
        ..
    } = save;
    let saved = save_with_folders(workspace.as_deref(), path, text, *bom, expected, store);
    saved.map(|(saved, folders)| (saved.print, folders))
}

fn elsewhere() -> io::Error {
    io::Error::other("it is not the same file any more")
}

/// Returns the folders that were created for it. Never replaces anything.
fn relocate(
    Relocation {
        from,
        to,
        item: which,
    }: &Relocation,
) -> io::Result<Vec<PathBuf>> {
    // Also if a folder on the way is a link by now.
    if tree::real(from) != *from || item(from) != Some(*which) {
        return Err(elsewhere());
    }
    let folders = create_folders(to.parent().unwrap_or(Path::new("/")))?;
    if let Err(error) = tree::rename(from, to) {
        remove_folders(&folders);
        return Err(error);
    }
    Ok(folders)
}

/// Returns what is needed to write it again.
fn delete(
    Deletion { path, expected }: &Deletion,
    trash: &Trash,
) -> Result<(Loaded, fs::Permissions), SaveError> {
    if tree::real(path) != *path || item(path).is_none() {
        return Err(elsewhere().into());
    }
    let rights = fs::symlink_metadata(path)?.permissions();
    let loaded = yoke_workspace::load(path).map_err(|error| match error {
        LoadError::Io(error) => error,
        error @ LoadError::TooLarge => io::Error::other(error.to_string()),
    })?;
    if !loaded.print.same_text(expected) {
        return Err(SaveError::Changed(loaded.print));
    }
    trash(path)?;
    Ok((loaded, rights))
}

/// Writes a file again that is in the trash, where it stays too. The library
/// for the trash could take it from there, but can leave an empty file here if
/// the trash is on another disk.
fn write_again(
    path: &Path,
    (loaded, rights): (Loaded, fs::Permissions),
    store: Option<&Store>,
) -> Result<(), String> {
    yoke_workspace::save(path, &loaded.text, loaded.bom, &Fingerprint::Absent, store)
        .map_err(|error| error.to_string())?;
    fs::set_permissions(path, rights).map_err(|error| error.to_string())
}

/// If one file cannot be saved, those before it get their old text back, or are
/// removed if they are new. Files that were moved or deleted come back.
fn save_all(all: SaveAll, store: Option<&Store>) -> Done {
    // With what is needed to take each back.
    let mut saved = Vec::new();
    let mut failed = None;
    let open = all.saves.into_iter().map(|save| (Some(save.id), save));
    for (id, save) in open.chain(all.new.into_iter().map(|save| (None, save))) {
        // A tab can have unsaved text, so what is there now is on disk.
        let before = match save.expected {
            Fingerprint::Absent => Ok(None),
            _ => yoke_workspace::load(&save.path).map(|loaded| Some(loaded.text)),
        };
        let before = before.map_err(|error| match error {
            LoadError::Io(error) => SaveError::Io(error),
            error @ LoadError::TooLarge => SaveError::Io(io::Error::other(error.to_string())),
        });
        match before.and_then(|before| Ok((before, write(&save, store)?))) {
            Ok((before, (print, folders))) => saved.push((id, save, before, print, folders)),
            Err(error) => {
                failed = Some(NotSaved {
                    changed: matches!(error, SaveError::Changed(_)),
                    for_user: format!("{}: {error}", save.path.display()),
                    for_model: without_path(&error),
                    left: String::new(),
                    path: save.path,
                });
                break;
            }
        }
    }
    let not_saved = |path: &Path, error: SaveError| NotSaved {
        changed: match &error {
            SaveError::Changed(_) => true,
            SaveError::Io(error) => error.kind() == io::ErrorKind::AlreadyExists,
            _ => false,
        },
        for_user: format!("{}: {error}", path.display()),
        for_model: without_path(&error),
        left: String::new(),
        path: path.to_owned(),
    };
    let (mut moved, mut deleted) = (Vec::new(), Vec::new());
    for relocation in &all.moves {
        if failed.is_some() {
            break;
        }
        match relocate(relocation) {
            Ok(folders) => moved.push((relocation, folders)),
            Err(error) => failed = Some(not_saved(&relocation.from, error.into())),
        }
    }
    for deletion in &all.deletions {
        if failed.is_some() {
            break;
        }
        match delete(deletion, &all.trash) {
            Ok(before) => deleted.push((&deletion.path, before)),
            Err(error) => failed = Some(not_saved(&deletion.path, error)),
        }
    }
    if let Some(why) = &mut failed {
        let name = |path: &Path| {
            let name = path.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        };
        for (path, before) in deleted.drain(..).rev() {
            if let Err(error) = write_again(path, before, store) {
                why.for_user += &format!(". {} is in the trash: {error}", path.display());
                why.left += &format!(". {} is in the trash", name(path));
            }
        }
        for (Relocation { from, to, .. }, folders) in moved.drain(..).rev() {
            if let Err(error) = tree::rename(to, from) {
                why.for_user += &format!(". {} stays moved: {error}", to.display());
                why.left += &format!(". {} stays moved", name(from));
            }
            remove_folders(&folders);
        }
        for (_, save, before, print, folders) in saved.iter().rev() {
            let path = &save.path;
            let result = match before {
                Some(text) => yoke_workspace::save(path, text, save.bom, print, store)
                    .map(drop)
                    .map_err(|error| error.to_string()),
                None => remove(path, print).map_err(|error| error.to_string()),
            };
            remove_folders(folders);
            if let Err(error) = result {
                why.for_user += &format!(". {} stays changed: {error}", path.display());
                why.left += &format!(". {} stays changed", name(path));
            }
        }
    }
    let files = saved.into_iter().map(|(id, save, _, print, _)| SavedFile {
        id,
        contents: save.contents,
        path: save.path,
        print,
        text: save.text,
    });
    Done::SavedAll {
        dialog: all.dialog,
        number: all.number,
        made: all.made,
        result: match failed {
            Some(why) => Err(why),
            None => Ok(AllSaved {
                files: files.collect(),
                moved: moved.into_iter().map(|(moved, _)| moved.clone()).collect(),
                deleted: deleted.into_iter().map(|(path, _)| path.clone()).collect(),
            }),
        },
    }
}

/// Removes a file that was just created, if it is still the same.
fn remove(path: &Path, print: &Fingerprint) -> io::Result<()> {
    if !Fingerprint::of(path, print)?.same_text(print) {
        return Err(io::Error::other("another program has changed it"));
    }
    fs::remove_file(path)
}

/// The message of the system can have a path in it, which is not for a model.
fn without_path(error: &SaveError) -> String {
    match error {
        SaveError::Io(error) | SaveError::Damaged { error, .. }
            if error.kind() != io::ErrorKind::Other =>
        {
            error.kind().to_string()
        }
        SaveError::Damaged { error, .. } => error.to_string(),
        error => error.to_string(),
    }
}

/// Where a path that the user has chosen leads. No other tab may have it.
fn find_target(path: &mut PathBuf, others: &[PathBuf]) -> io::Result<()> {
    *path = yoke_workspace::resolve(path)?;
    if others.contains(path) {
        return Err(io::Error::other("already open in another tab"));
    }
    Ok(())
}

fn run_save(mut save: Save, store: Option<&Store>) -> Done {
    let save_as = save.others.is_some();
    let result = (|| {
        if let Some(others) = &save.others {
            find_target(&mut save.path, others)?;
            if let Some((path, print)) = &save.own
                && *path == save.path
            {
                save.expected = *print;
            }
        }
        Ok(write(&save, store)?.0)
    })();
    Done::Saved {
        id: save.id,
        contents: save.contents,
        path: save.path,
        result,
        save_as,
    }
}

fn run_export(mut export: Export, store: Option<&Store>) -> Done {
    let result = (|| {
        find_target(&mut export.path, &export.open)?;
        let folder = export.workspace.as_deref();
        let (path, text) = (&export.path, &export.text);
        save_with_folders(folder, path, text, false, &export.expected, store)?;
        Ok(())
    })();
    Done::Exported {
        path: export.path,
        text: export.text,
        result,
    }
}

/// The names in a folder that begin like the last part of a path. Folders end
/// with a slash.
fn names(path: &Path, folders_only: bool) -> Vec<String> {
    let text = path.to_string_lossy();
    let (folder, start) = text.rsplit_once('/').unwrap_or((".", &text));
    let folder = if folder.is_empty() { "/" } else { folder };
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            // A name that is not UTF-8 cannot be typed.
            let mut name = entry.file_name().into_string().ok()?;
            let hidden = name.starts_with('.') && !start.starts_with('.');
            if hidden || !name.starts_with(start) {
                return None;
            }
            if entry.path().is_dir() {
                name.push('/');
            } else if folders_only {
                return None;
            }
            Some(name)
        })
        .collect();
    names.sort();
    names
}

/// Watches folders. Watching an open file itself would lose it when another
/// program replaces it.
struct Watch {
    wanted: Arc<Mutex<Watched>>,
    folders: HashSet<PathBuf>,
    watcher: Option<RecommendedWatcher>,
}

impl Watch {
    fn new(report: impl Fn(Done) + Send + 'static) -> Self {
        let wanted = Arc::new(Mutex::new(Watched::default()));
        let shared = Arc::clone(&wanted);
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else { return };
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }
            let wanted = shared.lock().unwrap_or_else(PoisonError::into_inner);
            // Events were lost, so anything may have changed.
            let all = event.need_rescan();
            let changed = wanted.files.iter();
            let changed = changed.filter(|p| all || event.paths.contains(p));
            let changed: Vec<_> = changed.cloned().collect();
            if !changed.is_empty() {
                report(Done::Changed(changed));
            }
            let contents = !matches!(event.kind, EventKind::Modify(ModifyKind::Name(_)))
                && matches!(event.kind, EventKind::Modify(_));
            if contents && !all {
                return;
            }
            let folders = wanted.folders.iter();
            let folders = folders.filter(|folder| {
                all || event
                    .paths
                    .iter()
                    .any(|p| p.parent() == Some(folder.as_path()))
            });
            let folders: HashSet<_> = folders.cloned().collect();
            if !folders.is_empty() {
                report(Done::FoldersChanged(folders));
            }
        });
        Self {
            wanted,
            folders: HashSet::new(),
            // Without it, changes are noticed on changing tabs and on saving.
            watcher: watcher.ok(),
        }
    }

    /// Returns the files that were not watched until now.
    fn set(&mut self, wanted: Watched) -> Vec<PathBuf> {
        let parents = wanted.files.iter().filter_map(|f| f.parent());
        let parents = parents.map(Path::to_owned);
        let folders: HashSet<PathBuf> = parents.chain(wanted.folders.iter().cloned()).collect();
        let mut current = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
        let is_new = |file: &&PathBuf| {
            !current.files.contains(*file)
                || file.parent().is_some_and(|f| !self.folders.contains(f))
        };
        let new = wanted.files.iter().filter(is_new).cloned().collect();
        *current = wanted;
        drop(current);
        let Some(watcher) = &mut self.watcher else {
            return new;
        };
        for folder in self.folders.difference(&folders) {
            let _ = watcher.unwatch(folder);
        }
        // Each is asked for every time: one that was deleted and created again
        // is no longer watched, and one may not exist yet.
        let watched = folders
            .into_iter()
            .filter(|folder| watcher.watch(folder, RecursiveMode::NonRecursive).is_ok());
        self.folders = watched.collect();
        new
    }
}

pub enum Keep {
    /// Replaces the document's copy.
    Text {
        id: Id,
        details: Details,
        text: Rope,
    },
    /// This claimed copy now belongs to the document.
    Adopt { id: Id, file: PathBuf },
    /// The document no longer needs a copy.
    Remove { id: Id },
    /// Answers when everything before it is done.
    Finish(Sender<()>),
}

impl Keep {
    fn id(&self) -> Option<Id> {
        match self {
            Self::Text { id, .. } | Self::Adopt { id, .. } | Self::Remove { id } => Some(*id),
            Self::Finish(_) => None,
        }
    }
}

pub fn start_keeper(store: Store, failed: impl Fn(io::Error) + Send + 'static) -> Sender<Keep> {
    let (sender, jobs) = channel();
    thread::spawn(move || keep(&store, &jobs, failed));
    sender
}

fn keep(store: &Store, jobs: &Receiver<Keep>, failed: impl Fn(io::Error)) {
    let mut files: HashMap<Id, PathBuf> = HashMap::new();
    while let Ok(first) = jobs.recv() {
        let batch: Vec<Keep> = std::iter::once(first).chain(jobs.try_iter()).collect();
        // Skip copies that a later one replaces, to catch up after a slow one.
        let outdated: Vec<bool> = (0..batch.len())
            .map(|i| {
                matches!(batch[i], Keep::Text { .. })
                    && batch[i + 1..].iter().any(|k| k.id() == batch[i].id())
            })
            .collect();
        for (job, outdated) in batch.into_iter().zip(outdated) {
            if outdated {
                continue;
            }
            match job {
                Keep::Text { id, details, text } => {
                    match store.keep_text(&id.to_string(), &details, &text) {
                        Ok(file) => {
                            let old = files.insert(id, file.clone());
                            if let Some(old) = old.filter(|old| *old != file) {
                                store.remove(&old);
                            }
                        }
                        Err(error) => failed(error),
                    }
                }
                Keep::Adopt { id, file } => {
                    if let Some(old) = files.insert(id, file) {
                        store.remove(&old);
                    }
                }
                Keep::Remove { id } => {
                    if let Some(old) = files.remove(&id) {
                        store.remove(&old);
                    }
                }
                Keep::Finish(done) => {
                    let _ = done.send(());
                }
            }
        }
    }
}
