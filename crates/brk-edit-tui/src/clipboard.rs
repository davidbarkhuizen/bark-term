//! The desktop clipboard can be slow to answer, so it has its own thread.

use std::env;
use std::io::{self, stdout};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use brk_edit_core::join;
use crossterm::clipboard::CopyToClipboard;
use crossterm::execute;

/// More than this could hold up a slow connection for a long time.
const LARGEST_FOR_TERMINAL: usize = 1 << 20;

/// The editor's own clipboard, shared with the desktop where possible.
pub struct Clipboard {
    pieces: Vec<String>,
    requests: Sender<Request>,
    finished: Receiver<()>,
}

enum Request {
    Copy(String),
    Paste,
}

pub enum ClipboardReply {
    /// A message about the copy.
    Copied(String),
    /// Pass this to `send_to_terminal`. Only one thread may write there.
    SendToTerminal(String),
    /// What the desktop has, if it could be read.
    Desktop(Option<String>),
}

impl Clipboard {
    pub fn start(reply: impl Fn(ClipboardReply) + Send + 'static) -> Self {
        let (requests, receiver) = channel();
        let (done, finished) = channel();
        thread::spawn(move || {
            serve(&receiver, reply);
            let _ = done.send(());
        });
        Self {
            pieces: Vec::new(),
            requests,
            finished,
        }
    }

    /// Not connected to the desktop.
    pub fn internal() -> Self {
        let (requests, _) = channel();
        let (_, finished) = channel();
        Self {
            pieces: Vec::new(),
            requests,
            finished,
        }
    }

    /// Copying nothing keeps what is there.
    pub fn copy(&mut self, pieces: Vec<String>) {
        if pieces.iter().all(String::is_empty) {
            return;
        }
        let _ = self.requests.send(Request::Copy(join(&pieces, "\n")));
        self.pieces = pieces;
    }

    /// Asks for a `Desktop` reply. Returns false if none will come.
    pub fn ask(&self) -> bool {
        self.requests.send(Request::Paste).is_ok()
    }

    /// What to paste, one piece per cursor if it was copied that way.
    pub fn paste(&self, desktop: Option<String>) -> Vec<String> {
        match desktop {
            // Another program has copied something since.
            Some(text) if text != join(&self.pieces, "\n") => vec![text],
            _ => self.pieces.clone(),
        }
    }

    /// Lets the desktop keep the text after the program ends.
    pub fn close(self) {
        drop(self.requests);
        let _ = self.finished.recv_timeout(Duration::from_secs(1));
    }
}

fn serve(requests: &Receiver<Request>, reply: impl Fn(ClipboardReply)) {
    let mut desktop = None;
    while let Ok(request) = requests.recv() {
        reply(match request {
            Request::Copy(text) if is_remote() => {
                if text.len() > LARGEST_FOR_TERMINAL {
                    ClipboardReply::Copied("copied inside brk-edit only: too large to send".into())
                } else {
                    ClipboardReply::SendToTerminal(text)
                }
            }
            Request::Copy(text) => {
                ClipboardReply::Copied(match connect(&mut desktop).and_then(|d| d.set_text(text)) {
                    Ok(()) => "copied".into(),
                    Err(e) => format!("copied inside brk-edit only: {e}"),
                })
            }
            Request::Paste if is_remote() => ClipboardReply::Desktop(None),
            Request::Paste => {
                ClipboardReply::Desktop(connect(&mut desktop).and_then(|d| d.get_text()).ok())
            }
        });
    }
}

fn connect(
    desktop: &mut Option<arboard::Clipboard>,
) -> Result<&mut arboard::Clipboard, arboard::Error> {
    if desktop.is_none() {
        *desktop = Some(arboard::Clipboard::new()?);
    }
    Ok(desktop.as_mut().expect("just set"))
}

/// Sends a copy with the OSC 52 sequence, which the terminal never confirms.
pub fn send_to_terminal(text: &str) -> io::Result<()> {
    execute!(stdout(), CopyToClipboard::to_clipboard_from(text))
}

/// Whether the user's terminal is on another machine.
pub fn is_remote() -> bool {
    // A tmux session can be left on one machine and joined from another, so
    // the variables it started with say nothing. tmux updates its own.
    if env::var_os("TMUX").is_some() {
        let asked = Command::new("tmux")
            .args(["show-environment", "SSH_CONNECTION"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        if let Ok(answer) = asked {
            return answer.stdout.starts_with(b"SSH_CONNECTION=");
        }
    }
    env::var_os("SSH_CONNECTION").is_some() || env::var_os("SSH_TTY").is_some()
}
