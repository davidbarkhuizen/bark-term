//! The workspace's folders, shown beside the text.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use yoke_core::Motion;
use yoke_tui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use yoke_tui::{Field, printable};
use yoke_workspace::tree::{Entry, INTO_ITSELF, Kind, real};

use super::{App, Focus, SAVING, WHEEL, shown, shown_folder};
use crate::command::{Command, Movement};
use crate::config::expand;
use crate::disk::{Job, TreeJob};
use crate::prompt::{Action, Menu, MenuItem, Naming, PathField, Prompt};

/// Lets a burst of changes finish before listing a folder again.
const SETTLE: Duration = Duration::from_millis(150);

/// How long a drag is held at an edge for each row that it scrolls.
const SCROLL: Duration = Duration::from_millis(100);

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
    pub drag: Option<Drag>,
    show_git: bool,
}

/// The left button is held on something in the tree.
pub struct Drag {
    from: PathBuf,
    /// The pointer has left the item, so this is no longer a click.
    begun: bool,
    at: (u16, u16),
    /// The folder it would move to if it were released now.
    pub target: Option<PathBuf>,
    /// That in words, or why it cannot move.
    status: String,
    scroll_at: Option<Instant>,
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
    fn new(root: PathBuf, show_git: bool) -> Self {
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
            drag: None,
            show_git,
        }
    }

    /// Whether a path is a `.git` that is not shown, or is in one.
    fn hides(&self, path: &Path) -> bool {
        !self.show_git && in_git(&self.root, path)
    }

    /// Chooses the folder that holds something hidden, or else the first row.
    fn choose_above(&mut self, path: &Path) {
        let row = |path: &Path| self.rows.iter().position(|row| row.path == path);
        let mut above = path.ancestors().filter(|path| !self.hides(path));
        self.chosen = above.find_map(row).unwrap_or(0);
    }

    /// Forgets what was open in a `.git` that is not shown.
    fn close_hidden(&mut self) {
        if self.show_git {
            return;
        }
        let root = &self.root;
        self.expanded.retain(|path| !in_git(root, path));
        self.wanted.take_if(|path| in_git(root, path));
    }

    /// Returns false if nothing changes.
    fn set_show_git(&mut self, show: bool) -> bool {
        if self.show_git == show {
            return false;
        }
        self.show_git = show;
        let chosen = self.rows.get(self.chosen).map(|row| row.path.clone());
        if let Some(path) = chosen.filter(|path| self.hides(path)) {
            self.choose_above(&path);
        }
        self.close_hidden();
        self.rebuild();
        // Many rows may have gone.
        self.top = self.top.min(self.last_top());
        true
    }

    /// A path as it is in the workspace.
    fn relative(&self, path: &Path) -> String {
        below(&self.root, path)
    }

    pub fn folders(&self) -> HashSet<PathBuf> {
        self.expanded.clone()
    }

    pub fn due(&self) -> Option<Instant> {
        self.refresh_at
    }

    pub fn scroll_due(&self) -> Option<Instant> {
        self.drag.as_ref()?.scroll_at
    }

    pub fn drag_status(&self) -> Option<&str> {
        let drag = self.drag.as_ref().filter(|drag| drag.begun)?;
        Some(&drag.status)
    }

    /// Scrolls without changing which row is chosen.
    fn scroll(&mut self, down: bool, rows: usize) {
        self.top = if down {
            (self.top + rows).min(self.last_top()).max(self.top)
        } else {
            self.top.saturating_sub(rows)
        };
    }

    fn last_top(&self) -> usize {
        self.rows.len().saturating_sub(self.height)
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
        let drag = self.drag.as_ref();
        if drag.is_some_and(|drag| !self.rows.iter().any(|row| row.path == drag.from)) {
            self.drag = None;
        }
    }

    fn add_rows(&self, folder: &Path, depth: usize, rows: &mut Vec<TreeRow>) {
        for entry in self.listings.get(folder).into_iter().flatten() {
            if entry.name == ".git" && !self.show_git {
                continue;
            }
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

fn name(path: &Path) -> String {
    printable(&path.file_name().unwrap_or_default().to_string_lossy())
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

/// A path as it is in a folder.
pub fn below(folder: &Path, path: &Path) -> String {
    match path.strip_prefix(folder) {
        Ok(rest) => printable(&rest.to_string_lossy()),
        Err(_) => shown(path),
    }
}

/// Whether a path below the workspace folder is a `.git`, or is in one.
fn in_git(root: &Path, path: &Path) -> bool {
    let rest = path.strip_prefix(root);
    rest.is_ok_and(|rest| rest.iter().any(|part| part == ".git"))
}

fn hidden_hint() -> String {
    let toggle = Command::ToggleGit.title();
    format!(".git is hidden: to see it, use {toggle}")
}

const LOOP: &str = "this link leads back to a folder above it";

fn no_longer_there(path: &Path) -> String {
    format!("{} is no longer there", shown(path))
}

/// What a question says after the name of a folder with a Git repository
/// directly in it.
fn repository(path: &Path) -> &'static str {
    // Moving or deleting a link leaves the folder that it leads to.
    if path.symlink_metadata().is_ok_and(|item| !item.is_dir()) {
        return "";
    }
    match path.join(".git").symlink_metadata() {
        Ok(git) if git.is_dir() => ", with its Git repository and history,",
        // The history of a submodule or worktree is elsewhere.
        Ok(_) => ", a checkout of a Git repository,",
        Err(error) => match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => "",
            _ => ", which cannot be checked for a Git repository,",
        },
    }
}

impl App {
    pub(super) fn open_folder(&mut self, root: PathBuf) {
        // At the start, it could hide that there is unsaved text to recover.
        if !self.starting || self.notice.is_empty() {
            self.notice = format!("opened {}", shown(&root));
        }
        self.remember(root.clone());
        self.stop_search();
        if self.root().is_some_and(|before| before != root) {
            self.end_all_programs();
        }
        self.tree = Some(Tree::new(root.clone(), self.settings.show_git));
        self.focus = Focus::Tree;
        self.watch();
        self.send(Job::List(root));
    }

    /// The workspace's folder. If there is none, says so.
    pub(super) fn need_workspace(&mut self) -> Option<PathBuf> {
        if self.tree.is_none() {
            let open = Command::Open.title();
            self.notice = format!("no workspace: open a folder with {open}");
        }
        self.root()
    }

    /// What a command in the tree is for. If there is nothing, says so.
    fn need_target(&mut self, target: Option<(PathBuf, Kind)>) -> Option<(PathBuf, Kind)> {
        self.need_workspace()?;
        if target.is_none() {
            self.notice = "nothing is chosen in the workspace tree".into();
        }
        target
    }

    pub(super) fn toggle_tree(&mut self) {
        if self.need_workspace().is_none() {
            return;
        }
        let Some(tree) = &mut self.tree else { return };
        tree.visible = !tree.visible;
        tree.drag = None;
        self.focus = if tree.visible {
            Focus::Tree
        } else {
            Focus::Editor
        };
    }

    /// Shows or hides `.git`, as the settings say.
    pub(super) fn tree_follows_settings(&mut self) {
        let show = self.settings.show_git;
        if self.tree.as_mut().is_some_and(|t| t.set_show_git(show)) {
            self.watch();
            self.drag_again();
        }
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
        self.drag_again();
    }

    /// Something else may be under the pointer now.
    fn drag_again(&mut self) {
        if let Some(at) = self.drag_at() {
            self.drag_to(at);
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
        let chosen = tree.chosen;
        tree.chosen = match command {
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
            Command::Move(movement) => {
                match movement.in_list(chosen, tree.rows.len(), tree.height) {
                    Some(to) => to,
                    None => return false,
                }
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
            Kind::Loop => self.notice = LOOP.into(),
            Kind::Other => self.notice = "this is not a regular file".into(),
        }
    }

    // ---- context menu ----

    /// Opens a menu for the item at this place in the tree, or for the
    /// workspace folder if there is none.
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
            commands.push(("Copy File Path", Command::TreeCopyPath));
            commands.push(("Copy Relative File Path", Command::TreeCopyRelativePath));
            commands.push(("Rename", Command::TreeRename));
            commands.push(("Move", Command::TreeMove));
            commands.push(("Delete", Command::TreeDelete));
            (clicked.path.clone(), clicked.kind)
        } else {
            (tree.root.clone(), Kind::Folder)
        };
        let action = |command| Action::Tree(command, path.clone(), kind);
        let items = commands.into_iter().map(|(name, command)| MenuItem {
            name,
            keys: String::new(),
            action: action(command),
        });
        self.focus = Focus::Tree;
        self.show_menu(Menu::new((x, y), items.collect()));
    }

    /// Runs a command from the menu, unless the item has gone meanwhile.
    pub(super) fn act_on_clicked(&mut self, command: Command, path: PathBuf, kind: Kind) {
        let Some(tree) = &self.tree else { return };
        if path != tree.root && !tree.rows.iter().any(|row| row.path == path) {
            self.notice = if tree.hides(&path) {
                hidden_hint()
            } else {
                no_longer_there(&path)
            };
            return;
        }
        let target = Some((path, kind));
        match command {
            Command::TreeMove => self.ask_where_to_move(target),
            Command::TreeDelete => self.ask_to_trash(target),
            Command::TreeCopyPath | Command::TreeCopyRelativePath => {
                self.copy_path(command, target);
            }
            _ => self.ask_tree_name(command, target),
        }
    }

    /// Copies the whole path, or the part after the workspace folder.
    pub(super) fn copy_path(&mut self, command: Command, target: Option<(PathBuf, Kind)>) {
        let Some((path, _)) = self.need_target(target) else {
            return;
        };
        let root = self.tree.as_ref().map(|tree| &tree.root);
        let path = match root.and_then(|root| path.strip_prefix(root).ok()) {
            Some(inside) if command == Command::TreeCopyRelativePath => inside,
            _ => &path,
        };
        let Some(path) = path.to_str() else {
            self.notice = "this path is not valid UTF-8, so it cannot be copied".into();
            return;
        };
        self.copy(vec![path.to_owned()]);
    }

    // ---- dragging ----

    /// The left button went down on the chosen row.
    pub(super) fn press_in_tree(&mut self, mouse: MouseEvent) {
        let Some(tree) = &mut self.tree else { return };
        if let Some(row) = tree.rows.get(tree.chosen) {
            tree.drag = Some(Drag {
                from: row.path.clone(),
                begun: false,
                at: (mouse.column, mouse.row),
                target: None,
                status: String::new(),
                scroll_at: None,
            });
        }
    }

    /// Returns false if nothing was being dragged.
    pub(super) fn stop_tree_drag(&mut self) -> bool {
        let drag = self.tree.as_mut().and_then(|tree| tree.drag.take());
        drag.is_some_and(|drag| drag.begun)
    }

    fn drag_at(&self) -> Option<(u16, u16)> {
        Some(self.tree.as_ref()?.drag.as_ref()?.at)
    }

    /// Uses the mouse while the button is held on something in the tree.
    /// Returns false if the event still has to be dealt with.
    pub(super) fn mouse_with_tree_drag(&mut self, mouse: MouseEvent) -> bool {
        let Some(held_at) = self.drag_at() else {
            return false;
        };
        let at = (mouse.column, mouse.row);
        match mouse.kind {
            MouseEventKind::Drag(MouseButton::Left) => self.drag_to(at),
            MouseEventKind::Up(MouseButton::Left) => self.drop_at(at),
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                if let Some(tree) = &mut self.tree {
                    tree.scroll(mouse.kind == MouseEventKind::ScrollDown, WHEEL as usize);
                }
                self.drag_to(held_at);
            }
            // The release was missed: tmux does not report one over another pane.
            MouseEventKind::Moved => {
                self.stop_tree_drag();
            }
            MouseEventKind::Down(_) => {
                self.stop_tree_drag();
                return false;
            }
            _ => {}
        }
        true
    }

    /// The row at a place on the screen: none outside the tree, and nothing
    /// in it below the last row.
    fn tree_row_at(&self, at: (u16, u16)) -> Option<Option<&TreeRow>> {
        let area = self.places.tree;
        let tree = self.tree.as_ref()?;
        let row = || tree.rows.get(tree.top + usize::from(at.1 - area.y));
        area.contains(at.into()).then(row)
    }

    /// Works out what a release here would do.
    fn drag_to(&mut self, at: (u16, u16)) {
        let Some(tree) = &self.tree else { return };
        let Some(drag) = &tree.drag else { return };
        let from = drag.from.clone();
        let folder = match self.tree_row_at(at) {
            Some(Some(row)) if row.path == from => {
                if !drag.begun {
                    return;
                }
                None
            }
            Some(Some(row)) => match row.kind {
                Kind::Folder => Some(Ok(row.path.clone())),
                Kind::Loop => Some(Err(LOOP.to_owned())),
                Kind::File | Kind::Other => row.path.parent().map(|p| Ok(p.to_owned())),
            },
            Some(None) => Some(Ok(tree.root.clone())),
            None => None,
        };
        let checked = folder.map(|folder| {
            let folder = folder?;
            self.check_move(&from, &folder)?;
            Ok(folder)
        });
        let (target, status) = match checked {
            Some(Ok(folder)) => {
                let status = format!("move {} to {}", name(&from), self.place(&folder));
                (Some(folder), status)
            }
            Some(Err(why)) => (None, why),
            None => (None, "release here to cancel the move".to_owned()),
        };
        let area = self.places.tree;
        let Some(tree) = &mut self.tree else { return };
        let more = area.contains(at.into())
            && (at.1 == area.y && tree.top > 0
                || at.1 + 1 == area.bottom() && tree.top < tree.last_top());
        if let Some(drag) = &mut tree.drag {
            let next = || Instant::now() + SCROLL;
            *drag = Drag {
                from,
                begun: true,
                at,
                target,
                status,
                scroll_at: more.then(|| drag.scroll_at.unwrap_or_else(next)),
            };
        }
    }

    /// The terminal reports nothing while the pointer is held still.
    pub(super) fn scroll_while_dragging(&mut self, now: Instant) {
        let top = self.places.tree.y;
        let Some(tree) = &mut self.tree else { return };
        let Some(drag) = &mut tree.drag else { return };
        if drag.scroll_at.is_none_or(|due| due > now) {
            return;
        }
        drag.scroll_at = None;
        let at = drag.at;
        tree.scroll(at.1 != top, 1);
        self.drag_to(at);
    }

    fn drop_at(&mut self, at: (u16, u16)) {
        self.drag_to(at);
        let under = self.tree_row_at(at);
        let outside = under.is_none();
        let row = under.flatten().map(|row| row.path.clone());
        let Some(tree) = &mut self.tree else { return };
        let Some(drag) = tree.drag.take() else { return };
        if !drag.begun {
            // An ordinary click, and the pointer is still on the row.
            let index = tree.rows.iter().position(|r| Some(&r.path) == row.as_ref());
            if let Some(index) = index {
                tree.chosen = index;
                self.activate_tree_row();
            }
            return;
        }
        let Some(folder) = drag.target else {
            let cancelled = outside || row.as_ref() == Some(&drag.from);
            self.notice = if cancelled {
                "not moved".into()
            } else {
                drag.status
            };
            return;
        };
        self.ask_to_move(drag.from, folder);
    }

    // ---- moving ----

    /// How to name a folder that something moves to. If a link leads there,
    /// this says where it really is.
    fn place(&self, folder: &Path) -> String {
        let Some(tree) = &self.tree else {
            return shown(folder);
        };
        let real_root = tree.root.canonicalize();
        match (folder.canonicalize(), folder.strip_prefix(&tree.root)) {
            (Ok(real), Ok(rest)) if real_root.is_ok_and(|root| root.join(rest) != real) => {
                shown(&real)
            }
            (_, Ok(rest)) if rest.as_os_str().is_empty() => "the workspace folder".into(),
            _ => tree.relative(folder),
        }
    }

    /// Why something cannot move to a folder, as far as is known beforehand.
    fn check_move(&self, from: &Path, folder: &Path) -> Result<(), String> {
        let real_folder = folder.canonicalize().ok().filter(|f| f.is_dir());
        let Some(real_folder) = real_folder else {
            return Err(no_longer_there(folder));
        };
        let real_from = real(from);
        if real_from.parent() == Some(&real_folder) {
            let place = self.place(folder);
            return Err(format!("{} is already in {place}", name(from)));
        }
        if real_folder.starts_with(&real_from) {
            return Err(INTO_ITSELF.into());
        }
        if self.saves_below(&real_from) {
            return Err(SAVING.into());
        }
        Ok(())
    }

    /// The new path of something that moves to a folder. If it cannot move,
    /// says why.
    fn may_move(&mut self, from: &Path, folder: &Path) -> Option<PathBuf> {
        if let Err(why) = self.check_move(from, folder) {
            self.notice = why;
            return None;
        }
        let to = folder.join(from.file_name()?);
        (!self.is_taken(&to)).then_some(to)
    }

    fn ask_to_move(&mut self, from: PathBuf, folder: PathBuf) {
        let Some(tree) = &self.tree else { return };
        let what = tree.relative(&from) + repository(&from);
        self.prompt = Some(Prompt::Choice {
            question: format!("Move {what} to {}?", self.place(&folder)),
            options: vec![('m', "Move", Action::Move(from, folder))],
        });
    }

    pub(super) fn move_into(&mut self, from: &Path, folder: &Path) {
        // Things may have changed since the question was asked.
        if let Some(to) = self.may_move(from, folder) {
            self.send(Job::Tree(TreeJob::Rename(from.to_owned(), to)));
        }
    }

    pub(super) fn ask_where_to_move(&mut self, target: Option<(PathBuf, Kind)>) {
        let Some((from, _)) = self.need_target(target) else {
            return;
        };
        let folder = from.parent().map(shown_folder).unwrap_or_default();
        let label = format!("Move {} to folder", name(&from));
        self.prompt = Some(Prompt::Move(from, PathField::new(&label, &folder)));
    }

    /// A typed path, which may start at the workspace folder.
    pub(super) fn in_workspace(&self, typed: &str) -> PathBuf {
        let path = expand(typed);
        match &self.tree {
            Some(tree) => tree.root.join(path),
            None => path,
        }
    }

    pub(super) fn accept_move(&mut self, from: &Path, typed: &str) {
        let Some(tree) = &self.tree else { return };
        if typed.is_empty() {
            self.notice = "not moved: type a folder".into();
            return;
        }
        let path = self.in_workspace(typed);
        let real = path.canonicalize().ok().filter(|path| path.is_dir());
        let (Some(real), Ok(root)) = (real, tree.root.canonicalize()) else {
            self.notice = format!("there is no folder {}", shown(&path));
            return;
        };
        if !real.starts_with(&root) {
            self.notice = format!("{} is not in the workspace", shown(&real));
            return;
        }
        // Keep to the path in the tree, which may go through a link.
        let plain = !path.components().any(|part| part == Component::ParentDir);
        let folder = if plain && path.starts_with(&tree.root) {
            path.components().collect()
        } else {
            real
        };
        if repository(from).is_empty() {
            self.move_into(from, &folder);
        } else if self.may_move(from, &folder).is_some() {
            self.ask_to_move(from.to_owned(), folder);
        }
    }

    // ---- changing ----

    pub(super) fn tree_choice(&self) -> Option<(PathBuf, Kind)> {
        let tree = self.tree.as_ref()?;
        let row = tree.rows.get(tree.chosen)?;
        Some((row.path.clone(), row.kind))
    }

    pub(super) fn ask_tree_name(&mut self, command: Command, target: Option<(PathBuf, Kind)>) {
        let Some(root) = self.need_workspace() else {
            return;
        };
        let (naming, label, text) = if command == Command::TreeRename {
            let Some((path, _)) = self.need_target(target) else {
                return;
            };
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
                if to == from || self.is_saving_below(&from) || self.is_taken(&to) {
                    return;
                }
                TreeJob::Rename(from, to)
            }
        };
        self.send(Job::Tree(job));
    }

    /// Moving a file while it is written could leave its tab with the wrong path.
    fn is_saving_below(&mut self, path: &Path) -> bool {
        let saving = self.saves_below(&real(path));
        if saving {
            self.notice = SAVING.into();
        }
        saving
    }

    /// Two tabs must not share a file, and one may have no file there yet.
    fn is_taken(&mut self, to: &Path) -> bool {
        let real = real(to);
        // If there is something, renaming fails and says so.
        let taken = real.symlink_metadata().is_err()
            && self
                .documents
                .iter()
                .any(|d| d.path.as_ref().is_some_and(|p| p.starts_with(&real)));
        if taken {
            self.notice = format!("{} is already open in another tab", shown(to));
        }
        taken
    }

    fn saves_below(&self, real: &Path) -> bool {
        self.documents.iter().any(|d| {
            let below = d.path.as_ref().is_some_and(|p| p.starts_with(real));
            below && d.saving.is_some()
        })
    }

    pub(super) fn ask_to_trash(&mut self, target: Option<(PathBuf, Kind)>) {
        let Some((path, kind)) = self.need_target(target) else {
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
            question: format!(
                "Move {what}{}{} to the trash?",
                shown(&path),
                repository(&path)
            ),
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
                        "The trash cannot be used: {error}. Delete {}{} forever?",
                        shown(&path),
                        repository(&path)
                    ),
                    vec![('f', "Delete forever", Action::DeleteForever(path))],
                );
            } else {
                let to = match &job {
                    TreeJob::Rename(_, to) => to,
                    _ => path,
                };
                let exists = error.kind() == io::ErrorKind::AlreadyExists;
                let hidden = exists && self.tree.as_ref().is_some_and(|tree| tree.hides(to));
                self.notice = match (&job, &self.tree) {
                    (TreeJob::Rename(..), Some(tree)) if exists => {
                        format!("{} already exists", tree.relative(to))
                    }
                    _ => format!("{}: {error}", shown(path)),
                };
                if hidden {
                    self.notice += ", but is hidden";
                }
            }
            return;
        }
        if let Some(parent) = path.parent() {
            self.send(Job::List(parent.to_owned()));
        }
        match job {
            TreeJob::CreateFile(path) => {
                self.choose_once_listed(path.clone());
                self.focus = Focus::Editor;
                self.open(path, false);
            }
            TreeJob::CreateFolder(path) => {
                self.choose_once_listed(path);
            }
            TreeJob::Rename(from, to) => {
                self.renamed(&from, &to);
                if let Some(folder) = to.parent().filter(|f| from.parent() != Some(f)) {
                    self.notice = format!("moved {} to {}", name(&to), self.place(folder));
                    self.send(Job::List(folder.to_owned()));
                } else if self.tree.as_ref().is_some_and(|tree| tree.hides(&to)) {
                    self.notice = hidden_hint();
                }
            }
            TreeJob::Trash(path) | TreeJob::Delete(path) => {
                self.notice = format!("deleted {}", shown(&path));
                let path = real(&path);
                for document in &mut self.documents {
                    if document.path.as_ref().is_some_and(|p| p.starts_with(&path)) {
                        document.file_deleted(Instant::now());
                    }
                }
            }
        }
    }

    /// Chooses something new, or says that it is hidden.
    fn choose_once_listed(&mut self, path: PathBuf) {
        let Some(tree) = &mut self.tree else { return };
        if tree.hides(&path) {
            tree.wanted = None;
            self.notice = hidden_hint();
        } else {
            tree.wanted = Some(path);
        }
    }

    /// The tabs of a file or folder go along with it.
    pub(super) fn tabs_follow(&mut self, from: &Path, to: &Path) {
        let (real_from, real_to) = (real(from), real(to));
        for index in 0..self.documents.len() {
            let document = &mut self.documents[index];
            let path = document.path.as_deref();
            let path = path.and_then(|p| moved(p, &real_from, &real_to));
            if let Some(path) = path {
                let old = document.path.replace(path);
                if document.saving.is_some() && document.moved_from.is_none() {
                    // That save was asked for with the old path.
                    document.moved_from = old;
                }
                // The recovery copy must name the new path.
                document.copy_is_outdated();
                document.keep_soon(Instant::now());
                self.start_painter(index);
            }
        }
    }

    fn renamed(&mut self, from: &Path, to: &Path) {
        self.tabs_follow(from, to);
        if let Some(tree) = &mut self.tree {
            let row = |path: &Path| tree.rows.iter().position(|row| row.path == path);
            let folder = to.parent().unwrap_or(&tree.root);
            let open = |index: usize| tree.rows[index].expanded;
            if tree.hides(to) {
                tree.wanted = None;
                tree.choose_above(to);
            } else if folder == tree.root || row(folder).is_some_and(open) {
                tree.wanted = Some(to.to_owned());
            } else {
                // Its new folder is closed, so choose that, or what hides it.
                tree.wanted = None;
                if let Some(index) = folder.ancestors().find_map(row) {
                    tree.chosen = index;
                }
            }
            let expanded = tree.expanded.drain();
            let expanded = expanded.map(|p| moved(&p, from, to).unwrap_or(p));
            tree.expanded = expanded.collect();
            let listings = tree.listings.drain();
            let listings = listings.map(|(p, entries)| (moved(&p, from, to).unwrap_or(p), entries));
            tree.listings = listings.collect();
            tree.close_hidden();
        }
        self.watch();
    }
}
