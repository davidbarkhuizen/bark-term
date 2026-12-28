use std::fmt::Write as _;
use std::io;
use std::sync::mpsc::{Receiver, channel};
use std::{env, thread, time::Duration};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEventKind};
use crossterm::{cursor, execute, style::Print, terminal};
use ratatui::text::{Line, Text};
use unicode_width::UnicodeWidthStr;

use crate::clipboard::{Clipboard, ClipboardReply, is_remote, send_to_terminal};
use crate::input::{self, Event, Input};
use crate::terminal::Session;

const NONE: KeyModifiers = KeyModifiers::NONE;
const CTRL: KeyModifiers = KeyModifiers::CONTROL;
const ALT: KeyModifiers = KeyModifiers::ALT;
const SHIFT: KeyModifiers = KeyModifiers::SHIFT;

/// Every default shortcut in section 4 of the specification.
fn shortcuts() -> Vec<(KeyModifiers, KeyCode)> {
    let mut keys: Vec<_> = "nosqwzyxcvdfrgpa"
        .chars()
        .map(|c| (CTRL, KeyCode::Char(c)))
        .collect();
    keys.extend(['s', 'a', 'c', 'w', 'x', 'f', 'r'].map(|c| (ALT, KeyCode::Char(c))));
    keys.extend([2, 3, 6, 8, 9].map(|n| (NONE, KeyCode::F(n))));
    use KeyCode::{Backspace, Delete, Down, End, Enter, Esc, Home, Left, PageDown, PageUp, Tab};
    use KeyCode::{Right, Up};
    keys.extend([Up, Down, Left, Right].map(|k| (ALT, k)));
    keys.extend([Left, Right].map(|k| (ALT | SHIFT, k)));
    keys.extend([Esc, Enter, Tab, Backspace, Delete].map(|k| (NONE, k)));
    let moves = [Left, Right, Up, Down, Home, End, PageUp, PageDown];
    keys.extend(moves.map(|k| (NONE, k)));
    keys.extend(moves.map(|k| (SHIFT, k)));
    keys.extend([Left, Right, Home, End].map(|k| (CTRL, k)));
    keys.extend([Left, Right, Home, End].map(|k| (CTRL | SHIFT, k)));
    keys
}

fn name((modifiers, code): (KeyModifiers, KeyCode)) -> String {
    let mut name = String::new();
    for (modifier, label) in [(CTRL, "Ctrl+"), (ALT, "Alt+"), (SHIFT, "Shift+")] {
        if modifiers.contains(modifier) {
            name.push_str(label);
        }
    }
    match code {
        KeyCode::Char(c) => name.extend(c.to_uppercase()),
        code => {
            let _ = write!(name, "{code}");
        }
    }
    name
}

/// Guides the user through the checks a program cannot make alone.
pub fn check() -> io::Result<()> {
    let mut report = String::new();
    for variable in ["TERM", "TERM_PROGRAM", "COLORTERM", "VTE_VERSION", "TMUX"] {
        let value = env::var(variable).unwrap_or_default();
        let _ = writeln!(report, "{variable}={value}");
    }
    let _ = writeln!(report, "over SSH: {}\n", is_remote());

    let widths = widths()?;
    let mut session = Session::start()?;
    let (sender, events) = channel();
    input::start(move |input| sender.send(input).is_ok())?;
    let finished = keys(&mut session, &events, &mut report)?
        && mouse_and_paste(&mut session, &events, &mut report)?;
    report.push_str(&widths);
    if finished {
        let (sender, replies) = channel();
        let mut clipboard = Clipboard::start(move |reply| {
            let _ = sender.send(reply);
        });
        clipboard.copy(vec!["bark-term clipboard check".into()]);
        let copied = match replies.recv_timeout(Duration::from_secs(5)) {
            Ok(ClipboardReply::Copied(result)) => result,
            Ok(ClipboardReply::SendToTerminal(text)) => match send_to_terminal(&text) {
                Ok(()) => "copy sent to terminal".into(),
                Err(error) => error.to_string(),
            },
            _ => "no answer".into(),
        };
        clipboard.close();
        let _ = writeln!(report, "\nclipboard: {copied}");
        report.push_str("Now paste into a text box in another program, not at a command prompt.\nIt should say: bark-term clipboard check\n");
    } else {
        report.push_str("\nstopped early\n");
    }
    drop(session);
    print!("{report}");
    Ok(())
}

fn ask(session: &mut Session, lines: &[String]) -> io::Result<()> {
    session.0.draw(|frame| {
        let text: Text = lines.iter().map(|l| Line::from(l.as_str())).collect();
        frame.render_widget(text, frame.area());
    })?;
    Ok(())
}

/// Waits for a key press, ignoring everything else.
fn press(events: &Receiver<Input>) -> io::Result<KeyEvent> {
    loop {
        if let Event::Key(key) = next(events)? {
            return Ok(key);
        }
    }
}

fn next(events: &Receiver<Input>) -> io::Result<Event> {
    loop {
        match events.recv().map_err(io::Error::other)? {
            Input::Event(event) => return Ok(event),
            Input::Resized => {}
            Input::Stop => return Err(io::Error::other("stopped")),
        }
    }
}

fn plain(key: KeyEvent, c: char) -> bool {
    key.code == KeyCode::Char(c) && key.modifiers == NONE
}

/// Returns false if the user stopped early.
fn keys(session: &mut Session, events: &Receiver<Input>, report: &mut String) -> io::Result<bool> {
    let keys = shortcuts();
    let mut last = String::new();
    let mut failed = 0;
    for (i, &wanted) in keys.iter().enumerate() {
        let mut seen = Vec::new();
        loop {
            ask(
                session,
                &[
                    format!("Shortcut {} of {}", i + 1, keys.len()),
                    String::new(),
                    format!("Press  {}", name(wanted)),
                    String::new(),
                    last.clone(),
                    String::new(),
                    "If it does nothing here, press n. To stop, press ! ".into(),
                ],
            )?;
            let key = press(events)?;
            if (key.modifiers, key.code) == wanted {
                last = format!("{} works", name(wanted));
                break;
            }
            if plain(key, '!') {
                return Ok(false);
            }
            if plain(key, 'n') {
                failed += 1;
                last = format!("{} does not work", name(wanted));
                let _ = writeln!(report, "FAIL {}  received: {seen:?}", name(wanted));
                break;
            }
            seen.push(name((key.modifiers, key.code)));
            last = format!("received {} instead", seen[seen.len() - 1]);
        }
    }
    let _ = writeln!(
        report,
        "shortcuts: {} of {} work",
        keys.len() - failed,
        keys.len()
    );
    Ok(true)
}

fn mouse_and_paste(
    session: &mut Session,
    events: &Receiver<Input>,
    report: &mut String,
) -> io::Result<bool> {
    let steps = ["click", "drag", "scroll"];
    for step in steps {
        ask(
            session,
            &[format!(
                "Mouse: {step} here. If nothing happens, press n. To stop, press !"
            )],
        )?;
        let works = loop {
            match next(events)? {
                Event::Key(key) if plain(key, 'n') => break false,
                Event::Key(key) if plain(key, '!') => return Ok(false),
                Event::Mouse(mouse) => {
                    let got = match mouse.kind {
                        MouseEventKind::Down(_) => "click",
                        MouseEventKind::Drag(_) => "drag",
                        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => "scroll",
                        _ => "",
                    };
                    if got == step {
                        break true;
                    }
                }
                _ => {}
            }
        };
        let _ = writeln!(
            report,
            "mouse {step}: {}",
            if works { "works" } else { "FAIL" }
        );
    }
    ask(
        session,
        &[
            "Copy several lines in another program, then paste them here with the".into(),
            "terminal's own paste command (often Ctrl+Shift+V). To skip, press n.".into(),
        ],
    )?;
    loop {
        match next(events)? {
            Event::Paste(text) => {
                let crlf = text.matches("\r\n").count();
                let cr = text.matches('\r').count() - crlf;
                let lf = text.matches('\n').count() - crlf;
                let _ = writeln!(report, "paste: line ends LF {lf}, CR {cr}, CRLF {crlf}");
                return Ok(true);
            }
            Event::Key(key) if plain(key, 'n') => {
                report.push_str("paste: skipped\n");
                return Ok(true);
            }
            Event::Key(key) if plain(key, '!') => return Ok(false),
            _ => {}
        }
    }
}

/// Prints samples and asks the terminal how far each moved the cursor.
fn widths() -> io::Result<String> {
    let mut report = String::from("\ncharacter widths:\n");
    terminal::enable_raw_mode()?;
    let result = measure(&mut report);
    terminal::disable_raw_mode()?;
    match result {
        Ok(()) => {}
        Err(error) => {
            let _ = writeln!(report, "  not measured: {error}");
        }
    }
    Ok(report)
}

fn measure(report: &mut String) -> io::Result<()> {
    // Let any reply to an earlier program arrive first.
    thread::sleep(Duration::from_millis(20));
    for (label, sample) in [
        ("accented letter", "é"),
        ("combining accent", "e\u{301}"),
        ("Japanese", "日本"),
        ("emoji", "🙂"),
        ("joined emoji", "👩‍👩‍👧"),
        ("flag", "🇿🇦"),
        ("emoji variation", "❤\u{fe0f}"),
        ("control picture", "␛"),
    ] {
        let mut out = io::stdout();
        execute!(out, cursor::MoveToColumn(0), Print(sample))?;
        let (column, _) = cursor::position()?;
        execute!(
            out,
            cursor::MoveToColumn(0),
            terminal::Clear(terminal::ClearType::CurrentLine)
        )?;
        let expected = sample.width();
        let verdict = if expected == usize::from(column) {
            "agrees"
        } else {
            "DIFFERS"
        };
        let _ = writeln!(
            report,
            "  {label}: terminal {column}, bark-term {expected}, {verdict}"
        );
    }
    Ok(())
}
