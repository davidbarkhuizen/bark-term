use std::io::{self, stdout};
use std::panic;

use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
};
use crossterm::execute;
use ratatui::DefaultTerminal;

/// Takes over the terminal, and gives it back when dropped or on a panic.
pub struct Session(pub DefaultTerminal);

impl Session {
    pub fn start() -> io::Result<Self> {
        let terminal = ratatui::try_init()?;
        // From here on, dropping the session restores the terminal.
        let session = Self(terminal);
        let hook = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            release();
            hook(info);
        }));
        execute!(stdout(), EnableBracketedPaste, EnableMouseCapture)?;
        Ok(session)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        release();
        ratatui::restore();
    }
}

fn release() {
    let _ = execute!(stdout(), DisableMouseCapture, DisableBracketedPaste);
}
