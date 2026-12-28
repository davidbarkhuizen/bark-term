//! The project's folders, shown beside the text.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bark_term_core::Motion;
use bark_term_project::tree::{Entry, Kind};
use bark_term_tui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use bark_term_tui::{Field, printable};

use super::{App, Focus, shown};
use crate::command::{Command, Movement};
use crate::disk::{Job, TreeJob};
use crate::prompt::{Action, Menu, Naming, Prompt};

/// Lets a burst of changes finish before listing a folder again.
const SETTLE: Duration = Duration::from_millis(150);

pub struct Tree {
    pub root: PathBuf,
    pub visible: bool,
    pub rows: Vec<TreeRow>,
    pub chosen: usize,
    pub top: usize,
    pub height: usize,
    listings: HashMap<PathBuf, Vec<Entry>>,
    expanded: HashSet<PathBuf>,
    stale: HashSet<PathBuf>,
    refresh_at: Option<Instant>,
    /// Something new, to choose once it is listed.
    wanted: Option<PathBuf>,
}

pub struct TreeRow {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub kind: Kind,
    pub link: bool,
    pub expanded: bool,
}

impl Tree {
    fn new(root: PathBuf) -> Self {
        Self {
            expanded: HashSet::from([root.clone()]),
            root,
            visible: true,
            rows: Vec::new(),
            chosen: 0,
            top: 0,
            height: 1,
            listings: HashMap::new(),
            stale: HashSet::new(),
            refresh_at: None,
            wanted: None,
        }
    }

    pub fn folders(&self) -> HashSet<PathBuf> {
        self.expanded.clone()
    }

    pub fn due(&self) -> Option<Instant> {
        self.refresh_at
    }

    fn rebuild(&mut self) {
        let chosen = self.rows.get(self.chosen).map(|row| row.path.clone());
        let mut rows = Vec::new();
        self.add_rows(&self.root, 0, &mut rows);
        self.rows = rows;
        let place = |path: &PathBuf| self.rows.iter().position(|row| row.path == *path);
        if let Some(index) = self.wanted.as_ref().and_then(place) {
            self.wanted = None;
            self.chosen = index;
        } else if let Some(index) = chosen.as_ref().and_then(place) {
            self.chosen = index;
        }
        self.chosen = self.chosen.min(self.rows.len().saturating_sub(1));
    }

    fn add_rows(&self, folder: &Path, depth: usize, rows: &mut Vec<TreeRow>) {
        for entry in self.listings.get(folder).into_iter().flatten() {
            let path = folder.join(&entry.name);
            let expanded = self.expanded.contains(&path) && entry.kind == Kind::Folder;
            rows.push(TreeRow {
                path: path.clone(),
                name: printable(&entry.name.to_string_lossy()),
                depth,
                kind: entry.kind,
                link: entry.link,
                expanded,
            });
            if expanded {
                self.add_rows(&path, depth + 1, rows);
            }
        }
    }

    /// Forgets folders that are no longer there.
    fn prune(&mut self, folder: &Path) {
        let Some(entries) = self.listings.get(folder) else {
            return;
        };
        let there = |path: &Path| {
            let Ok(rest) = path.strip_prefix(folder) else {
                return true;
            };
            let Some(first) = rest.components().next() else {
                return true;
            };
            let mut folders = entries.iter().filter(|e| e.kind == Kind::Folder);
            folders.any(|e| e.name == first.as_os_str())
        };
        self.expanded.retain(|path| there(path));
        let gone: Vec<_> = self
            .listings
            .keys()
            .filter(|p| !there(p))
            .cloned()
            .collect();
        for path in gone {
            self.listings.remove(&path);
        }
    }
}

/// Where something in the tree really is, as tabs hold it. If it is a link
/// itself, that is the link and not what it leads to.
fn real(path: &Path) -> PathBuf {
    let folder = path.parent().and_then(|folder| folder.canonicalize().ok());
    match (folder, path.file_name()) {
        (Some(folder), Some(name)) => folder.join(name),
        _ => path.to_owned(),
    }
}

/// The new place of a path that was renamed, or that is inside a renamed folder.
fn moved(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let rest = path.strip_prefix(from).ok()?;
    Some(if rest.as_os_str().is_empty() {
        to.to_owned()
    } else {
        to.join(rest)
    })
}

impl App {
    pub(super) fn open_folder(&mut self, root: PathBuf) {
        self.notice = format!("opened {}", shown(&root));
        self.stop_search();
        self.tree = Some(Tree::new(root.clone()));
        self.focus = Focus::Tree;
        self.watch();
        self.send(Job::List(root));
    }

    pub(super) fn toggle_tree(&mut self) {
        let Some(tree) = &mut self.tree else {
            self.notice = "no project: open a folder with Open File".into();
            return;
        };
        tree.visible = !tree.visible;
        self.focus = if tree.visible {
            Focus::Tree
        } else {
            Focus::Editor
        };
    }

    pub(super) fn listed(&mut self, folder: PathBuf, result: io::Result<Vec<Entry>>) {
        let Some(tree) = &mut self.tree else { return };
        if !tree.expanded.contains(&folder) {
            return;
        }
        match result {
            Ok(entries) => {
                tree.listings.insert(folder.clone(), entries);
                let before = tree.expanded.len();
                tree.prune(&folder);
                let changed = tree.expanded.len() != before;
                tree.rebuild();
                if changed {
                    self.watch();
                }
            }
            Err(error) => {
                tree.listings.remove(&folder);
                if folder != tree.root {
                    tree.expanded.remove(&folder);
                }
                tree.rebuild();
                if error.kind() != io::ErrorKind::NotFound || folder == tree.root {
                    self.notice = format!("cannot list {}: {error}", shown(&folder));
                }
            }
        }
    }

    pub(super) fn folders_changed(&mut self, folders: HashSet<PathBuf>) {
        if let Some(tree) = &mut self.tree {
            tree.stale.extend(folders);
            tree.refresh_at.get_or_insert(Instant::now() + SETTLE);
        }
    }

    pub(super) fn refresh_stale(&mut self) {
        let Some(tree) = &mut self.tree else { return };
        tree.refresh_at = None;
        let expanded = &tree.expanded;
        let stale: Vec<_> = tree
            .stale
            .drain()
            .filter(|f| expanded.contains(f))
            .collect();
        for folder in stale {
            self.send(Job::List(folder));
        }
    }

    pub(super) fn refresh_tree(&mut self) {
        if let Some(tree) = &self.tree {
            for folder in tree.folders() {
                self.send(Job::List(folder));
            }
        }
    }

    // ---- keys and mouse ----

    /// Returns false if the key means nothing here.
    pub(super) fn tree_key(&mut self, command: Command) -> bool {
        let Some(tree) = &mut self.tree else {
            return false;
        };
        let last = tree.rows.len().saturating_sub(1);
        let page = tree.height.saturating_sub(1).max(1);
        let chosen = tree.chosen;
        tree.chosen = match command {
            Command::Move(Movement::Up) => chosen.saturating_sub(1),
            Command::Move(Movement::Down) => (chosen + 1).min(last),
            Command::Move(Movement::PageUp) => chosen.saturating_sub(page),
            Command::Move(Movement::PageDown) => (chosen + page).min(last),
            Command::Move(Movement::Step(Motion::LineStart | Motion::FileStart)) => 0,
            Command::Move(Movement::Step(Motion::LineEnd | Motion::FileEnd)) => last,
            Command::Move(Movement::Step(Motion::Right)) => {
                if tree
                    .rows
                    .get(chosen)
                    .is_some_and(|r| !r.expanded && r.kind == Kind::Folder)
                {
                    self.activate_tree_row();
                }
                return true;
            }
            Command::Move(Movement::Step(Motion::Left)) => {
                let Some(row) = tree.rows.get(chosen) else {
                    return true;
                };
                if row.expanded {
                    self.activate_tree_row();
                    return true;
                }
                // Go to the folder that holds this.
                let depth = row.depth;
                let above = tree.rows[..chosen].iter().rposition(|r| r.depth < depth);
                above.unwrap_or(chosen)
            }
            Command::Newline => {
                self.activate_tree_row();
                return true;
            }
            Command::DeleteRight => {
                self.ask_to_trash(self.tree_choice());
                return true;
            }
            _ => return false,
        };
        true
    }

    /// Opens a file, or opens or closes a folder.
    pub(super) fn activate_tree_row(&mut self) {
        let Some(tree) = &mut self.tree else { return };
        let Some(row) = tree.rows.get(tree.chosen) else {
            return;
        };
        let path = row.path.clone();
        match row.kind {
            Kind::File => {
                self.focus = Focus::Editor;
                self.open(path, false);
            }
            Kind::Folder => {
                if tree.expanded.remove(&path) {
                    tree.rebuild();
                    self.watch();
                } else {
                    tree.expanded.insert(path.clone());
                    // Watch first, so that no change in between is missed.
                    self.watch();
                    self.send(Job::List(path));
                }
            }
            Kind::Loop => self.notice = "this link leads back to a folder above it".into(),
            Kind::Other => self.notice = "this is not a regular file".into(),
        }
    }

    // ---- context menu ----

    /// Opens a menu for the item at this place in the tree, or for the
    /// project folder if there is none.
    pub(super) fn open_menu(&mut self, x: u16, y: u16) {
        let Some(tree) = &mut self.tree else { return };
        let row = tree.top + usize::from(y.saturating_sub(self.places.tree.y));
        let mut commands = vec![
            ("New File", Command::TreeNewFile),
            ("New Folder", Command::TreeNewFolder),
        ];
        // The tree may change while the menu is open, so remember the path
        // and not the row.
        let (path, kind) = if let Some(clicked) = tree.rows.get(row) {
            tree.chosen = row;
            commands.push(("Rename", Command::TreeRename));
            commands.push(("Delete", Command::TreeDelete));
            (clicked.path.clone(), clicked.kind)
        } else {
            (tree.root.clone(), Kind::Folder)
        };
        let action = |command| Action::Tree(command, path.clone(), kind);
        let items = commands.into_iter().map(|(name, c)| (name, action(c)));
        self.focus = Focus::Tree;
        // Until it is drawn, it is nowhere, and an earlier place is wrong.
        self.places.menu = None;
        self.prompt = Some(Prompt::Menu(Menu {
            at: (x, y),
            items: items.collect(),
            chosen: 0,
            top: 0,
        }));
    }

    pub(super) fn mouse_with_menu(&mut self, mouse: MouseEvent) {
        let Some(Prompt::Menu(menu)) = &mut self.prompt else {
            return;
        };
        let MouseEventKind::Down(button) = mouse.kind else {
            return;
        };
        let at = (mouse.column, mouse.row).into();
        let place = self.places.menu.as_ref();
        if let Some(place) = place.filter(|place| place.area.contains(at)) {
            let item = menu.top + usize::from(mouse.row.saturating_sub(place.items.y));
            if button == MouseButton::Left && place.items.contains(at) && item < menu.items.len() {
                menu.chosen = item;
                self.notice.clear();
                self.accept();
            }
            return;
        }
        if button == MouseButton::Right && self.places.tree.contains(at) {
            self.open_menu(mouse.column, mouse.row);
        } else {
            self.prompt = None;
        }
    }

    /// Runs a command from the menu, unless the item has gone meanwhile.
    pub(super) fn act_on_clicked(&mut self, command: Command, path: PathBuf, kind: Kind) {
        let Some(tree) = &self.tree else { return };
        if path != tree.root && !tree.rows.iter().any(|row| row.path == path) {
            self.notice = format!("{} is no longer there", shown(&path));
            return;
        }
        let target = Some((path, kind));
        match command {
            Command::TreeDelete => self.ask_to_trash(target),
            _ => self.ask_tree_name(command, target),
        }
    }

    // ---- changing ----

    pub(super) fn tree_choice(&self) -> Option<(PathBuf, Kind)> {
        let tree = self.tree.as_ref()?;
        let row = tree.rows.get(tree.chosen)?;
        Some((row.path.clone(), row.kind))
    }

    pub(super) fn ask_tree_name(&mut self, command: Command, target: Option<(PathBuf, Kind)>) {
        let Some(root) = self.tree.as_ref().map(|tree| tree.root.clone()) else {
            self.notice = "no project: open a folder with Open File".into();
            return;
        };
        let (naming, label, text) = if command == Command::TreeRename {
            let Some((path, _)) = target else { return };
            let name = path.file_name().unwrap_or_default();
            let Some(name) = name.to_str().map(str::to_owned) else {
                self.notice = "this name is not valid UTF-8, so it cannot be edited here".into();
                return;
            };
            (Naming::Rename(path), "Rename to".to_owned(), name)
        } else {
            let folder = match target {
                Some((path, Kind::Folder)) => path,
                Some((path, _)) => path.parent().map_or(root, Path::to_owned),
                None => root,
            };
            let place = shown(&folder);
            if command == Command::TreeNewFile {
                (
                    Naming::File(folder),
                    format!("New file in {place}"),
                    String::new(),
                )
            } else {
                (
                    Naming::Folder(folder),
                    format!("New folder in {place}"),
                    String::new(),
                )
            }
        };
        self.prompt = Some(Prompt::Name(naming, Field::new(&label, &text)));
    }

    pub(super) fn accept_name(&mut self, naming: Naming, name: &str) {
        if name.is_empty() || name.contains('/') || matches!(name, "." | "..") {
            self.notice = "a name cannot be empty or contain a slash".into();
            return;
        }
        let job = match naming {
            Naming::File(folder) => TreeJob::CreateFile(folder.join(name)),
            Naming::Folder(folder) => TreeJob::CreateFolder(folder.join(name)),
            Naming::Rename(from) => {
                let to = from.with_file_name(name);
                if to == from || self.is_saving_below(&from) {
                    return;
                }
                TreeJob::Rename(from, to)
            }
        };
        self.send(Job::Tree(job));
    }

    /// Moving a file while it is written could leave its tab with the wrong path.
    fn is_saving_below(&mut self, path: &Path) -> bool {
        let path = real(path);
        let mut documents = self.documents.iter();
        let saving = documents.any(|d| {
            let below = d.path.as_ref().is_some_and(|p| p.starts_with(&path));
            below && d.saving.is_some()
        });
        if saving {
            self.notice = "still saving: try again".into();
        }
        saving
    }

    pub(super) fn ask_to_trash(&mut self, target: Option<(PathBuf, Kind)>) {
        let Some((path, kind)) = target else {
            self.notice = "nothing is chosen in the project tree".into();
            return;
        };
        if self.is_saving_below(&path) {
            return;
        }
        let what = if kind == Kind::Folder {
            "the folder "
        } else {
            ""
        };
        self.prompt = Some(Prompt::Choice {
            question: format!("Move {what}{} to the trash?", shown(&path)),
            options: vec![('m', "Move to trash", Action::Trash(path))],
        });
    }

    pub(super) fn tree_changed(&mut self, job: TreeJob, result: io::Result<()>) {
        let path = match &job {
            TreeJob::CreateFile(path) | TreeJob::CreateFolder(path) => path,
            TreeJob::Rename(from, _) => from,
            TreeJob::Trash(path) | TreeJob::Delete(path) => path,
        };
        if let Err(error) = result {
            if let TreeJob::Trash(path) = job {
                self.ask(
                    format!(
                        "The trash cannot be used: {error}. Delete {} forever?",
                        shown(&path)
                    ),
                    vec![('f', "Delete forever", Action::DeleteForever(path))],
                );
            } else {
                self.notice = format!("{}: {error}", shown(path));
            }
            return;
        }
        if let Some(parent) = path.parent() {
            self.send(Job::List(parent.to_owned()));
        }
        match job {
            TreeJob::CreateFile(path) => {
                if let Some(tree) = &mut self.tree {
                    tree.wanted = Some(path.clone());
                }
                self.focus = Focus::Editor;
                self.open(path, false);
            }
            TreeJob::CreateFolder(path) => {
                if let Some(tree) = &mut self.tree {
                    tree.wanted = Some(path);
                }
            }
            TreeJob::Rename(from, to) => self.renamed(&from, &to),
            TreeJob::Trash(path) | TreeJob::Delete(path) => {
                self.notice = format!("deleted {}", shown(&path));
                let path = real(&path);
                for document in &mut self.documents {
                    if document.path.as_ref().is_some_and(|p| p.starts_with(&path)) {
                        document.print = bark_term_project::Fingerprint::Absent;
                        document.gone = true;
                        document.keep_soon(Instant::now());
                    }
                }
            }
        }
    }

    fn renamed(&mut self, from: &Path, to: &Path) {
        let (real_from, real_to) = (real(from), real(to));
        for index in 0..self.documents.len() {
            let document = &mut self.documents[index];
            let path = document.path.as_deref();
            let path = path.and_then(|p| moved(p, &real_from, &real_to));
            if let Some(path) = path {
                document.path = Some(path);
                // The recovery copy must name the new path.
                document.kept = document.kept.map(|_| u64::MAX);
                document.keep_soon(Instant::now());
                self.start_painter(index);
            }
        }
        if let Some(tree) = &mut self.tree {
            tree.wanted = Some(to.to_owned());
            let expanded = tree.expanded.drain();
            let expanded = expanded.map(|p| moved(&p, from, to).unwrap_or(p));
            tree.expanded = expanded.collect();
            let listings = tree.listings.drain();
            let listings = listings.map(|(p, entries)| (moved(&p, from, to).unwrap_or(p), entries));
            tree.listings = listings.collect();
        }
        self.watch();
    }
}
