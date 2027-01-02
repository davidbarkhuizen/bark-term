//! Runs the real program in a pseudo-terminal.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpListener;
use std::num::NonZero;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{LocalModes, Winsize, tcgetattr, tcsetwinsize};
use yoke_test::folder;

struct Screen {
    parser: vt100::Parser,
    bytes: Vec<u8>,
}

struct Editor {
    child: Child,
    terminal: Option<File>,
    /// Kept open so that the terminal's settings can be read at the end.
    inside: File,
    screen: Arc<Mutex<Screen>>,
}

const ROWS: u16 = 12;
const COLUMNS: u16 = 80;

fn size(count: u16) -> NonZero<u16> {
    NonZero::new(count).unwrap()
}

fn parser() -> vt100::Parser {
    vt100::Parser::new(size(ROWS), size(COLUMNS), 0)
}

impl Editor {
    fn start(folder: &Path, files: &[&str]) -> Self {
        Self::start_with(folder, files, None)
    }

    fn start_with(folder: &Path, files: &[&str], variable: Option<(&str, &str)>) -> Self {
        let master =
            openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC).unwrap();
        grantpt(&master).unwrap();
        unlockpt(&master).unwrap();
        let name = ptsname(&master, Vec::new()).unwrap();
        let open = || {
            let path = name.to_str().unwrap();
            let mut options = File::options();
            let options = options.read(true).write(true);
            // Not our own controlling terminal.
            std::os::unix::fs::OpenOptionsExt::custom_flags(options, 0o400);
            options.open(path).unwrap()
        };
        let inside = open();
        let mut command = Command::new("setsid");
        command
            .arg("--ctty")
            .arg(env!("CARGO_BIN_EXE_yoke"))
            .args(files)
            .current_dir(folder)
            .env("HOME", folder)
            .env_remove("XDG_DATA_HOME")
            .env("XDG_STATE_HOME", folder.join("state"))
            .env("XDG_CONFIG_HOME", folder.join("config"))
            .env("TERM", "xterm-256color")
            // Keeps the tests away from the real desktop clipboard.
            .env("SSH_TTY", "test")
            .env_remove("TMUX")
            .stdin(Stdio::from(open()))
            .stdout(Stdio::from(open()))
            .stderr(Stdio::from(open()));
        if variable.is_some_and(|(name, _)| name == "DISPLAY") {
            // As on a desktop, but with nothing real in reach.
            let path = std::env::var("PATH").unwrap();
            command
                .env("PATH", format!("{}/bin:{path}", folder.display()))
                .env_remove("WAYLAND_DISPLAY")
                .env_remove("SSH_CONNECTION")
                .env_remove("SSH_TTY");
        }
        if let Some((name, value)) = variable {
            command.env(name, value);
        }
        if variable.is_some_and(|(name, _)| name == "TMUX") {
            let path = std::env::var("PATH").unwrap();
            command.env("PATH", format!("{}/bin:{path}", folder.display()));
        }
        let size = Winsize {
            ws_row: ROWS,
            ws_col: COLUMNS,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        tcsetwinsize(&master, size).unwrap();
        let child = command.spawn().unwrap();
        let screen = Arc::new(Mutex::new(Screen {
            parser: parser(),
            bytes: Vec::new(),
        }));
        let terminal = File::from(master);
        let mut reader = terminal.try_clone().unwrap();
        let shared = Arc::downgrade(&screen);
        thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(count @ 1..) = reader.read(&mut bytes) {
                let Some(screen) = shared.upgrade() else {
                    return;
                };
                let mut screen = screen.lock().unwrap();
                screen.parser.process(&bytes[..count]);
                screen.bytes.extend_from_slice(&bytes[..count]);
            }
        });
        let editor = Self {
            child,
            terminal: Some(terminal),
            inside,
            screen,
        };
        editor.shows(" 1 ");
        editor
    }

    fn text(&self) -> String {
        self.screen.lock().unwrap().parser.screen().contents()
    }

    #[track_caller]
    fn shows(&self, wanted: &str) {
        self.wait(wanted, || self.text().contains(wanted));
    }

    #[track_caller]
    fn wait(&self, what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < end, "no {what:?} in:\n{}", self.text());
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        self.terminal.as_mut().unwrap().write_all(bytes).unwrap();
    }

    fn signal(&self, signal: Signal) {
        let pid = Pid::from_child(&self.child);
        kill_process(pid, signal).unwrap();
    }

    #[track_caller]
    fn ends(&mut self) -> ExitStatus {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < end, "still running:\n{}", self.text());
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The terminal is as it was before the program started.
    #[track_caller]
    fn restored(&self) {
        let modes = tcgetattr(&self.inside).unwrap().local_modes;
        assert!(modes.contains(LocalModes::ICANON | LocalModes::ECHO));
        // The reader may still be catching up.
        let end = Instant::now() + Duration::from_secs(5);
        for sequence in ["\x1b[?1049l", "\x1b[?2004l", "\x1b[?1000l", "\x1b[?25h"] {
            loop {
                let screen = self.screen.lock().unwrap();
                let sent = String::from_utf8_lossy(&screen.bytes).contains(sequence);
                drop(screen);
                if sent {
                    break;
                }
                assert!(Instant::now() < end, "{sequence:?} was not sent");
                thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn copies(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder.join("state/yoke"));
    let paths = entries.into_iter().flatten().map(|e| e.unwrap().path());
    let paths = paths.filter(|path| !path.ends_with("last-location"));
    paths.collect()
}

/// Longer than the wait before an unexpected question can be answered.
fn pause() {
    thread::sleep(Duration::from_millis(700));
}

#[test]
fn edits_saves_resizes_and_quits() {
    let folder = folder(&[("a.txt", "one\n")]);
    let mut editor = Editor::start(folder.path(), &["a.txt"]);
    editor.shows("1 one");
    editor.shows("window too small: enlarge to 80x24");
    editor.send(b"new \x13");
    editor.shows("saved");
    assert_eq!(
        fs::read_to_string(folder.path().join("a.txt")).unwrap(),
        "new one\n"
    );
    let small = Winsize {
        ws_row: 5,
        ws_col: 40,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    {
        let mut screen = editor.screen.lock().unwrap();
        screen.parser.screen_mut().set_size(size(5), size(40));
        tcsetwinsize(editor.terminal.as_ref().unwrap(), small).unwrap();
    }
    // It was too small before as well, so the message was seen then.
    pause();
    let screen = editor.text();
    let last = screen.lines().last().unwrap();
    assert!(
        screen.lines().count() == 5 && last.contains("1:5"),
        "{screen}"
    );
    editor.send(b"\x11");
    assert!(editor.ends().success());
    editor.restored();
    assert!(copies(folder.path()).is_empty());
}

#[test]
fn the_last_location_opens_again_also_from_the_launcher() {
    // Not in the folder of temporary files, as those are not opened again.
    let folder = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    fs::write(folder.path().join("a.txt"), "some text\n").unwrap();
    fs::create_dir(folder.path().join("work")).unwrap();
    fs::write(folder.path().join("work/inside.txt"), "").unwrap();
    for (given, seen) in [("a.txt", "1 some text"), ("work", "inside.txt")] {
        let mut editor = Editor::start(folder.path(), &[given]);
        editor.send(b"\x11");
        assert!(editor.ends().success());
        for arguments in [&[][..], &["--"]] {
            let mut editor = Editor::start(folder.path(), arguments);
            editor.shows(seen);
            editor.send(b"\x11");
            assert!(editor.ends().success());
        }
    }
}

#[test]
fn the_first_start_creates_settings_and_quitting_keeps_a_change() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("config/yoke/settings.toml");
    let mut editor = Editor::start(folder.path(), &[]);
    editor.shows("untitled");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("theme = \"terminal\"") && text.contains("soft-wrap = true"));
    // The palette, the command and quitting, all at once.
    editor.send(b"\x10soft wrap\r\x11");
    assert!(editor.ends().success());
    let changed = fs::read_to_string(&file).unwrap();
    assert_eq!(
        changed,
        text.replace("soft-wrap = true", "soft-wrap = false")
    );
}

#[test]
fn copies_have_the_line_ends_of_the_setting() {
    for (settings, sent) in [
        ("", "b25lCnR3bwo="),
        ("copy-line-ends = \"windows\"", "b25lDQp0d28NCg=="),
    ] {
        for text in ["one\ntwo\n", "one\r\ntwo\r\n"] {
            let folder = folder(&[("a.txt", text), ("config/yoke/settings.toml", settings)]);
            let mut editor = Editor::start(folder.path(), &["a.txt"]);
            editor.shows("1 one");
            editor.send(b"\x01\x03");
            editor.shows("copy sent to terminal");
            let screen = editor.screen.lock().unwrap();
            let bytes = String::from_utf8_lossy(&screen.bytes).into_owned();
            assert!(bytes.contains(&format!("\x1b]52;c;{sent}")), "{bytes:?}");
        }
    }
}

#[test]
fn a_paste_in_tmux_gets_the_line_ends_that_were_copied() {
    let tmux = "#!/bin/sh
case $1 in
list-buffers) printf '9 buffer1\\n7 buffer0\\n';;
show-buffer) printf 'a\\r\\n\\r\\nb\\n';;
*) echo SSH_CONNECTION=test;;
esac
";
    let folder = folder(&[("a.txt", ""), ("bin/tmux", tmux)]);
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    fs::set_permissions(folder.path().join("bin/tmux"), mode).unwrap();
    let mut editor = Editor::start_with(folder.path(), &["a.txt"], Some(("TMUX", "test")));
    editor.shows("a.txt");
    // The keys after it wait until tmux has answered.
    editor.send(b"\x1b[200~a\r\r\r\rb\r\x1b[201~end\x13");
    editor.shows("saved");
    let text = fs::read_to_string(folder.path().join("a.txt")).unwrap();
    assert_eq!(text, "a\n\nb\nend");
}

#[test]
fn the_rest_of_a_broken_paste_is_never_typed() {
    let folder = folder(&[("a.txt", "")]);
    let mut editor = Editor::start(folder.path(), &["a.txt"]);
    editor.send(b"\x1b[200~one\rtwo");
    editor.shows("the paste broke off");
    editor.send(b" three\rfour\x1b[201~end\x13");
    editor.shows("saved");
    let text = fs::read_to_string(folder.path().join("a.txt")).unwrap();
    assert_eq!(text, "one\ntwoend");
}

#[test]
fn signals_restore_the_terminal_and_keep_the_text() {
    for signal in [Signal::HUP, Signal::TERM, Signal::INT] {
        let folder = folder(&[("a.txt", "one\n")]);
        let mut editor = Editor::start(folder.path(), &["a.txt"]);
        editor.shows("1 one");
        editor.send(b"unsaved ");
        editor.shows("unsaved one");
        // At once, before a copy is due.
        editor.signal(signal);
        assert!(editor.ends().signal().is_none());
        editor.restored();
        assert_eq!(copies(folder.path()).len(), 1, "{signal:?}");
        assert_eq!(
            fs::read_to_string(folder.path().join("a.txt")).unwrap(),
            "one\n"
        );
    }
}

#[test]
fn losing_the_terminal_keeps_the_text() {
    let folder = folder(&[("a.txt", "one\n")]);
    let mut editor = Editor::start(folder.path(), &["a.txt"]);
    editor.shows("1 one");
    editor.send(b"unsaved ");
    editor.shows("unsaved one");
    // The reader holds a copy of this, so ask it to stop as well.
    editor.terminal = None;
    editor.screen = Arc::new(Mutex::new(Screen {
        parser: parser(),
        bytes: Vec::new(),
    }));
    // Causes some output, which wakes the reader.
    tcsetwinsize(
        &editor.inside,
        Winsize {
            ws_row: 9,
            ws_col: 50,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    editor.ends();
    assert_eq!(copies(folder.path()).len(), 1);
}

#[test]
fn text_survives_being_killed_and_is_offered_again() {
    let folder = folder(&[("a.txt", "one\n")]);
    let mut editor = Editor::start(folder.path(), &["a.txt"]);
    editor.shows("1 one");
    // Keep typing: a copy is still due at least every 10 seconds, and 2
    // seconds after the last edit.
    editor.send(b"unsaved ");
    thread::sleep(Duration::from_secs(2));
    editor.signal(Signal::KILL);
    editor.ends();
    assert_eq!(copies(folder.path()).len(), 1);

    let mut editor = Editor::start(folder.path(), &["a.txt"]);
    editor.shows("[r] Restore");
    pause();
    editor.send(b"r");
    editor.shows("unsaved one");
    editor.send(b"\x13");
    editor.shows("saved");
    editor.send(b"\x11");
    editor.ends();
    assert_eq!(
        fs::read_to_string(folder.path().join("a.txt")).unwrap(),
        "unsaved one\n"
    );
    assert!(copies(folder.path()).is_empty());
}

#[test]
fn a_crash_restores_the_terminal_and_keeps_the_text() {
    let folder = folder(&[("a.txt", "one\n")]);
    let variable = Some(("YOKE_TEST_PANIC", "1"));
    let mut editor = Editor::start_with(folder.path(), &["a.txt"], variable);
    editor.shows("1 one");
    editor.send(b"unsaved \x10");
    editor.shows("Command:");
    editor.send(b"redraw\r");
    assert!(!editor.ends().success());
    editor.restored();
    assert_eq!(copies(folder.path()).len(), 1);
    editor.shows("Unsaved text was kept");
}

#[test]
fn two_editors_do_not_lose_each_others_text() {
    let folder = folder(&[("a.txt", "one\n")]);
    let mut first = Editor::start(folder.path(), &["a.txt"]);
    first.shows("1 one");
    first.send(b"first ");
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(copies(folder.path()).len(), 1);
    // The first is still running, so its copy is not offered.
    let mut second = Editor::start(folder.path(), &["a.txt"]);
    second.shows("1 one");
    assert!(!second.text().contains("Restore"));
    second.send(b"second ");
    second.send(b"\x13");
    second.shows("saved");
    first.shows("changed on disk");
    first.send(b"\x13");
    first.shows("was changed by another program");
    assert_eq!(
        fs::read_to_string(folder.path().join("a.txt")).unwrap(),
        "second one\n"
    );
}

#[test]
fn shortcuts_in_pieces_never_type_text() {
    let folder = folder(&[("a.txt", "some words\nand more\n"), ("b.txt", "b\n")]);
    let mut editor = Editor::start(folder.path(), &["a.txt"]);
    editor.shows("1 some");
    let sequences: [&[u8]; 14] = [
        b"\x1b[1;5C",
        b"\x1b[1;2R",
        b"\x1b[1;3B",
        b"\x1b",
        b"\x1b[1;4D",
        b"\x1b[1;6H",
        b"\x1bOQ",
        b"\x1b[19~",
        b"\x1b[6;2~",
        b"\x1b[<0;6;2M",
        b"\x1b[1;3C",
        b"\x1b[H",
        b"\x1bs",
        b"\x1b",
    ];
    for sequence in sequences {
        for byte in sequence {
            editor.send(&[*byte]);
            thread::sleep(Duration::from_millis(50));
        }
        if sequence == b"\x1bs" {
            editor.shows("Save as:");
        }
        // Esc alone needs its wait.
        thread::sleep(Duration::from_millis(60));
    }
    let screen = editor.text();
    assert!(
        screen.contains("1 some words") && !screen.contains('*'),
        "{screen}"
    );
    editor.send(b"\x11");
    assert!(editor.ends().success(), "nothing was modified");
}

#[test]
fn redrawing_does_not_ask_the_terminal_anything() {
    let folder = folder(&[("a.txt", "one\n")]);
    let mut editor = Editor::start(folder.path(), &["a.txt"]);
    editor.shows("1 one");
    editor.send(b"\x10");
    editor.shows("Command:");
    editor.screen.lock().unwrap().bytes.clear();
    editor.send(b"redraw\r");
    // Longer than an unanswered question about the cursor would take to fail.
    thread::sleep(Duration::from_millis(2500));
    let sent = editor.screen.lock().unwrap().bytes.clone();
    let sent = String::from_utf8_lossy(&sent).into_owned();
    assert!(sent.contains("\x1b[2J") && !sent.contains("\x1b[6n"));
    editor.send(b"still ");
    editor.shows("1 still one");
}

#[test]
fn alt_and_a_letter_never_silences_the_keyboard() {
    let folder = folder(&[("a.txt", "\n")]);
    let mut editor = Editor::start(folder.path(), &["a.txt"]);
    editor.send(b"\x1bP");
    thread::sleep(Duration::from_millis(150));
    editor.send(b"kept");
    editor.shows("1 kept");
    // Even if more followed at once, and typing never pauses.
    editor.send(b"\x1bPx");
    for _ in 0..25 {
        thread::sleep(Duration::from_millis(100));
        editor.send(b"y");
    }
    editor.shows("1 kepty");
}

#[test]
fn deleting_in_the_tree_uses_the_trash() {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("workspace")).unwrap();
    fs::write(folder.path().join("workspace/a.txt"), "text").unwrap();
    let mut editor = Editor::start(folder.path(), &["workspace"]);
    editor.shows("a.txt");
    editor.send(b"\x1b[3~");
    editor.shows("to the trash?");
    editor.send(b"m");
    editor.shows("deleted");
    assert!(!folder.path().join("workspace/a.txt").exists());
    let trashed = folder.path().join(".local/share/Trash/files/a.txt");
    assert_eq!(fs::read_to_string(trashed).unwrap(), "text");
}

#[test]
fn web_links_open_in_the_browser_or_show_their_address() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(
        folder.path().join("a.md"),
        "[link](https://example.org/x?a=b)",
    )
    .unwrap();
    fs::create_dir(folder.path().join("bin")).unwrap();
    let browser = folder.path().join("bin/xdg-open");
    let opened = folder.path().join("opened");
    let script = format!("#!/bin/sh\nprintf %s \"$1\" > '{}'\n", opened.display());
    fs::write(&browser, script).unwrap();
    fs::set_permissions(
        &browser,
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();

    let follow = |variable| {
        let mut editor = Editor::start_with(folder.path(), &["a.md"], variable);
        editor.shows("[link]");
        editor.send(b"\x1bp");
        editor.shows("│ link");
        editor
    };
    let mut editor = follow(Some(("DISPLAY", "1")));
    editor.send(b"\x1b[20~\t\r");
    let end = Instant::now() + Duration::from_secs(5);
    while fs::read_to_string(&opened).unwrap_or_default().is_empty() {
        assert!(Instant::now() < end, "no browser was started");
        thread::sleep(Duration::from_millis(10));
    }
    let address = fs::read_to_string(&opened).unwrap();
    assert_eq!(address, "https://example.org/x?a=b");
    drop(editor);

    fs::remove_file(&opened).unwrap();
    let mut editor = follow(None);
    editor.send(b"\x1b[20~\t\r");
    editor.shows("no browser here for https://example.org/x?a=b");
    assert!(!opened.exists());
}

#[test]
fn nothing_uses_the_network_before_a_dialog() {
    // Stands for both servers, and for any other that a proxy leads to.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let settings = format!("server = \"deepseek\"\n[ollama]\naddress = \"{address}\"\n");
    let folder = folder(&[
        ("a.md", "[link](b.txt)\n"),
        ("config/yoke/llm.toml", &settings),
        ("config/yoke/deepseek.key", "key"),
    ]);
    let key = folder.path().join("config/yoke/deepseek.key");
    fs::set_permissions(key, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    let proxy = Some(("ALL_PROXY", address.as_str()));
    let mut editor = Editor::start_with(folder.path(), &["a.md"], proxy);
    // Working on files, and what comes closest to a dialog without being one.
    editor.send(b"new \x13");
    editor.shows("saved");
    editor.send(b"\x10Open LLM Dialog\r");
    editor.shows("there are no dialogs yet");
    editor.send(b"\x10Open LLM Settings\r");
    editor.shows("[ollama]");
    editor.send(b"# \x13");
    editor.shows("saved and applied");
    // A connection would come from a thread, a little later.
    thread::sleep(Duration::from_millis(500));
    let error = listener.accept().expect_err("the network was used");
    assert_eq!(error.kind(), ErrorKind::WouldBlock);

    // A dialog does use it, and is noticed here.
    editor.send(b"\x1by");
    editor.wait("connection", || listener.accept().is_ok());
}
