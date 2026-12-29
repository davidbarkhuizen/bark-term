//! A tab for a dialog with a language model. The document's own text is the
//! message being written.

use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use brk_edit_core::{Buffer, Motion, Rope};
use brk_edit_llm::{Ending, Event, From, Message, Phase, Stop, Usage, ask};
use brk_edit_tui::ratatui::layout::Rect;
use brk_edit_tui::{DialogRequest, Part, Sheet, Show, Theme, View, printable, start_dialog};

use super::preview::Page;
use super::{App, Focus, Message as AppMessage};
use crate::disk::Id;
use crate::document::Document;
use crate::llm::{self, Start};

/// The most characters of the first message in the title.
const TITLE: usize = 30;

/// The fewest rows of the message box.
const BOX: u16 = 3;

/// Something for a dialog from another thread.
pub enum Update {
    Ready(Result<Start, String>),
    /// Whether the model runs outside the user's network.
    Remote(bool),
    Reply(Event),
    Sheet(Sheet),
}

pub struct Dialog {
    title: String,
    /// None while it is being read.
    start: Option<Result<Start, String>>,
    /// None if it is not known.
    remote: Option<bool>,
    exchanges: Vec<Exchange>,
    running: Option<Running>,
    usage: Option<Usage>,
    /// Raised by every change to what is shown.
    version: u64,
    worker: Sender<DialogRequest>,
    /// The version, width, tab width and colours last asked for.
    asked: Option<(u64, u16, usize, Theme)>,
    pub page: Page,
    /// Keeps the end in sight while a reply grows.
    at_end: bool,
}

/// A question and what came back.
struct Exchange {
    model: String,
    question: String,
    thinking: String,
    reply: String,
    state: State,
}

#[derive(PartialEq, Eq)]
enum State {
    Arriving,
    Whole,
    CutOff,
    Stopped,
    Failed(String),
}

struct Running {
    stop: Stop,
    doing: &'static str,
    since: Instant,
}

impl Dialog {
    /// The name of the tab, safe to show.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// One row above the messages, safe to show.
    pub fn header(&self) -> String {
        let start = match &self.start {
            None => return " reading llm.toml".into(),
            Some(Err(error)) => return format!(" {}", printable(error)),
            Some(Ok(start)) => start,
        };
        let remote = match self.remote {
            Some(true) => " (remote)",
            Some(false) => "",
            None => " (remote?)",
        };
        // What matters most comes first, as a narrow window cuts off the end.
        let mut header = format!(" {}{remote}  [not kept]", start.server);
        if let Some(running) = &self.running {
            let seconds = running.since.elapsed().as_secs();
            let (minutes, seconds) = (seconds / 60, seconds % 60);
            header += &format!("  {} {minutes}:{seconds:02}", running.doing);
        } else if let Some(usage) = self.usage {
            header += &format!("  {} tokens", usage.read + usage.written);
        }
        let think = printable(start.think.as_deref().unwrap_or("default"));
        header + &format!("  {}  think: {think}", printable(&start.model))
    }

    /// When the time in the header changes.
    pub fn due(&self) -> Option<Instant> {
        let since = self.running.as_ref()?.since;
        Some(since + Duration::from_secs(since.elapsed().as_secs() + 1))
    }

    /// The header, the messages, the line below them and the message box.
    pub fn places(area: Rect, needed: usize) -> [Rect; 4] {
        let most = (area.height / 3).max(BOX);
        let text = (needed as u16).clamp(BOX, most).min(area.height);
        let above = area.height - text;
        let header = above.min(1);
        let line = (above - header).min(1);
        let mut y = area.y;
        [header, above - header - line, line, text].map(|height| {
            let place = Rect { y, height, ..area };
            y += height;
            place
        })
    }

    pub fn most_rows(area: Rect) -> usize {
        (area.height / 3).max(BOX).into()
    }

    /// Moves to the end if the end was in sight.
    pub fn follow(&mut self) {
        if self.at_end {
            self.page.top = usize::MAX;
        }
        self.page.keep_inside();
    }

    /// The user may have scrolled.
    pub fn scrolled(&mut self) {
        self.at_end = self.page.is_at_end();
    }

    /// What is sent: only what has a reply, and then the new question.
    fn messages(&self, question: &str) -> Vec<Message> {
        let message = |from, text: &str| Message {
            from,
            text: text.to_owned(),
        };
        let replied = |e: &&Exchange| matches!(e.state, State::Whole | State::CutOff);
        let before = self.exchanges.iter().filter(replied);
        let before = before.flat_map(|exchange| {
            [
                message(From::User, &exchange.question),
                message(From::Model, &exchange.reply),
            ]
        });
        before.chain([message(From::User, question)]).collect()
    }

    fn parts(&self) -> Vec<Part> {
        let part = |show, text: &str| Part {
            show,
            text: text.into(),
        };
        let mut parts = Vec::new();
        for exchange in &self.exchanges {
            parts.push(part(Show::Name, "You"));
            parts.push(part(Show::Plain, &exchange.question));
            parts.push(part(Show::Name, &exchange.model));
            let arriving = exchange.state == State::Arriving;
            if arriving && exchange.reply.is_empty() {
                parts.push(part(Show::Dim, &exchange.thinking));
            } else if !exchange.thinking.is_empty() {
                let count = exchange.thinking.chars().count();
                parts.push(part(Show::Dim, &format!("thinking: {count} characters")));
            }
            parts.push(part(Show::Markdown, &exchange.reply));
            let not_sent = "not part of what is sent next";
            let end = match &exchange.state {
                State::Arriving | State::Whole => continue,
                State::CutOff => "[cut off by a limit on its length]".into(),
                State::Stopped => format!("[stopped: {not_sent}]"),
                State::Failed(why) => format!("[{}: {not_sent}]", printable(why)),
            };
            parts.push(part(Show::Dim, &end));
        }
        parts
    }

    /// Takes in an event, and returns the question if there is no whole reply.
    fn reply(&mut self, event: Event) -> Option<String> {
        self.version += 1;
        let exchange = self.exchanges.last_mut()?;
        let doing = match event {
            Event::Waiting(Phase::Sent) => "waiting",
            Event::Waiting(Phase::LoadingModel) => "loading the model",
            Event::Waiting(Phase::ReadingMessages) => "reading the messages",
            Event::Thinking(text) => {
                exchange.thinking += &text;
                "thinking"
            }
            Event::Text(text) => {
                exchange.reply += &text;
                "replying"
            }
            Event::Done(usage, ending) => {
                self.usage = Some(usage);
                self.running = None;
                exchange.state = match ending {
                    Ending::Whole => State::Whole,
                    Ending::CutOff => State::CutOff,
                };
                return None;
            }
            Event::Stopped => {
                self.running = None;
                exchange.state = State::Stopped;
                return Some(exchange.question.clone());
            }
            Event::Failed(why) => {
                self.running = None;
                exchange.state = State::Failed(why);
                return Some(exchange.question.clone());
            }
        };
        if let Some(running) = &mut self.running
            && running.doing != doing
        {
            running.doing = doing;
            running.since = Instant::now();
        }
        None
    }
}

/// The first words of a message.
fn title(text: &str) -> String {
    let mut title = String::from("dialog:");
    let most = title.len() + TITLE;
    for word in text.split_whitespace() {
        let word = printable(word);
        if title.chars().count() + 1 + word.chars().count() > most {
            let left = most.saturating_sub(title.chars().count() + 1);
            // A first word that is too long is cut.
            if title.ends_with(':') {
                title.push(' ');
                title.extend(word.chars().take(left));
            }
            title.push('…');
            break;
        }
        title.push(' ');
        title += &word;
    }
    title
}

impl App {
    pub(super) fn new_dialog(&mut self) {
        self.last_id += 1;
        let id = self.last_id;
        let mut document = Document::new(id, Rope::new(), self.settings.indent);
        // The numbers are for texts without a title.
        document.number = 0;
        document.view = View::message();
        let sender = self.sender.clone();
        let worker = start_dialog(move |sheet| {
            let _ = sender.send(AppMessage::Dialog(id, Update::Sheet(sheet)));
        });
        document.dialog = Some(Box::new(Dialog {
            title: "dialog".into(),
            start: None,
            remote: None,
            exchanges: Vec::new(),
            running: None,
            usage: None,
            version: 0,
            worker,
            asked: None,
            page: Page::default(),
            at_end: true,
        }));
        self.add(document);
        self.focus = Focus::Editor;
        self.read_llm_settings(id);
    }

    /// Reading files and asking the server for its models can both be slow.
    fn read_llm_settings(&self, id: Id) {
        let (sender, folder) = (self.sender.clone(), self.files.folder.clone());
        thread::spawn(move || {
            let send = |update| sender.send(AppMessage::Dialog(id, update)).is_ok();
            let start = folder.ok_or("there is no home folder for llm.toml".to_owned());
            let start = start.and_then(|folder| llm::start(&folder, None));
            let copy = start.clone();
            send(Update::Ready(start));
            if let Some(remote) = copy.ok().and_then(|start| start.is_remote()) {
                send(Update::Remote(remote));
            }
        });
    }

    pub(super) fn dialog_update(&mut self, id: Id, update: Update) {
        let Some(index) = self.index(id) else { return };
        let document = &mut self.documents[index];
        let Some(dialog) = &mut document.dialog else {
            return;
        };
        match update {
            Update::Ready(start) => dialog.start = Some(start),
            Update::Remote(remote) => dialog.remote = Some(remote),
            Update::Sheet(sheet) => {
                dialog.page.show(sheet);
                dialog.follow();
            }
            Update::Reply(event) => {
                if let Some(question) = dialog.reply(event)
                    && document.buffer.rope().len_chars() == 0
                {
                    // To change it, or to try again.
                    document.start_again(&question);
                }
            }
        }
    }

    pub(super) fn send_message(&mut self) {
        let sender = self.sender.clone();
        let document = self.document();
        let id = document.id;
        let Some(dialog) = &mut document.dialog else {
            self.notice = ONLY_IN_DIALOG.into();
            return;
        };
        let question = document.buffer.rope().to_string();
        if question.trim().is_empty() {
            return;
        }
        if dialog.running.is_some() {
            self.notice = "a reply is still arriving: wait for it, or stop it".into();
            return;
        }
        let start = match &dialog.start {
            Some(Ok(start)) => start,
            None => {
                self.notice = "not sent: still reading llm.toml".into();
                return;
            }
            Some(Err(_)) => {
                // The user may have corrected it.
                dialog.start = None;
                self.notice = "not sent: reading llm.toml again".into();
                self.read_llm_settings(id);
                return;
            }
        };
        if dialog.exchanges.is_empty() {
            dialog.title = title(&question);
        }
        let request = start.request(dialog.messages(&question));
        let stop = ask(request, move |event| {
            let update = Update::Reply(event);
            sender.send(AppMessage::Dialog(id, update)).is_ok()
        });
        dialog.running = Some(Running {
            stop,
            doing: "waiting",
            since: Instant::now(),
        });
        dialog.exchanges.push(Exchange {
            model: start.model.clone(),
            question,
            thinking: String::new(),
            reply: String::new(),
            state: State::Arriving,
        });
        dialog.version += 1;
        dialog.at_end = true;
        document.start_again("");
        self.focus = Focus::Editor;
    }

    pub(super) fn stop_reply(&mut self) {
        match &self.document().dialog {
            Some(dialog) => match &dialog.running {
                Some(running) => running.stop.stop(),
                None => self.notice = "no reply is arriving".into(),
            },
            None => self.notice = ONLY_IN_DIALOG.into(),
        }
    }

    pub(super) fn is_replying(&mut self) -> bool {
        let dialog = self.document().dialog.as_ref();
        dialog.is_some_and(|dialog| dialog.running.is_some())
    }

    /// Goes from the messages of a dialog to its box, which is in sight, so
    /// that nothing typed is lost. Returns false anywhere else.
    pub(super) fn leave_messages(&mut self) -> bool {
        let leaves = self.focus == Focus::Preview && self.document().dialog.is_some();
        if leaves {
            self.focus = Focus::Editor;
            self.document().follow = true;
        }
        leaves
    }

    pub(super) fn add_line(&mut self) {
        if self.document().dialog.is_some() {
            self.document().follow = true;
            self.document().new_line();
        } else {
            self.notice = ONLY_IN_DIALOG.into();
        }
    }

    /// Asks for the messages that belong on screen, unless they are there.
    pub fn ask_for_dialog(&mut self) {
        let (tab, theme) = (self.settings.tab_width, self.theme);
        let Some(dialog) = &mut self.document().dialog else {
            return;
        };
        let width = dialog.page.area.width;
        let wanted = (dialog.version, width, tab, theme);
        if width == 0 || dialog.asked == Some(wanted) {
            return;
        }
        dialog.asked = Some(wanted);
        let request = DialogRequest {
            version: dialog.version,
            width,
            tab,
            theme,
            parts: dialog.parts(),
        };
        if dialog.worker.send(request).is_err() {
            self.notice = "the messages cannot be shown any more".into();
        }
    }
}

const ONLY_IN_DIALOG: &str = "only in an LLM dialog";

impl Document {
    /// Replaces the message. Undo does not bring back what was sent.
    fn start_again(&mut self, text: &str) {
        self.buffer = Buffer::new(Rope::from_str(text));
        self.buffer.move_all(Motion::FileEnd, false);
        self.view = View::message();
        self.follow = true;
        self.replaced();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_words_make_the_title() {
        for (text, expected) in [
            ("Why?", "dialog: Why?"),
            ("a\n\n  b", "dialog: a b"),
            (
                "Why does this function lock up twice?",
                "dialog: Why does this function lock…",
            ),
            (
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "dialog: aaaaaaaaaaaaaaaaaaaaaaaaaaaaa…",
            ),
            ("a\u{1b}[2J", "dialog: a␛[2J"),
        ] {
            assert_eq!(title(text), expected);
        }
    }

    #[test]
    fn a_small_area_keeps_the_message_box() {
        let heights = |height, needed| {
            let area = Rect::new(2, 5, 40, height);
            let places = Dialog::places(area, needed);
            let mut y = area.y;
            for place in places {
                assert_eq!(place.y, y);
                y += place.height;
            }
            assert_eq!(y, area.bottom());
            places.map(|place| place.height)
        };
        assert_eq!(heights(30, 1), [1, 25, 1, 3]);
        assert_eq!(heights(30, 5), [1, 23, 1, 5]);
        assert_eq!(heights(30, 90), [1, 18, 1, 10]);
        assert_eq!(heights(4, 9), [1, 0, 0, 3]);
        assert_eq!(heights(2, 9), [0, 0, 0, 2]);
        assert_eq!(heights(0, 1), [0, 0, 0, 0]);
    }
}
