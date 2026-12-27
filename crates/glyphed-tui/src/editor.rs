use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use glyphed_core::{Buffer, Motion, Rope, Selection};
use glyphed_syntax::{Highlights, Language, Request};
use ratatui::layout::Rect;

use crate::clipboard::Clipboard;
use crate::terminal::Session;
use crate::view::View;

enum Message {
    Input(Event),
    InputFailed(io::Error),
    Colours(Highlights),
}

/// Edits a text on screen until the user quits.
pub fn edit(name: &str, rope: Rope, language: Option<Language>) -> io::Result<()> {
    let mut session = Session::start()?;
    let (sender, messages) = channel();
    let mut editor = Editor {
        name: name.to_owned(),
        buffer: Buffer::new(rope),
        view: View::default(),
        clipboard: Clipboard::default(),
        colours: Highlights::default(),
        painter: None,
        asked: None,
        notice: "prototype: saving is disabled. Ctrl+Q quits".into(),
        follow: true,
        quit: false,
    };
    // Draw first; nothing below may delay the first screen.
    editor.draw(&mut session)?;
    if let Some(language) = language {
        let sender = sender.clone();
        editor.painter = Some(glyphed_syntax::spawn(language, move |colours| {
            let _ = sender.send(Message::Colours(colours));
        }));
    }
    thread::spawn(move || read_input(&sender));
    editor.run(&mut session, &messages)
}

fn read_input(sender: &Sender<Message>) {
    loop {
        let (message, failed) = match event::read() {
            Ok(event) => (Message::Input(event), false),
            Err(error) => (Message::InputFailed(error), true),
        };
        if sender.send(message).is_err() || failed {
            return;
        }
    }
}

struct Editor {
    name: String,
    buffer: Buffer,
    view: View,
    clipboard: Clipboard,
    colours: Highlights,
    painter: Option<Sender<Request>>,
    /// The version and bytes that colours were last requested for.
    asked: Option<(u64, std::ops::Range<usize>)>,
    notice: String,
    /// Whether the view should move to show the cursor.
    follow: bool,
    quit: bool,
}

impl Editor {
    fn run(&mut self, session: &mut Session, messages: &Receiver<Message>) -> io::Result<()> {
        while !self.quit {
            self.ask_for_colours();
            // Waits without using the processor, then handles all that is ready.
            let first = messages.recv().map_err(io::Error::other)?;
            for message in std::iter::once(first).chain(messages.try_iter()) {
                match message {
                    Message::Input(event) => self.input(event),
                    Message::InputFailed(error) => return Err(error),
                    Message::Colours(colours) if colours.version == self.buffer.version() => {
                        self.colours = colours;
                    }
                    Message::Colours(_) => {}
                }
            }
            self.draw(session)?;
        }
        Ok(())
    }

    fn draw(&mut self, session: &mut Session) -> io::Result<()> {
        let size = session.0.size()?;
        let area = Rect::new(0, 0, size.width, size.height);
        self.view.follow(&self.buffer, area, self.follow);
        let status = self.status();
        session.0.draw(|frame| {
            self.view.draw(frame, &self.buffer, &self.colours, &status);
        })?;
        Ok(())
    }

    fn status(&self) -> String {
        let rope = self.buffer.rope();
        let head = self.buffer.primary().head;
        let line = rope.char_to_line(head);
        let column = head - rope.line_to_char(line);
        let cursors = match self.buffer.selections().len() {
            1 => String::new(),
            n => format!("  {n} cursors"),
        };
        let long = if self.colours.long_line {
            "  long line: no colours"
        } else {
            ""
        };
        let modified = if self.buffer.version() > 0 { " *" } else { "" };
        format!(
            " {}{modified}  {}:{}{cursors}{long}  {}",
            self.name,
            line + 1,
            column + 1,
            self.notice
        )
    }

    fn ask_for_colours(&mut self) {
        let edits = self.buffer.take_edits();
        for edit in &edits {
            self.colours.adjust(edit);
        }
        let Some(painter) = &self.painter else {
            return;
        };
        let wanted = (self.buffer.version(), self.view.visible_bytes(&self.buffer));
        if self.asked.as_ref() == Some(&wanted) {
            return;
        }
        let request = Request {
            version: wanted.0,
            rope: self.buffer.rope().clone(),
            edits,
            range: wanted.1.clone(),
        };
        if painter.send(request).is_err() {
            self.painter = None;
            self.notice = "highlighting stopped".into();
        }
        self.asked = Some(wanted);
    }

    fn input(&mut self, event: Event) {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                self.notice.clear();
                self.follow = true;
                self.key(key);
            }
            Event::Paste(text) => {
                self.follow = true;
                // Some terminals send CR for every line end in pasted text.
                let text = text.replace("\r\n", "\n").replace('\r', "\n");
                self.buffer.paste(&[text]);
            }
            Event::Mouse(mouse) => self.mouse(mouse),
            _ => {}
        }
    }

    fn mouse(&mut self, mouse: MouseEvent) {
        let at = self.view.position(&self.buffer, mouse.column, mouse.row);
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.buffer.set_selections(vec![Selection::at(at)]);
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                let anchor = self.buffer.primary().anchor;
                self.buffer
                    .set_selections(vec![Selection { anchor, head: at }]);
            }
            MouseEventKind::ScrollUp => {
                self.follow = false;
                self.view.scroll(&self.buffer, -3);
            }
            MouseEventKind::ScrollDown => {
                self.follow = false;
                self.view.scroll(&self.buffer, 3);
            }
            _ => {}
        }
    }

    fn key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let page = self.view.height().saturating_sub(1).max(1);
        let motion = match key.code {
            KeyCode::Left if ctrl || (alt && shift) => Some(Motion::WordLeft),
            KeyCode::Right if ctrl || (alt && shift) => Some(Motion::WordRight),
            KeyCode::Left if !alt => Some(Motion::Left),
            KeyCode::Right if !alt => Some(Motion::Right),
            KeyCode::Up if !alt => Some(Motion::Up(1)),
            KeyCode::Down if !alt => Some(Motion::Down(1)),
            KeyCode::PageUp => Some(Motion::Up(page)),
            KeyCode::PageDown => Some(Motion::Down(page)),
            KeyCode::Home if ctrl => Some(Motion::FileStart),
            KeyCode::End if ctrl => Some(Motion::FileEnd),
            KeyCode::Home => Some(Motion::LineStart),
            KeyCode::End => Some(Motion::LineEnd),
            _ => None,
        };
        if let Some(motion) = motion {
            self.buffer.move_all(motion, shift);
            return;
        }
        match key.code {
            KeyCode::Char('q') if ctrl => self.quit = true,
            KeyCode::Char('z') if ctrl => {
                if !self.buffer.undo() {
                    self.notice = "nothing to undo".into();
                }
            }
            KeyCode::Char('y') if ctrl => {
                if !self.buffer.redo() {
                    self.notice = "nothing to redo".into();
                }
            }
            KeyCode::Char('a') if ctrl => self.buffer.select_all(),
            KeyCode::Char('d') if ctrl => self.buffer.add_next_match(),
            KeyCode::Char('c') if ctrl => {
                self.notice = self.clipboard.copy(self.buffer.copy());
            }
            KeyCode::Char('x') if ctrl => {
                let text = self.buffer.cut();
                self.notice = self.clipboard.copy(text);
            }
            KeyCode::Char('v') if ctrl => {
                let pieces = self.clipboard.paste();
                self.buffer.paste(&pieces);
            }
            KeyCode::Char('s') if ctrl || alt => {
                self.notice = "prototype: saving is disabled".into();
            }
            KeyCode::Up if alt => self.buffer.add_cursor(false),
            KeyCode::Down if alt => self.buffer.add_cursor(true),
            KeyCode::Esc => self.buffer.single_cursor(),
            KeyCode::Backspace => self.buffer.delete(Motion::Left),
            KeyCode::Delete => self.buffer.delete(Motion::Right),
            KeyCode::Enter => self.buffer.insert("\n"),
            KeyCode::Tab => self.buffer.insert("\t"),
            KeyCode::Char(c) if !ctrl && !alt => self.buffer.insert(&c.to_string()),
            _ => {}
        }
    }
}
