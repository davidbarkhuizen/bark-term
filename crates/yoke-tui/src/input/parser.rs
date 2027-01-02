//! Turns the bytes a terminal sends into key presses, mouse events and pastes.
//!
//! Input can arrive in pieces, above all over SSH. The parser keeps an
//! unfinished sequence until the rest arrives or `expire` is called, and never
//! mistakes a piece of one for typed text.

use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

/// How long `Esc` may be the start of something longer. The requirement is
/// 50 ms (SSH-2); the rest allows for delays in this program.
const AFTER_ESCAPE: Duration = Duration::from_millis(80);

/// How long to wait for the rest of anything else, which cannot be a key press
/// by itself.
const AFTER_PART: Duration = Duration::from_secs(2);

const PASTE_END: &[u8] = b"\x1b[201~";

/// Longer sequences are not from a terminal we know.
const LONGEST: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Paste(String),
    /// The paste before this had no end yet. What comes next is dropped.
    PasteBroke,
}

#[derive(Default)]
pub struct Parser {
    pending: Vec<u8>,
    /// Pasted text so far, while a paste is arriving.
    paste: Option<Vec<u8>>,
    /// A paste broke off. Its rest must not be read as keys, so all is dropped
    /// until its end. `pending` has only what may be a part of that, and is
    /// empty as long as nothing has come.
    broken: bool,
}

enum Parsed {
    /// Bytes used, and the event if they meant anything.
    Event(usize, Option<Event>),
    PasteStart(usize),
    Unfinished,
}

impl Parser {
    pub fn feed(&mut self, bytes: &[u8], events: &mut Vec<Event>) {
        self.pending.extend_from_slice(bytes);
        self.parse(events);
    }

    /// How long to wait for more input before calling `expire`.
    pub fn wait(&self) -> Option<Duration> {
        if self.paste.is_some() {
            return Some(AFTER_PART);
        }
        match self.pending[..] {
            [] => None,
            [0x1b] | [0x1b, 0x1b | b'[' | b'O' | b']' | b'P' | b'_' | b'^'] => Some(AFTER_ESCAPE),
            _ => Some(AFTER_PART),
        }
    }

    /// Whether a reply or title has begun. They arrive in one go, so more bytes
    /// must not extend the wait: it may have been a key press after all.
    pub fn in_string(&self) -> bool {
        let typed = self.paste.is_none() && !self.broken;
        typed && matches!(self.pending[..], [0x1b, b']' | b'P' | b'_' | b'^', _, ..])
    }

    /// Settles what is pending, because nothing more has arrived.
    pub fn expire(&mut self, events: &mut Vec<Event>) {
        if let Some(mut paste) = self.paste.take() {
            // The rest is late, or the end was lost.
            paste.append(&mut self.pending);
            events.extend([paste_event(&paste), Event::PasteBroke]);
            self.broken = true;
            return;
        }
        if self.broken {
            // The end was lost. Do not ignore the keyboard for ever.
            self.broken = false;
            self.pending.clear();
            return;
        }
        match self.pending[..] {
            [0x1b] => events.push(key(KeyCode::Esc, KeyModifiers::NONE)),
            [0x1b, 0x1b] => {
                events.push(key(KeyCode::Esc, KeyModifiers::NONE));
                events.push(key(KeyCode::Esc, KeyModifiers::NONE));
            }
            // Alt and a character that can also begin something longer.
            [0x1b, c @ (b'[' | b'O' | b']' | b'P' | b'_' | b'^')] => {
                events.push(key(KeyCode::Char(char::from(c)), KeyModifiers::ALT));
            }
            // Part of a longer sequence. Typing it would be worse than losing it.
            _ => {}
        }
        self.pending.clear();
    }

    fn parse(&mut self, events: &mut Vec<Event>) {
        loop {
            if self.broken {
                let Some(end) = find(&self.pending, PASTE_END) else {
                    let part = PASTE_END.len() - 1;
                    self.pending
                        .drain(..self.pending.len().saturating_sub(part));
                    return;
                };
                self.pending.drain(..end + PASTE_END.len());
                self.broken = false;
            }
            if let Some(paste) = &mut self.paste {
                // The end may have begun in the part already searched.
                let from = paste.len().saturating_sub(PASTE_END.len());
                paste.append(&mut self.pending);
                let Some(end) = find(&paste[from..], PASTE_END) else {
                    return;
                };
                let end = from + end;
                self.pending = paste.split_off(end + PASTE_END.len());
                paste.truncate(end);
                events.push(paste_event(paste));
                self.paste = None;
            }
            if self.pending.is_empty() {
                return;
            }
            match sequence(&self.pending) {
                Parsed::Event(used, event) => {
                    self.pending.drain(..used);
                    events.extend(event);
                }
                Parsed::PasteStart(used) => {
                    self.pending.drain(..used);
                    self.paste = Some(Vec::new());
                }
                Parsed::Unfinished if self.pending.len() > LONGEST => self.pending.clear(),
                Parsed::Unfinished => return,
            }
        }
    }
}

fn key(code: KeyCode, modifiers: KeyModifiers) -> Event {
    Event::Key(KeyEvent::new(code, modifiers))
}

fn paste_event(text: &[u8]) -> Event {
    Event::Paste(String::from_utf8_lossy(text).into_owned())
}

fn find(text: &[u8], wanted: &[u8]) -> Option<usize> {
    text.windows(wanted.len()).position(|w| w == wanted)
}

fn sequence(bytes: &[u8]) -> Parsed {
    match bytes {
        [0x1b] => Parsed::Unfinished,
        [0x1b, b'[', rest @ ..] => control(rest),
        [0x1b, b'O'] => Parsed::Unfinished,
        // Alt+O, then the start of something else.
        [0x1b, b'O', 0x1b, ..] => {
            Parsed::Event(2, Some(key(KeyCode::Char('O'), KeyModifiers::ALT)))
        }
        [0x1b, b'O', c, ..] => Parsed::Event(3, letter(*c, KeyModifiers::NONE)),
        // Replies and titles, which end with BEL or ESC \.
        [0x1b, b']' | b'P' | b'_' | b'^', rest @ ..] => {
            let bell = rest.iter().position(|&b| b == 7).map(|end| end + 1);
            let string = find(rest, b"\x1b\\").map(|end| end + 2);
            match bell.into_iter().chain(string).min() {
                Some(end) => Parsed::Event(2 + end, None),
                None => Parsed::Unfinished,
            }
        }
        // Alt and Esc together, or Esc pressed twice.
        [0x1b, 0x1b] => Parsed::Unfinished,
        [0x1b, 0x1b, ..] => Parsed::Event(1, Some(key(KeyCode::Esc, KeyModifiers::NONE))),
        [0x1b, rest @ ..] => match character(rest) {
            Parsed::Event(used, Some(Event::Key(mut key))) => {
                key.modifiers |= KeyModifiers::ALT;
                Parsed::Event(used + 1, Some(Event::Key(key)))
            }
            Parsed::Event(used, _) => Parsed::Event(used + 1, None),
            other => other,
        },
        _ => character(bytes),
    }
}

/// One typed character, or a control key.
fn character(bytes: &[u8]) -> Parsed {
    let first = bytes[0];
    let none = KeyModifiers::NONE;
    let (code, modifiers) = match first {
        b'\r' | b'\n' => (KeyCode::Enter, none),
        b'\t' => (KeyCode::Tab, none),
        // Terminals disagree on which of these Backspace sends.
        0x08 | 0x7f => (KeyCode::Backspace, none),
        0 => (KeyCode::Char(' '), KeyModifiers::CONTROL),
        1..=26 => (
            KeyCode::Char(char::from(first - 1 + b'a')),
            KeyModifiers::CONTROL,
        ),
        0x1c..=0x1f => (
            KeyCode::Char(char::from(first + 0x40)),
            KeyModifiers::CONTROL,
        ),
        0x20..=0x7e => (KeyCode::Char(char::from(first)), none),
        _ => {
            let length = match first {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => return Parsed::Event(1, None),
            };
            let end = bytes.len().min(length);
            return match std::str::from_utf8(&bytes[..end]) {
                Ok(text) => {
                    let c = text.chars().next().expect("not empty");
                    Parsed::Event(length, Some(key(KeyCode::Char(c), none)))
                }
                Err(e) if e.error_len().is_none() => Parsed::Unfinished,
                Err(_) => Parsed::Event(1, None),
            };
        }
    };
    Parsed::Event(1, Some(key(code, modifiers)))
}

/// A sequence after `ESC [`.
fn control(bytes: &[u8]) -> Parsed {
    let Some(end) = bytes.iter().position(|b| !(0x20..=0x3f).contains(b)) else {
        return Parsed::Unfinished;
    };
    let last = bytes[end];
    if !(0x40..=0x7e).contains(&last) {
        // Cut short by something else, which is then read by itself.
        return Parsed::Event(2 + end, None);
    }
    let used = 2 + end + 1;
    let text = std::str::from_utf8(&bytes[..end]).unwrap_or("");
    if let Some(mouse) = text.strip_prefix('<') {
        return Parsed::Event(used, mouse_event(mouse, last == b'M'));
    }
    let mut numbers = text
        .split(';')
        .map(|n| n.split(':').next().unwrap_or("").parse::<u16>().ok());
    let first = numbers.next().flatten();
    let modifiers = modifiers(numbers.next().flatten().unwrap_or(1));
    let event = match (last, first) {
        (b'~', Some(200)) => return Parsed::PasteStart(used),
        (b'~', Some(n)) => numbered(n).map(|code| key(code, modifiers)),
        (b'Z', _) => Some(key(KeyCode::BackTab, KeyModifiers::SHIFT)),
        (c, _) if text.is_empty() || text.starts_with(|c: char| c.is_ascii_digit()) => {
            letter(c, modifiers)
        }
        _ => None,
    };
    Parsed::Event(used, event)
}

fn modifiers(number: u16) -> KeyModifiers {
    let bits = number.saturating_sub(1);
    let mut modifiers = KeyModifiers::NONE;
    for (bit, modifier) in [
        (1, KeyModifiers::SHIFT),
        (2, KeyModifiers::ALT),
        (4, KeyModifiers::CONTROL),
    ] {
        if bits & bit != 0 {
            modifiers |= modifier;
        }
    }
    modifiers
}

fn letter(last: u8, modifiers: KeyModifiers) -> Option<Event> {
    let code = match last {
        b'A' => KeyCode::Up,
        b'B' => KeyCode::Down,
        b'C' => KeyCode::Right,
        b'D' => KeyCode::Left,
        b'F' => KeyCode::End,
        b'H' => KeyCode::Home,
        b'M' => KeyCode::Enter,
        b'P'..=b'S' => KeyCode::F(last - b'P' + 1),
        _ => return None,
    };
    Some(key(code, modifiers))
}

fn numbered(number: u16) -> Option<KeyCode> {
    Some(match number {
        1 | 7 => KeyCode::Home,
        2 => KeyCode::Insert,
        3 => KeyCode::Delete,
        4 | 8 => KeyCode::End,
        5 => KeyCode::PageUp,
        6 => KeyCode::PageDown,
        11..=15 => KeyCode::F((number - 10) as u8),
        17..=21 => KeyCode::F((number - 11) as u8),
        23 | 24 => KeyCode::F((number - 12) as u8),
        _ => return None,
    })
}

/// `button;column;row`, counting from 1.
fn mouse_event(text: &str, pressed: bool) -> Option<Event> {
    let mut numbers = text.split(';').map(|n| n.parse::<u16>().ok());
    let mut next = || numbers.next().flatten();
    let (code, column, row) = (next()?, next()?, next()?);
    if code & 128 != 0 {
        // Back, Forward and other side buttons do nothing.
        return None;
    }
    let button = match code & 3 {
        0 => Some(MouseButton::Left),
        1 => Some(MouseButton::Middle),
        2 => Some(MouseButton::Right),
        _ => None,
    };
    let kind = match (code & 64 != 0, code & 32 != 0) {
        (true, _) => match code & 3 {
            0 => MouseEventKind::ScrollUp,
            1 => MouseEventKind::ScrollDown,
            2 => MouseEventKind::ScrollLeft,
            _ => MouseEventKind::ScrollRight,
        },
        (false, true) => button.map_or(MouseEventKind::Moved, MouseEventKind::Drag),
        (false, false) if pressed => MouseEventKind::Down(button?),
        (false, false) => MouseEventKind::Up(button?),
    };
    Some(Event::Mouse(MouseEvent {
        kind,
        column: column.saturating_sub(1),
        row: row.saturating_sub(1),
        // Shift, Alt and Control are the bits above the button.
        modifiers: modifiers((code >> 2 & 7) + 1),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: KeyModifiers = KeyModifiers::CONTROL;
    const ALT: KeyModifiers = KeyModifiers::ALT;
    const SHIFT: KeyModifiers = KeyModifiers::SHIFT;
    const NONE: KeyModifiers = KeyModifiers::NONE;

    /// What Ptyxis and tmux send for each default shortcut, and similar keys.
    fn known() -> Vec<(&'static [u8], Event)> {
        use KeyCode::{Backspace, Char, Delete, Down, End, Enter, F, Home, Left, PageDown};
        use KeyCode::{PageUp, Right, Tab, Up};
        vec![
            (b"a", key(Char('a'), NONE)),
            ("é".as_bytes(), key(Char('é'), NONE)),
            ("日".as_bytes(), key(Char('日'), NONE)),
            ("🙂".as_bytes(), key(Char('🙂'), NONE)),
            (b"\x11", key(Char('q'), CTRL)),
            (b"\x01", key(Char('a'), CTRL)),
            (b"\x1a", key(Char('z'), CTRL)),
            (b"\r", key(Enter, NONE)),
            (b"\t", key(Tab, NONE)),
            (b"\x7f", key(Backspace, NONE)),
            (b"\x1bs", key(Char('s'), ALT)),
            ("\x1bé".as_bytes(), key(Char('é'), ALT)),
            (b"\x1bOQ", key(F(2), NONE)),
            (b"\x1bOR", key(F(3), NONE)),
            (b"\x1b[1;2R", key(F(3), SHIFT)),
            (b"\x1b[17~", key(F(6), NONE)),
            (b"\x1b[18~", key(F(7), NONE)),
            (b"\x1b[19~", key(F(8), NONE)),
            (b"\x1b[20~", key(F(9), NONE)),
            (b"\x1b[A", key(Up, NONE)),
            (b"\x1bOB", key(Down, NONE)),
            (b"\x1b[1;3A", key(Up, ALT)),
            (b"\x1b[1;3D", key(Left, ALT)),
            (b"\x1b[1;4C", key(Right, ALT | SHIFT)),
            (b"\x1b[1;5C", key(Right, CTRL)),
            (b"\x1b[1;6D", key(Left, CTRL | SHIFT)),
            (b"\x1b[H", key(Home, NONE)),
            (b"\x1b[1~", key(Home, NONE)),
            (b"\x1b[1;5F", key(End, CTRL)),
            (b"\x1b[1;6H", key(Home, CTRL | SHIFT)),
            (b"\x1b[3~", key(Delete, NONE)),
            (b"\x1b[5~", key(PageUp, NONE)),
            (b"\x1b[6;2~", key(PageDown, SHIFT)),
            (
                b"\x1b[200~a\rb \x1b[A\x1b[201~",
                Event::Paste("a\rb \x1b[A".into()),
            ),
            (
                b"\x1b[<0;5;6M",
                Event::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: 4,
                    row: 5,
                    modifiers: NONE,
                }),
            ),
            (
                b"\x1b[<36;1;1M",
                Event::Mouse(MouseEvent {
                    kind: MouseEventKind::Drag(MouseButton::Left),
                    column: 0,
                    row: 0,
                    modifiers: SHIFT,
                }),
            ),
            (
                b"\x1b[<65;300;2M",
                Event::Mouse(MouseEvent {
                    kind: MouseEventKind::ScrollDown,
                    column: 299,
                    row: 1,
                    modifiers: NONE,
                }),
            ),
        ]
    }

    #[test]
    fn whole_and_split_input_mean_the_same() {
        for (bytes, expected) in known() {
            let (mut parser, mut events) = (Parser::default(), vec![]);
            parser.feed(bytes, &mut events);
            assert_eq!(events, std::slice::from_ref(&expected), "{bytes:?}");
            assert_eq!(parser.wait(), None);

            // One byte at a time, with no pause long enough to expire.
            events.clear();
            for (i, byte) in bytes.iter().enumerate() {
                assert!(events.is_empty(), "{bytes:?} too early");
                parser.feed(&[*byte], &mut events);
                if i + 1 < bytes.len() {
                    let wait = parser.wait().expect("unfinished");
                    assert!(wait > Duration::from_millis(50), "{bytes:?}");
                }
            }
            assert_eq!(events, [expected], "{bytes:?} split");
        }
    }

    #[test]
    fn everything_at_once() {
        let bytes: Vec<u8> = known().iter().flat_map(|k| k.0).copied().collect();
        let expected: Vec<Event> = known().into_iter().map(|k| k.1).collect();
        for size in [1, 2, 3, 5, 7, 1000] {
            let (mut parser, mut events) = (Parser::default(), vec![]);
            for part in bytes.chunks(size) {
                parser.feed(part, &mut events);
            }
            assert_eq!(events, expected, "in pieces of {size}");
        }
    }

    #[test]
    fn escape_alone_waits_then_works() {
        let (mut parser, mut events) = (Parser::default(), vec![]);
        parser.feed(b"\x1b", &mut events);
        assert!(events.is_empty());
        assert!(parser.wait().unwrap() < Duration::from_millis(100));
        parser.expire(&mut events);
        assert_eq!(events, [key(KeyCode::Esc, NONE)]);
        assert_eq!(parser.wait(), None);
        // Escape quickly followed by a sequence.
        events.clear();
        parser.feed(b"\x1b\x1b[A", &mut events);
        assert_eq!(events, [key(KeyCode::Esc, NONE), key(KeyCode::Up, NONE)]);
    }

    #[test]
    fn pieces_are_never_typed() {
        for bytes in [
            &b"\x1b[1;5"[..],
            b"\x1b[<0;5",
            b"\x1b[3",
            b"\xe6\x97",
            b"\x1b]11;rgb:0",
        ] {
            let (mut parser, mut events) = (Parser::default(), vec![]);
            parser.feed(bytes, &mut events);
            parser.expire(&mut events);
            assert!(events.is_empty(), "{bytes:?} {events:?}");
            parser.feed(b"x", &mut events);
            assert_eq!(events, [key(KeyCode::Char('x'), NONE)]);
        }
        // Replies and unknown sequences are ignored.
        let (mut parser, mut events) = (Parser::default(), vec![]);
        parser.feed(
            b"\x1b]11;rgb:00/00\x1b\\\x1b[?1;2c\x1b[I\x1b[99~\x1b[<128;5;5M\x1b[<128;5;5m\xffy",
            &mut events,
        );
        assert_eq!(events, [key(KeyCode::Char('y'), NONE)]);
    }

    #[test]
    fn alt_and_the_start_of_a_sequence_is_a_key() {
        for c in "[O]P_^".chars() {
            let (mut parser, mut events) = (Parser::default(), vec![]);
            parser.feed(format!("\x1b{c}").as_bytes(), &mut events);
            assert!(events.is_empty());
            assert!(parser.wait().unwrap() < Duration::from_millis(100));
            parser.expire(&mut events);
            parser.feed(b"x", &mut events);
            let alt = key(KeyCode::Char(c), KeyModifiers::ALT);
            assert_eq!(events, [alt, key(KeyCode::Char('x'), NONE)]);
        }
        let (mut parser, mut events) = (Parser::default(), vec![]);
        parser.feed(b"\x1bO\x1b[A", &mut events);
        let alt = key(KeyCode::Char('O'), KeyModifiers::ALT);
        assert_eq!(events, [alt, key(KeyCode::Up, NONE)]);
    }

    #[test]
    fn a_paste_that_never_ends_keeps_its_text() {
        let (mut parser, mut events) = (Parser::default(), vec![]);
        parser.feed(b"\x1b[200~abc\x1b[20", &mut events);
        parser.expire(&mut events);
        let text = Event::Paste("abc\x1b[20".into());
        assert_eq!(events, [text, Event::PasteBroke]);
        // The keyboard works again after a pause.
        events.clear();
        parser.feed(b"x\r\x1b]", &mut events);
        assert!(events.is_empty() && !parser.in_string());
        assert_eq!(parser.wait(), Some(AFTER_PART));
        parser.expire(&mut events);
        assert!(events.is_empty());
        assert_eq!(parser.wait(), None);
        parser.feed(b"x", &mut events);
        assert_eq!(events, [key(KeyCode::Char('x'), NONE)]);
    }

    #[test]
    fn the_rest_of_a_broken_paste_is_dropped() {
        let rest = b"more\rand \x1b[A more\r\x1b[201~\r";
        for size in [1, 2, 3, 5, 7, 1000] {
            let (mut parser, mut events) = (Parser::default(), vec![]);
            parser.feed(b"\x1b[200~abc", &mut events);
            parser.expire(&mut events);
            events.clear();
            // However long it takes until something comes.
            assert_eq!(parser.wait(), None);
            for part in rest.chunks(size) {
                parser.feed(part, &mut events);
            }
            let enter = key(KeyCode::Enter, NONE);
            assert_eq!(events, [enter], "in pieces of {size}");
            assert_eq!(parser.wait(), None);
        }
    }
}
