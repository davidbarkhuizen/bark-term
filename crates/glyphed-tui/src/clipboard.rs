use std::env;
use std::io::stdout;

use crossterm::clipboard::CopyToClipboard;
use crossterm::execute;

/// The editor's own clipboard, shared with the desktop where possible.
#[derive(Default)]
pub struct Clipboard {
    pieces: Vec<String>,
    desktop: Option<arboard::Clipboard>,
}

pub fn is_remote() -> bool {
    env::var_os("SSH_CONNECTION").is_some() || env::var_os("SSH_TTY").is_some()
}

impl Clipboard {
    /// Copies, and says what is known to have happened.
    pub fn copy(&mut self, pieces: Vec<String>) -> String {
        let text = pieces.join("\n");
        self.pieces = pieces;
        if is_remote() {
            return match execute!(stdout(), CopyToClipboard::to_clipboard_from(&text)) {
                Ok(()) => "copy sent to terminal".into(),
                Err(e) => format!("copied inside glyphed only: {e}"),
            };
        }
        match self.desktop().and_then(|d| d.set_text(text)) {
            Ok(()) => "copied".into(),
            Err(e) => format!("copied inside glyphed only: {e}"),
        }
    }

    /// What to paste, one piece per cursor if it was copied that way.
    pub fn paste(&mut self) -> Vec<String> {
        if !is_remote()
            && let Ok(text) = self.desktop().and_then(|d| d.get_text())
            && text != self.pieces.join("\n")
        {
            // Another program has copied something since.
            return vec![text];
        }
        self.pieces.clone()
    }

    fn desktop(&mut self) -> Result<&mut arboard::Clipboard, arboard::Error> {
        if self.desktop.is_none() {
            self.desktop = Some(arboard::Clipboard::new()?);
        }
        Ok(self.desktop.as_mut().expect("just set"))
    }
}
