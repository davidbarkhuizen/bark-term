use std::io::{self, BufWriter, Stdout, Write, stdout};
use std::panic;
use std::thread;

use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
};
use crossterm::style::ResetColor;
use crossterm::terminal::{
    Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use crossterm::{cursor, execute, queue};
use ratatui::Terminal;
use ratatui::backend::{Backend, ClearType as Region, CrosstermBackend, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Rect, Size};
use unicode_width::UnicodeWidthStr;

type Out = BufWriter<Stdout>;

/// Takes over the terminal, and gives it back when dropped or on a panic.
pub struct Session(pub Terminal<Careful<Out>>);

impl Session {
    pub fn start() -> io::Result<Self> {
        enable_raw_mode()?;
        let backend = Careful::new(BufWriter::with_capacity(1 << 16, stdout()));
        let terminal = match Terminal::new(backend) {
            Ok(terminal) => terminal,
            Err(error) => {
                release();
                return Err(error);
            }
        };
        // From here on, dropping the session restores the terminal.
        let session = Self(terminal);
        let owner = thread::current().id();
        let hook = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            // Other threads can fail without ending the program. Their messages
            // would only spoil the screen.
            if thread::current().id() == owner {
                release();
                hook(info);
            }
        }));
        execute!(
            stdout(),
            EnterAlternateScreen,
            EnableBracketedPaste,
            EnableMouseCapture
        )?;
        Ok(session)
    }

    /// Makes the next drawing send the whole screen again.
    pub fn redraw(&mut self) -> io::Result<()> {
        // `Terminal::clear` would ask the terminal where the cursor is, and
        // our own input thread could take the answer.
        let size = self.0.size()?;
        self.0.resize(Rect::from((Position::ORIGIN, size)))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.0.backend_mut().flush();
        release();
    }
}

fn release() {
    let _ = execute!(
        stdout(),
        DisableMouseCapture,
        DisableBracketedPaste,
        LeaveAlternateScreen,
        cursor::Show
    );
    let _ = disable_raw_mode();
}

/// Draws rows again in full where the terminal may disagree about widths.
///
/// Terminals draw some emoji wider or narrower than expected. Sending only the
/// cells that changed would then leave pieces of old ones behind.
pub struct Careful<W: Write> {
    inner: CrosstermBackend<W>,
    /// What each row should show.
    rows: Vec<Vec<Cell>>,
}

impl<W: Write> Careful<W> {
    pub fn new(out: W) -> Self {
        Self {
            inner: CrosstermBackend::new(out),
            rows: Vec::new(),
        }
    }

    fn draw_row(&mut self, y: u16) -> io::Result<()> {
        queue!(
            self.inner,
            cursor::MoveTo(0, y),
            ResetColor,
            Clear(ClearType::UntilNewLine)
        )?;
        let row = &self.rows[usize::from(y)];
        let mut cells = Vec::new();
        let mut x = 0;
        while let Some(cell) = row.get(x) {
            cells.push((x as u16, y, cell));
            if is_uncertain(cell) {
                // Starting again makes the next cell state its position.
                self.inner.draw(cells.drain(..))?;
            }
            x += cell.symbol().width().max(1);
        }
        self.inner.draw(cells.into_iter())
    }
}

fn is_uncertain(cell: &Cell) -> bool {
    let symbol = cell.symbol();
    !symbol.is_ascii() && symbol.chars().nth(1).is_some()
}

impl<W: Write> Backend for Careful<W> {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        let mut plain: Vec<(u16, u16, &Cell)> = Vec::new();
        let mut content = content.peekable();
        let mut again = Vec::new();
        // Cells come row by row.
        while let Some(&(_, y, _)) = content.peek() {
            let index = usize::from(y);
            if self.rows.len() <= index {
                self.rows.resize_with(index + 1, Vec::new);
            }
            let row = &mut self.rows[index];
            let mut uncertain = row.iter().any(is_uncertain);
            let from = plain.len();
            while let Some((x, _, cell)) = content.next_if(|next| next.1 == y) {
                let x_index = usize::from(x);
                if row.len() <= x_index {
                    row.resize(x_index + 1, Cell::EMPTY);
                }
                row[x_index] = cell.clone();
                uncertain |= is_uncertain(cell);
                plain.push((x, y, cell));
            }
            if uncertain {
                plain.truncate(from);
                again.push(y);
            }
        }
        self.inner.draw(plain.into_iter())?;
        again.into_iter().try_for_each(|y| self.draw_row(y))
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.inner.hide_cursor()
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.inner.show_cursor()
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        self.inner.get_cursor_position()
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        self.inner.set_cursor_position(position)
    }

    fn clear(&mut self) -> io::Result<()> {
        self.rows.clear();
        self.inner.clear()
    }

    fn clear_region(&mut self, region: Region) -> io::Result<()> {
        // Only whole-screen clearing is used.
        self.rows.clear();
        self.inner.clear_region(region)
    }

    fn size(&self) -> io::Result<Size> {
        self.inner.size()
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        self.inner.window_size()
    }

    fn flush(&mut self) -> io::Result<()> {
        Backend::flush(&mut self.inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone, Default)]
    struct Shared(Rc<RefCell<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// What is sent when the screen changes from one text to another.
    fn sent(before: &str, after: &str) -> String {
        let out = Shared::default();
        let mut backend = Careful::new(out.clone());
        let area = Rect::new(0, 0, 20, 2);
        let empty = Buffer::empty(area);
        let screen = |text: &str| Buffer::with_lines([format!("{text:<20}"), " ".repeat(20)]);
        let (a, b) = (screen(before), screen(after));
        backend.draw(empty.diff(&a).into_iter()).unwrap();
        out.0.borrow_mut().clear();
        backend.draw(a.diff(&b).into_iter()).unwrap();
        let sent = out.0.borrow().clone();
        String::from_utf8(sent).unwrap()
    }

    #[test]
    fn rows_with_uncertain_widths_are_drawn_again_in_full() {
        let ordinary = sent("abc def", "abx def");
        assert!(
            ordinary.contains('x') && !ordinary.contains("def"),
            "{ordinary:?}"
        );
        let clear = "\x1b[1;1H\x1b[0m\x1b[K";
        for (before, after) in [("ab 🇿🇦 def", "b 🇿🇦 def"), ("ab 🇿🇦 def", "b def")]
        {
            let sent = sent(before, after);
            assert!(sent.contains(clear) && sent.contains("def"), "{sent:?}");
        }
        // The text after the flag is placed, not assumed to follow.
        assert!(sent("a", "b 🇿🇦 def").contains("🇿🇦\x1b[39m\x1b[49m\x1b[59m\x1b[0m\x1b[1;5H"));
    }
}
