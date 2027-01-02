//! Selecting and copying in the messages of a dialog. They are rows that were
//! laid out, not a text that can be edited.

use yoke_core::Motion;
use yoke_tui::Place;
use yoke_tui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::preview::Page;
use super::{App, Focus, WHEEL};
use crate::command::{self, Command, Movement};
use crate::export::{Export, Version, zone};

/// Where the user is in a page.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mark {
    anchor: Place,
    head: Place,
    /// The column that moving up and down tries to keep.
    column: usize,
    /// The arrows move it. Otherwise they scroll.
    pub walks: bool,
}

impl Mark {
    fn at(place: Place) -> Self {
        Self {
            anchor: place,
            head: place,
            column: place.column,
            walks: false,
        }
    }

    /// The first and the last row that it touches.
    pub fn rows(&self) -> (usize, usize) {
        let (one, other) = (self.anchor.row, self.head.row);
        (one.min(other), one.max(other))
    }
}

impl Page {
    /// What is selected, if that is anything.
    pub fn selection(&self) -> Option<(Place, Place)> {
        let Mark { anchor, head, .. } = self.mark?;
        (anchor != head).then(|| (anchor.min(head), anchor.max(head)))
    }

    fn selected(&self) -> Option<String> {
        let (from, to) = self.selection()?;
        Some(self.sheet.text(from, to))
    }

    fn is_on_screen(&self, place: Place) -> bool {
        let height = usize::from(self.area.height);
        (self.top..self.top + height).contains(&place.row)
    }

    /// Where the cursor is on the screen, if the arrows move it.
    pub fn cursor(&self) -> Option<(u16, u16)> {
        let mark = self.mark.filter(|mark| mark.walks)?;
        let head = Some(mark.head).filter(|head| self.is_on_screen(*head))?;
        let last = self.area.width.checked_sub(1)?;
        let x = last.min(head.column as u16);
        Some((self.area.x + x, self.area.y + (head.row - self.top) as u16))
    }

    /// The place under the mouse, or the nearest.
    fn under(&self, x: u16, y: u16) -> Place {
        let row = self.top + usize::from(y.saturating_sub(self.area.y));
        let column = usize::from(x.saturating_sub(self.area.x));
        self.sheet.place(row, column)
    }

    /// Moves the end of the selection, or both ends.
    fn go(&mut self, movement: Movement, extend: bool) {
        let begun = self.selection().is_some();
        let start = self.sheet.place(self.top, 0);
        let mark = self.mark;
        let mark = mark.filter(|mark| begun || self.is_on_screen(mark.head));
        let mut mark = mark.unwrap_or(Mark::at(start));
        let page = command::page(self.area.height.into());
        let row = mark.head.row;
        let row = match movement {
            Movement::Up => row.checked_sub(1),
            Movement::Down => Some(row + 1),
            Movement::PageUp => Some(row.saturating_sub(page)),
            Movement::PageDown => Some(row + page),
            Movement::Step(motion) => {
                mark.head = self.sheet.step(mark.head, motion);
                mark.column = mark.head.column;
                None
            }
        };
        if let Some(row) = row {
            mark.head = self.sheet.place(row, mark.column);
        }
        if movement == Movement::Step(Motion::FileEnd) {
            self.held = None;
        }
        if !extend {
            mark.anchor = mark.head;
        }
        mark.walks = true;
        self.mark = Some(mark);
        self.show_head();
    }

    fn show_head(&mut self) {
        let Some(mark) = self.mark else { return };
        let height = usize::from(self.area.height).max(1);
        let first = (mark.head.row + 1).saturating_sub(height);
        self.top = self.top.clamp(first, mark.head.row.max(first));
        self.keep_inside();
    }
}

impl App {
    /// The messages of the dialog in front, if the keys go there.
    fn messages(&mut self) -> Option<&mut Page> {
        if self.focus != Focus::Preview {
            return None;
        }
        let dialog = self.document().dialog.as_mut()?;
        Some(&mut dialog.page)
    }

    /// Runs a command on the messages. Returns false if it is not for them.
    pub(super) fn select_in_messages(&mut self, command: Command) -> bool {
        let stops = self.is_replying();
        let Some(page) = self.messages() else {
            return false;
        };
        let sideways = |movement| {
            use Motion::{Left, Right, WordLeft, WordRight};
            matches!(
                movement,
                Movement::Step(Left | Right | WordLeft | WordRight)
            )
        };
        match command {
            Command::Copy => match page.selected() {
                Some(text) => self.copy(vec![text]),
                None => self.notice = "nothing is selected in the messages".into(),
            },
            Command::SelectAll => {
                page.mark = Some(Mark {
                    anchor: page.sheet.place(0, 0),
                    head: page.sheet.end(),
                    ..Mark::default()
                });
            }
            Command::Select(movement) => page.go(movement, true),
            Command::Move(movement)
                if sideways(movement) || page.mark.is_some_and(|mark| mark.walks) =>
            {
                page.go(movement, false);
            }
            Command::Cancel
                if !stops && (page.selection().is_some() || page.mark.is_some_and(|m| m.walks)) =>
            {
                page.mark = None;
            }
            _ => return false,
        }
        true
    }

    /// Scrolls the messages while yoke asks about a tool.
    pub(super) fn wheel_in_messages(&mut self, mouse: MouseEvent) {
        let rows = match mouse.kind {
            MouseEventKind::ScrollUp => -WHEEL,
            MouseEventKind::ScrollDown => WHEEL,
            _ => return,
        };
        let at = (mouse.column, mouse.row).into();
        let inside = self.places.preview.is_some_and(|p| p.contains(at));
        if let Some(dialog) = &mut self.document().dialog
            && inside
        {
            dialog.page.scroll(rows);
        }
    }

    /// Goes to the end if the click is on the mark that says there is more.
    pub(super) fn click_on_more(&mut self, mouse: MouseEvent) -> bool {
        let at = (mouse.column, mouse.row).into();
        let clicked = mouse.kind == MouseEventKind::Down(MouseButton::Left)
            && self.places.more.is_some_and(|more| more.contains(at));
        let Some(dialog) = &mut self.document().dialog else {
            return false;
        };
        if clicked {
            dialog.page.go_to_end();
        }
        clicked
    }

    /// Uses the mouse in the messages, or while it selects there.
    pub(super) fn mouse_in_messages(&mut self, mouse: MouseEvent) -> bool {
        let selecting = std::mem::take(&mut self.selecting);
        let (x, y) = (mouse.column, mouse.row);
        let inside = self
            .places
            .preview
            .is_some_and(|p| p.contains((x, y).into()));
        let Some(dialog) = &mut self.document().dialog else {
            return false;
        };
        let page = &mut dialog.page;
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) if inside => {
                page.mark = Some(Mark::at(page.under(x, y)));
                self.focus = Focus::Preview;
                self.selecting = true;
            }
            MouseEventKind::Drag(MouseButton::Left) if selecting => {
                if y < page.area.top() {
                    page.scroll(-1);
                } else if y >= page.area.bottom() {
                    page.scroll(1);
                }
                let y = y.min(page.area.bottom().saturating_sub(1));
                let head = page.under(x, y);
                let mark = page.mark.get_or_insert(Mark::at(head));
                mark.head = head;
                mark.column = head.column;
                self.selecting = true;
            }
            // A link opens only now, as text can be selected from there on.
            MouseEventKind::Up(MouseButton::Left) if selecting => {
                if page.selection().is_none() && inside {
                    self.click_in_preview(x, y);
                }
            }
            MouseEventKind::Down(MouseButton::Right) if inside => {
                self.focus = Focus::Preview;
                self.right_click_in_messages(x, y);
            }
            kind => {
                let wheel = [MouseEventKind::ScrollUp, MouseEventKind::ScrollDown];
                self.selecting = selecting && wheel.contains(&kind);
                return false;
            }
        }
        true
    }

    fn right_click_in_messages(&mut self, x: u16, y: u16) {
        let Some(dialog) = &mut self.document().dialog else {
            return;
        };
        let page = &mut dialog.page;
        let at = page.under(x, y);
        let selected = page.selection();
        if selected.is_none_or(|(from, to)| at < from || at >= to) {
            page.mark = Some(Mark::at(at));
        }
        let items = [
            ("Copy", Command::Copy, page.selection().is_some()),
            ("Copy All", Command::CopyDialog, !dialog.is_empty()),
            ("Export", Command::ExportDialog, !dialog.is_empty()),
        ];
        self.show_commands((x, y), &items);
    }

    pub(super) fn copy_dialog(&mut self) {
        let Some(dialog) = self.need_messages() else {
            return;
        };
        let text = Export::of(dialog.exchanges(), Version::Summary, &zone()).markdown();
        self.copy(vec![text]);
    }
}
