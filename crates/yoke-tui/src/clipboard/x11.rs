//! Offers copied text to other programs by X11.
//!
//! `arboard` 3.7.0 can do this too, but it offers formats that it then refuses.
//! GNOME has no Wayland interface for this, and passes on what X11 programs
//! offer, so that Wayland programs such as Brave could paste nothing.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::{Connection, RequestConnection};
use x11rb::errors::{ReplyError, ReplyOrIdError};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, SELECTION_NOTIFY_EVENT,
    SelectionNotifyEvent, SelectionRequestEvent, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE};

/// How long a clipboard manager may take to fetch the text at the end.
const HANDOVER: Duration = Duration::from_millis(300);

/// How long the desktop may take to notice a copy, and to fetch it for itself.
const NOTICE: Duration = Duration::from_millis(150);

/// What a request needs besides the text.
const OVERHEAD: usize = 1024;

x11rb::atom_manager! {
    Atoms: AtomCookies {
        CLIPBOARD,
        CLIPBOARD_MANAGER,
        SAVE_TARGETS,
        TARGETS,
        UTF8_STRING,
        LOWER: b"text/plain;charset=utf-8",
        UPPER: b"text/plain;charset=UTF-8",
        YOKE,
    }
}

impl Atoms {
    /// The names of UTF-8 text. All of them are offered, and all are answered.
    fn text(&self) -> [u32; 3] {
        [self.UTF8_STRING, self.LOWER, self.UPPER]
    }
}

struct Shared {
    connection: RustConnection,
    atoms: Atoms,
    window: u32,
    text: Mutex<Arc<str>>,
}

pub struct Offer {
    shared: Arc<Shared>,
    /// A clipboard manager has fetched the text, or there is none.
    handed_over: Receiver<()>,
    copied: Instant,
}

impl Offer {
    /// `display` is that of the environment if there is none here.
    pub fn new(display: Option<&str>) -> Result<Self, String> {
        let (connection, screen) = x11rb::connect(display).map_err(|e| e.to_string())?;
        let shared = Shared::new(connection, screen).map_err(|e| e.to_string())?;
        let shared = Arc::new(shared);
        let (sender, handed_over) = channel();
        let answering = shared.clone();
        thread::spawn(move || answering.answer_all(&sender));
        Ok(Self {
            shared,
            handed_over,
            copied: Instant::now(),
        })
    }

    /// Whether the X server still answers.
    pub fn works(&self) -> bool {
        self.shared.is_owner().is_ok()
    }

    pub fn set(&mut self, text: String) -> Result<(), String> {
        let shared = &*self.shared;
        if text.len() + OVERHEAD > shared.connection.maximum_request_bytes() {
            return Err("too large for the clipboard".into());
        }
        *shared.text.lock().unwrap_or_else(PoisonError::into_inner) = text.into();
        self.copied = Instant::now();
        match shared.take() {
            Ok(true) => Ok(()),
            Ok(false) => Err("another program holds the clipboard".into()),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Lets the desktop keep the text.
    fn hand_over(&self) -> Result<(), ReplyError> {
        let shared = &*self.shared;
        if !shared.is_owner()? {
            return Ok(());
        }
        let atoms = &shared.atoms;
        shared.connection.convert_selection(
            shared.window,
            atoms.CLIPBOARD_MANAGER,
            atoms.SAVE_TARGETS,
            atoms.YOKE,
            CURRENT_TIME,
        )?;
        shared.connection.flush()?;
        let _ = self.handed_over.recv_timeout(HANDOVER);
        thread::sleep(NOTICE.saturating_sub(self.copied.elapsed()));
        Ok(())
    }
}

impl Drop for Offer {
    fn drop(&mut self) {
        let _ = self.hand_over();
        // This ends the other thread too.
        let _ = self.shared.connection.destroy_window(self.shared.window);
        let _ = self.shared.connection.flush();
    }
}

impl Shared {
    fn new(connection: RustConnection, screen: usize) -> Result<Self, ReplyOrIdError> {
        let atoms = Atoms::new(&connection)?.reply()?;
        let window = connection.generate_id()?;
        let root = connection.setup().roots[screen].root;
        connection
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_ONLY,
                COPY_FROM_PARENT,
                &CreateWindowAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
            )?
            .check()?;
        Ok(Self {
            connection,
            atoms,
            window,
            text: Mutex::new("".into()),
        })
    }

    fn take(&self) -> Result<bool, ReplyError> {
        let clipboard = self.atoms.CLIPBOARD;
        self.connection
            .set_selection_owner(self.window, clipboard, CURRENT_TIME)?
            .check()?;
        self.is_owner()
    }

    fn is_owner(&self) -> Result<bool, ReplyError> {
        let owner = self.connection.get_selection_owner(self.atoms.CLIPBOARD)?;
        Ok(owner.reply()?.owner == self.window)
    }

    /// Until the window is gone, or the connection.
    fn answer_all(&self, handed_over: &Sender<()>) {
        while let Ok(event) = self.connection.wait_for_event() {
            match event {
                // The other program may have gone. That is not a reason to stop.
                Event::SelectionRequest(request) => drop(self.answer(&request)),
                Event::SelectionNotify(_) => drop(handed_over.send(())),
                Event::DestroyNotify(gone) if gone.window == self.window => return,
                _ => {}
            }
        }
    }

    fn answer(&self, request: &SelectionRequestEvent) -> Result<(), ReplyError> {
        let (atoms, target, to) = (&self.atoms, request.target, request.requestor);
        // Old programs do not say where to put it.
        let property = if request.property == NONE {
            target
        } else {
            request.property
        };
        let replace = PropMode::REPLACE;
        let done = if request.selection != atoms.CLIPBOARD {
            false
        } else if target == atoms.TARGETS {
            let [first, second, third] = atoms.text();
            let all = [first, second, third, atoms.TARGETS, atoms.SAVE_TARGETS];
            self.connection
                .change_property32(replace, to, property, AtomEnum::ATOM, &all)?
                .check()
                .is_ok()
        } else if atoms.text().contains(&target) {
            let text = self.text.lock();
            let text = text.unwrap_or_else(PoisonError::into_inner).clone();
            self.connection
                .change_property8(replace, to, property, target, text.as_bytes())?
                .check()
                .is_ok()
        } else {
            false
        };
        let answer = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: to,
            selection: request.selection,
            target,
            property: if done { property } else { NONE },
        };
        let mask = EventMask::NO_EVENT;
        self.connection
            .send_event(false, to, mask, answer)?
            .check()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};

    /// An X server without a screen, so that the user's clipboard stays as it is.
    struct Server(Child, String);

    impl Server {
        fn start() -> Option<Self> {
            let mut command = Command::new("Xvfb");
            // Without the last, it starts anew when nobody is connected, and drops who
            // connects just then.
            command.args(["-displayfd", "1", "-nolisten", "tcp", "-noreset"]);
            command.stdout(Stdio::piped()).stderr(Stdio::null());
            let mut child = command.spawn().ok()?;
            let mut number = String::new();
            let mut output = BufReader::new(child.stdout.take()?);
            output.read_line(&mut number).ok()?;
            Some(Self(child, format!(":{}", number.trim())))
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// What another program gets for a format.
    fn ask(display: &str, format: &str) -> Option<Vec<u8>> {
        let (connection, screen) = x11rb::connect(Some(display)).unwrap();
        let other = Shared::new(connection, screen).unwrap();
        let connection = &other.connection;
        let format = connection.intern_atom(false, format.as_bytes()).unwrap();
        let format = format.reply().unwrap().atom;
        let atoms = &other.atoms;
        connection
            .convert_selection(
                other.window,
                atoms.CLIPBOARD,
                format,
                atoms.YOKE,
                CURRENT_TIME,
            )
            .unwrap();
        connection.flush().unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            assert!(Instant::now() < end, "no answer");
            match connection.poll_for_event().unwrap() {
                Some(Event::SelectionNotify(answer)) if answer.property == NONE => return None,
                Some(Event::SelectionNotify(_)) => {
                    let all = u32::MAX / 4;
                    let value = connection
                        .get_property(true, other.window, atoms.YOKE, AtomEnum::ANY, 0, all)
                        .unwrap();
                    return Some(value.reply().unwrap().value);
                }
                Some(_) => {}
                None => thread::sleep(Duration::from_millis(2)),
            }
        }
    }

    #[test]
    fn every_format_that_is_offered_is_answered() {
        let Some(server) = Server::start() else {
            assert!(std::env::var_os("CI").is_none(), "Xvfb is missing");
            eprintln!("not tested: Xvfb is missing");
            return;
        };
        let display = &server.1;
        assert_eq!(ask(display, "UTF8_STRING"), None);
        let mut offer = Offer::new(Some(display)).unwrap();
        for text in ["ä€ 😀\nline 2\r\n", "another", &"long ".repeat(200_000)] {
            offer.set(text.into()).unwrap();
            let offered = ask(display, "TARGETS").unwrap();
            let offered: Vec<_> = offered
                .chunks(4)
                .map(|atom| u32::from_ne_bytes(atom.try_into().unwrap()))
                .collect();
            let shared = &offer.shared;
            for atom in shared.atoms.text() {
                assert!(offered.contains(&atom));
                let name = shared.connection.get_atom_name(atom).unwrap();
                let name = String::from_utf8(name.reply().unwrap().name).unwrap();
                let got = ask(display, &name);
                assert!(got.as_deref() == Some(text.as_bytes()), "{name}");
            }
            assert_eq!(ask(display, "image/png"), None);
        }
        let most = offer.shared.connection.maximum_request_bytes();
        assert!(offer.set("x".repeat(most)).is_err());
        // What was there is still there.
        assert_eq!(ask(display, "UTF8_STRING").unwrap().len(), 1_000_000);

        // Another program copies something, and yoke does so again.
        let mut other = Offer::new(Some(display)).unwrap();
        other.set("other".into()).unwrap();
        assert_eq!(ask(display, "UTF8_STRING").unwrap(), b"other");
        offer.set("mine".into()).unwrap();
        assert_eq!(ask(display, "UTF8_STRING").unwrap(), b"mine");
        assert!(offer.works());
        let start = Instant::now();
        drop(offer);
        assert!(start.elapsed() < Duration::from_secs(1));
        assert_eq!(ask(display, "UTF8_STRING"), None);

        drop(server);
        assert!(!other.works() && other.set("late".into()).is_err());
    }
}
