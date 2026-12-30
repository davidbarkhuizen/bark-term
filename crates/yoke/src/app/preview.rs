//! The Markdown preview, and following its links.

use std::env;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{self, Stdio};
use std::sync::mpsc::Sender;
use std::thread;

use yoke_core::Motion;
use yoke_tui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use yoke_tui::ratatui::layout::Rect;
use yoke_tui::{Extent, PageRequest, Sheet, Theme, folded, is_remote, printable, start_preview};

use super::messages::Mark;
use super::project::Destination;
use super::{App, Focus, Message};
use crate::command::{self, Command, Movement};
use crate::disk::Id;
use crate::prompt::{Action, Prompt};

/// Larger texts have no preview.
const LARGEST: usize = 10 << 20;

/// Narrower than this, the preview takes the place of the source.
const BESIDE: u16 = 80;

/// The fewest columns of the source, and of the preview with its edge.
const NARROWEST: u16 = 20;

/// How far a command moves the edge.
const STEP: u16 = 4;

pub struct Preview {
    worker: Sender<PageRequest>,
    /// The version, width, tab width and colours last asked for.
    asked: Option<(u64, u16, usize, Theme)>,
    pub page: Page,
    /// The line of the source that it last scrolled to.
    at: Option<usize>,
}

/// Rows of text with links, of which some are on screen.
#[derive(Default)]
pub struct Page {
    pub sheet: Sheet,
    pub top: usize,
    /// By the user, and not to follow a source.
    pub scrolled: bool,
    pub area: Rect,
    /// The column of its scroll bar, if it has one.
    pub bar: Option<Rect>,
    /// The link that `Enter` follows.
    pub link: Option<usize>,
    /// Only in the messages of a dialog.
    pub mark: Option<Mark>,
}

impl Preview {
    /// Scrolls along with the source, unless the user has scrolled the
    /// preview since that last moved.
    pub fn follow(&mut self, line: usize) {
        if self.page.sheet.width == 0 {
            return;
        }
        if self.at != Some(line) {
            self.at = Some(line);
            self.page.scrolled = false;
        }
        if !self.page.scrolled {
            self.page.top = self.page.sheet.row_of(line);
        }
    }

    /// It has not scrolled to any line yet.
    pub fn is_new(&self) -> bool {
        self.at.is_none()
    }

    /// The source got other lines on screen because its area changed. The
    /// user did not scroll it, so that is no reason to follow.
    pub fn source_moved(&mut self, from: usize, to: usize) {
        if self.page.scrolled && self.at == Some(from) {
            self.at = Some(to);
        }
    }
}

impl Page {
    pub fn show(&mut self, sheet: Sheet) {
        // In other rows, it would select another text.
        let same = |mark: &Mark| {
            let (from, to) = mark.rows();
            self.sheet.same_rows(&sheet, from, to)
        };
        self.mark = self.mark.filter(same);
        self.sheet = sheet;
        self.link = self.link.filter(|l| *l < self.sheet.links.len());
    }

    /// Puts it in a pane, with a scroll bar in the last column. That is there
    /// even if all rows fit, as they could need it in one column less.
    pub fn place(&mut self, pane: Rect) {
        let width = u16::from(pane.width > 1);
        self.area = Rect {
            width: pane.width - width,
            ..pane
        };
        self.bar = (width > 0).then_some(Rect {
            x: self.area.right(),
            width,
            ..pane
        });
        self.keep_inside();
    }

    fn extent(&self) -> Extent {
        let last = self.last_top();
        let above = self.top.min(last);
        Extent {
            above: above as f64,
            on: f64::from(self.area.height),
            below: (last - above) as f64,
        }
    }

    /// The handle of the scroll bar, or none if all rows are visible.
    pub fn handle(&self) -> Option<Rect> {
        let bar = self.bar?;
        let (start, height) = self.extent().handle(bar.height)?;
        Some(Rect {
            y: bar.y + start,
            height,
            ..bar
        })
    }

    /// Scrolls so that the handle starts at a row of the screen.
    pub fn move_handle(&mut self, y: u16) {
        let start = y.saturating_sub(self.area.y);
        if let Some(above) = self.extent().above_at(self.area.height, start) {
            self.top = above.round() as usize;
            self.scrolled = true;
        }
    }

    pub fn scroll(&mut self, rows: isize) {
        self.top = self.top.saturating_add_signed(rows);
        self.scrolled = true;
        self.keep_inside();
    }

    fn last_top(&self) -> usize {
        let height = usize::from(self.area.height);
        self.sheet.height().saturating_sub(height)
    }

    /// The last rows stay at the bottom.
    pub fn keep_inside(&mut self) {
        self.top = self.top.min(self.last_top());
    }

    pub fn is_at_end(&self) -> bool {
        self.top >= self.last_top()
    }

    pub fn address(&self) -> Option<&str> {
        self.sheet.links.get(self.link?).map(String::as_str)
    }
}

/// The edge between a source and its preview, the same for every tab.
pub struct Edge {
    /// The columns of the source, of how many. It keeps its share when the
    /// window changes.
    share: (u16, u16),
    /// Which of its columns the mouse holds.
    held: Option<u16>,
    /// The mouse is on it.
    pointed: bool,
}

impl Default for Edge {
    fn default() -> Self {
        Self {
            share: (1, 2),
            held: None,
            pointed: false,
        }
    }
}

impl Edge {
    /// How many columns of an area the source gets.
    fn left(&self, width: u16) -> u16 {
        let (left, of) = self.share;
        let left = u32::from(width) * u32::from(left) / u32::from(of);
        within(left as u16, width)
    }

    fn move_to(&mut self, left: u16, width: u16) {
        self.share = (within(left, width), width);
    }

    pub fn let_go(&mut self) {
        self.held = None;
        self.pointed = false;
    }

    /// Whether to show that it can be moved.
    pub fn stands_out(&self) -> bool {
        self.pointed || self.held.is_some()
    }

    /// Splits an area into the source and its preview. Either can be missing.
    pub fn split(&self, area: Rect, focused: bool) -> (Option<Rect>, Option<Rect>) {
        if area.width >= BESIDE {
            let left = self.left(area.width);
            let source = Rect {
                width: left,
                ..area
            };
            let preview = Rect {
                x: area.x + left,
                width: area.width - left,
                ..area
            };
            (Some(source), Some(preview))
        } else if focused {
            (None, Some(area))
        } else {
            (Some(area), None)
        }
    }
}

/// Leaves enough for both sides. There is an edge only from `BESIDE` columns.
fn within(left: u16, width: u16) -> u16 {
    left.clamp(NARROWEST, width.max(BESIDE) - NARROWEST)
}

impl App {
    pub(super) fn toggle_preview(&mut self) {
        let showing = self.places.preview.is_some();
        let document = self.document();
        if document.preview.is_some() && showing {
            document.preview = None;
            self.focus = Focus::Editor;
            return;
        }
        if document.buffer.rope().len_bytes() > LARGEST {
            self.notice = "no preview: the text is over 10 MB".into();
            return;
        }
        if document.preview.is_none() {
            let (id, sender) = (document.id, self.sender.clone());
            let worker = start_preview(move |sheet| {
                let _ = sender.send(Message::Preview(id, sheet));
            });
            self.document().preview = Some(Preview {
                worker,
                asked: None,
                page: Page::default(),
                at: None,
            });
        }
        if self.places.text.width < BESIDE {
            self.focus = Focus::Preview;
        }
    }

    /// Moves the edge by a command. To no side is back to the middle.
    pub(super) fn move_edge(&mut self, right: Option<bool>) {
        if self.places.edge.is_none() {
            self.notice = "the preview is not beside the text".into();
            return;
        }
        let width = self.places.text.width;
        let left = self.edge.left(width);
        match right {
            Some(true) => self.edge.move_to(left + STEP, width),
            Some(false) => self.edge.move_to(left - STEP, width),
            None => self.edge.share = Edge::default().share,
        }
    }

    /// Uses the mouse if it is for the edge. The end of a drag may never be
    /// reported, so anything but dragging on and the wheel ends it.
    pub(super) fn mouse_on_edge(&mut self, mouse: MouseEvent) -> bool {
        let held = self.edge.held.take();
        let edge = self.places.edge;
        let over = edge.filter(|edge| edge.contains((mouse.column, mouse.row).into()));
        self.edge.pointed = over.is_some()
            && matches!(
                mouse.kind,
                MouseEventKind::Moved | MouseEventKind::Up(MouseButton::Left)
            );
        match (mouse.kind, held) {
            (MouseEventKind::Down(MouseButton::Left), _) => {
                let Some(edge) = over else { return false };
                self.edge.held = Some(mouse.column - edge.x);
                // Its end may not have been reported either.
                self.selecting = false;
            }
            (MouseEventKind::Drag(MouseButton::Left), Some(column)) if edge.is_some() => {
                let area = self.places.text;
                let left = mouse.column.saturating_sub(area.x + column);
                self.edge.move_to(left, area.width);
                self.edge.held = held;
            }
            (MouseEventKind::ScrollUp | MouseEventKind::ScrollDown, _) => {
                self.edge.held = held;
                return false;
            }
            (MouseEventKind::Up(MouseButton::Left), Some(_)) => {}
            _ => return false,
        }
        true
    }

    /// Asks for the preview that belongs on screen, unless it is there.
    pub fn ask_for_preview(&mut self) {
        let (tab, theme) = (self.settings.tab_width, self.theme);
        let document = self.document();
        let Some(preview) = &mut document.preview else {
            return;
        };
        let width = preview.page.area.width;
        let wanted = (document.buffer.version(), width, tab, theme);
        if width == 0 || preview.asked == Some(wanted) {
            return;
        }
        let rope = document.buffer.rope().clone();
        if rope.len_bytes() > LARGEST {
            document.preview = None;
            self.focus = Focus::Editor;
            self.notice = "preview closed: the text is over 10 MB".into();
            return;
        }
        preview.asked = Some(wanted);
        let request = PageRequest {
            version: wanted.0,
            rope,
            width: wanted.1,
            tab,
            theme,
        };
        if preview.worker.send(request).is_err() {
            document.preview = None;
            self.focus = Focus::Editor;
            self.notice = "the preview stopped working".into();
        }
    }

    pub(super) fn previewed(&mut self, id: Id, sheet: Sheet) {
        let Some(index) = self.index(id) else { return };
        let focused = self.focus == Focus::Preview && index == self.current;
        if let Some(preview) = &mut self.documents[index].preview
            && sheet.version >= preview.page.sheet.version
        {
            let page = &mut preview.page;
            if sheet.width != page.sheet.width && (focused || page.scrolled) {
                page.top = sheet.same_place(&page.sheet, page.top);
            }
            page.show(sheet);
        }
    }

    pub(super) fn preview_key(&mut self, command: Command) -> bool {
        let Some(page) = self.document().page() else {
            return false;
        };
        let height = usize::from(page.area.height);
        let far = command::page(height) as isize;
        match command {
            Command::Move(movement) => match movement {
                Movement::Up => page.scroll(-1),
                Movement::Down => page.scroll(1),
                Movement::PageUp => page.scroll(-far),
                Movement::PageDown => page.scroll(far),
                Movement::Step(Motion::LineStart | Motion::FileStart) => page.scroll(isize::MIN),
                Movement::Step(Motion::LineEnd | Motion::FileEnd) => page.scroll(isize::MAX),
                Movement::Step(_) => {}
            },
            Command::Indent | Command::Outdent => {
                let back = command == Command::Outdent;
                let (sheet, top) = (&page.sheet, page.top);
                if let Some(link) = sheet.next_link(page.link, back, top, height) {
                    page.link = Some(link);
                    let row = sheet.row_of_link(link).unwrap_or(top);
                    if !(top..top + height).contains(&row) {
                        page.top = row.saturating_sub(height / 2);
                        page.scrolled = true;
                        page.keep_inside();
                    }
                }
            }
            Command::Newline => self.follow_link(),
            _ => return false,
        }
        true
    }

    pub(super) fn click_in_preview(&mut self, x: u16, y: u16) {
        self.focus = Focus::Preview;
        if let Some(page) = self.document().page() {
            // The area is that of the last drawing, perhaps of another tab.
            let row = page.top + usize::from(y.saturating_sub(page.area.y));
            let column = usize::from(x.saturating_sub(page.area.x));
            if let Some(link) = page.sheet.link_at(row, column) {
                page.link = Some(link);
                self.follow_link();
            }
        }
    }

    fn follow_link(&mut self) {
        let page = self.document().page();
        let Some(address) = page.and_then(|page| page.address().map(str::to_owned)) else {
            return;
        };
        if let Some(dialog) = &mut self.document().dialog
            && let Some(number) = folded(&address)
        {
            dialog.fold(number);
            return;
        }
        let (folder, why) = if self.document().dialog.is_some() {
            let root = self.tree.as_ref().map(|tree| tree.root.clone());
            (root, "open a project to follow links to its files")
        } else {
            let path = self.document().path.as_ref();
            let folder = path.and_then(|path| Some(path.parent()?.to_owned()));
            (folder, "save this text to a file to follow its links")
        };
        match target(&address) {
            // A misled model could put what it has read into an address.
            Target::Web if self.used_tools() => {
                self.prompt = Some(Prompt::Choice {
                    question: format!("Open {}?", printable(&address)),
                    options: vec![('o', "Open", Action::Browse(address))],
                });
            }
            Target::Web => self.browse(address),
            Target::File(path) => match folder {
                Some(folder) => {
                    let path = folder.join(path);
                    if let Some(line) = line(&address) {
                        self.destination = Some(Destination::line(path.clone(), line));
                    }
                    self.to_open.push_back(path);
                }
                None => self.notice = why.into(),
            },
            Target::Other => self.notice = format!("cannot open {}", printable(&address)),
        }
    }

    pub(super) fn browse(&mut self, address: String) {
        self.notice = "opening the browser".into();
        let sender = self.sender.clone();
        // Both checking for a connection and starting a browser can be slow.
        thread::spawn(move || {
            if !open_browser(&address) {
                let _ = sender.send(Message::NoBrowser(address));
            }
        });
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Target {
    Web,
    File(PathBuf),
    Other,
}

fn target(address: &str) -> Target {
    if let Some((scheme, _)) = address.split_once(':')
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        // Others could make the desktop run any program.
        return match &*scheme.to_ascii_lowercase() {
            "http" | "https" | "mailto" => Target::Web,
            _ => Target::Other,
        };
    }
    let path = address.split(['#', '?']).next().unwrap_or("");
    // Two slashes start the name of a server.
    if path.is_empty() || address.starts_with("//") {
        return Target::Other;
    }
    Target::File(OsString::from_vec(decoded(path)).into())
}

/// The line in an address such as `a.rs#L12`, counting from 0.
fn line(address: &str) -> Option<usize> {
    let line = address.split_once("#L")?.1.parse::<usize>().ok()?;
    line.checked_sub(1)
}

/// Replaces codes such as `%20`.
fn decoded(path: &str) -> Vec<u8> {
    let mut bytes = path.as_bytes().iter();
    let mut all = Vec::new();
    while let Some(&byte) = bytes.next() {
        let code = bytes.as_slice().get(..2).filter(|_| byte == b'%');
        let code = code.and_then(|code| {
            let digit = |c: u8| char::from(c).to_digit(16);
            Some((digit(code[0])? * 16 + digit(code[1])?) as u8)
        });
        if code.is_some() {
            bytes.nth(1);
        }
        all.push(code.unwrap_or(byte));
    }
    all
}

/// Returns false if there is no browser that the user would see.
fn open_browser(address: &str) -> bool {
    let set = |name| env::var_os(name).is_some_and(|value| !value.is_empty());
    // Without a display, a text browser could start in this terminal.
    if is_remote() || !(set("WAYLAND_DISPLAY") || set("DISPLAY")) {
        return false;
    }
    let status = process::Command::new("xdg-open")
        .arg(address)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Closing this terminal must not close the browser.
        .process_group(0)
        .status();
    status.is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_sorted_by_what_opens_them() {
        for web in ["https://a.b/c#d", "HTTP://a.b", "mailto:a@b.c"] {
            assert_eq!(target(web), Target::Web, "{web}");
        }
        for (address, path) in [
            ("a.md", "a.md"),
            ("../b/c%20d.md#part", "../b/c d.md"),
            ("100%.md", "100%.md"),
            ("%zz%4", "%zz%4"),
            ("-option", "-option"),
            ("a/b:c", "a/b:c"),
        ] {
            assert_eq!(target(address), Target::File(path.into()), "{address}");
        }
        for other in ["#part", "", "javascript:x", "file:///etc/passwd", "//a.b/c"] {
            assert_eq!(target(other), Target::Other, "{other}");
        }
    }
}
