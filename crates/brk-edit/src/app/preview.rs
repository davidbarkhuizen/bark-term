//! The Markdown preview, and following its links.

use std::env;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{self, Stdio};
use std::sync::mpsc::Sender;
use std::thread;

use brk_edit_core::Motion;
use brk_edit_tui::ratatui::layout::Rect;
use brk_edit_tui::{PageRequest, Sheet, Theme, is_remote, printable, start_preview};

use super::{App, Focus, Message};
use crate::command::{Command, Movement, page};
use crate::disk::Id;

/// Larger texts have no preview.
const LARGEST: usize = 10 << 20;

/// Narrower than this, the preview takes the place of the source.
const BESIDE: u16 = 80;

pub struct Preview {
    worker: Sender<PageRequest>,
    /// The version, width, tab width and colours last asked for.
    asked: Option<(u64, u16, usize, Theme)>,
    pub sheet: Sheet,
    pub top: usize,
    pub area: Rect,
    /// The link that `Enter` follows.
    pub link: Option<usize>,
    /// The line of the source that it last scrolled to.
    at: Option<usize>,
}

impl Preview {
    /// Scrolls along with the source.
    pub fn follow(&mut self, line: usize) {
        if self.at != Some(line) && self.sheet.width > 0 {
            self.at = Some(line);
            self.top = self.sheet.row_of(line);
        }
    }

    pub fn scroll(&mut self, rows: isize) {
        self.top = self.top.saturating_add_signed(rows);
        self.keep_inside();
    }

    /// The last rows stay at the bottom.
    pub fn keep_inside(&mut self) {
        let height = usize::from(self.area.height);
        let last = self.sheet.height().saturating_sub(height);
        self.top = self.top.min(last);
    }

    pub fn address(&self) -> Option<&str> {
        self.sheet.links.get(self.link?).map(String::as_str)
    }
}

/// Splits an area into the source and its preview. Either can be missing.
pub fn split(area: Rect, focused: bool) -> (Option<Rect>, Option<Rect>) {
    if area.width >= BESIDE {
        let left = area.width / 2;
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
                sheet: Sheet::default(),
                top: 0,
                area: Rect::ZERO,
                link: None,
                at: None,
            });
        }
        if self.places.text.width < BESIDE {
            self.focus = Focus::Preview;
        }
    }

    /// Asks for the preview that belongs on screen, unless it is there.
    pub fn ask_for_preview(&mut self) {
        let (tab, theme) = (self.settings.tab_width, self.settings.colours());
        let document = self.document();
        let Some(preview) = &mut document.preview else {
            return;
        };
        let wanted = (document.buffer.version(), preview.area.width, tab, theme);
        if preview.area.width == 0 || preview.asked == Some(wanted) {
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
        if let Some(preview) = &mut self.documents[index].preview
            && sheet.version >= preview.sheet.version
        {
            if sheet.width != preview.sheet.width {
                preview.at = None;
            }
            preview.sheet = sheet;
            preview.link = preview.link.filter(|l| *l < preview.sheet.links.len());
        }
    }

    pub(super) fn preview_key(&mut self, command: Command) -> bool {
        let Some(preview) = &mut self.document().preview else {
            return false;
        };
        let height = usize::from(preview.area.height);
        let page = page(height) as isize;
        match command {
            Command::Move(movement) => match movement {
                Movement::Up => preview.scroll(-1),
                Movement::Down => preview.scroll(1),
                Movement::PageUp => preview.scroll(-page),
                Movement::PageDown => preview.scroll(page),
                Movement::Step(Motion::LineStart | Motion::FileStart) => preview.top = 0,
                Movement::Step(Motion::LineEnd | Motion::FileEnd) => preview.scroll(isize::MAX),
                Movement::Step(_) => {}
            },
            Command::Indent | Command::Outdent => {
                let back = command == Command::Outdent;
                let (sheet, top) = (&preview.sheet, preview.top);
                if let Some(link) = sheet.next_link(preview.link, back, top, height) {
                    preview.link = Some(link);
                    let row = sheet.row_of_link(link).unwrap_or(top);
                    if !(top..top + height).contains(&row) {
                        preview.top = row.saturating_sub(height / 2);
                        preview.keep_inside();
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
        if let Some(preview) = &mut self.document().preview {
            let row = preview.top + usize::from(y - preview.area.y);
            let column = usize::from(x - preview.area.x);
            if let Some(link) = preview.sheet.link_at(row, column) {
                preview.link = Some(link);
                self.follow_link();
            }
        }
    }

    fn follow_link(&mut self) {
        let preview = self.document().preview.as_ref();
        let Some(address) = preview.and_then(Preview::address).map(str::to_owned) else {
            return;
        };
        let folder = self.document().path.as_ref();
        let folder = folder.and_then(|path| Some(path.parent()?.to_owned()));
        match target(&address) {
            Target::Web => self.browse(address),
            Target::File(path) => match folder {
                Some(folder) => self.to_open.push_back(folder.join(path)),
                None => self.notice = "save this text to a file to follow its links".into(),
            },
            Target::Other => self.notice = format!("cannot open {}", printable(&address)),
        }
    }

    fn browse(&mut self, address: String) {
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
