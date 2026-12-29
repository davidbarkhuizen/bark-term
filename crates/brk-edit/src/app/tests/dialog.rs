//! Dialogs with a server inside the test.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

use super::*;

/// One question to the server.
struct Asked {
    body: String,
    stream: TcpStream,
}

impl Asked {
    fn send(&mut self, line: &str) {
        writeln!(self.stream, "{line}").unwrap();
    }

    fn reply(&mut self, text: &str) {
        self.send(&format!("{{\"message\":{{\"content\":\"{text}\"}}}}"));
    }

    fn end(mut self) {
        let last = "\"done_reason\":\"stop\",\"prompt_eval_count\":5,\"eval_count\":2";
        self.send(&format!("{{\"done\":true,{last}}}"));
    }

    /// Waits until the editor closes the connection.
    fn closed(mut self) {
        let wait = Some(Duration::from_secs(10));
        self.stream.set_read_timeout(wait).unwrap();
        assert!(matches!(self.stream.read(&mut [0]), Ok(0)));
    }
}

/// Starts an Ollama with the model `small`, and a project whose settings use it.
fn dialog() -> (Run, Receiver<Asked>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (send, asked) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            serve(stream.unwrap(), &send);
        }
    });
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("config")).unwrap();
    let settings = format!(
        "server = \"ollama\"\n[ollama]\naddress = \"http://{address}\"\nmodel = \"small\"\n"
    );
    fs::write(folder.path().join("config/llm.toml"), settings).unwrap();
    fs::write(folder.path().join("a.txt"), "text\n").unwrap();
    let mut run = start_in(folder, &[]);
    run.press("f4");
    run.header("think: default");
    (run, asked)
}

fn serve(mut stream: TcpStream, asked: &Sender<Asked>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let (mut first, mut line, mut length) = (String::new(), String::new(), 0);
    reader.read_line(&mut first).unwrap();
    while reader.read_line(&mut line).unwrap() > 2 {
        let lower = line.to_lowercase();
        if let Some(value) = lower.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
        line.clear();
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n").unwrap();
    if first.starts_with("GET /api/tags") {
        write!(stream, "{{\"models\":[{{\"name\":\"small:latest\"}}]}}").unwrap();
    } else if first.starts_with("POST /api/chat") {
        let body = String::from_utf8(body).unwrap();
        asked.send(Asked { body, stream }).unwrap();
    } else {
        write!(stream, "{{\"models\":[]}}").unwrap();
    }
}

impl Run {
    /// Waits until the row above the messages contains something.
    #[track_caller]
    fn header(&mut self, text: &str) {
        self.until(text, |app| {
            let dialog = app.documents[app.current].dialog.as_ref();
            dialog.is_some_and(|dialog| dialog.header().contains(text))
        });
    }

    /// Waits until the screen contains something, and returns its rows.
    #[track_caller]
    fn shows(&mut self, text: &str) -> Vec<String> {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let screen = self.screen();
            if screen.iter().any(|row| row.contains(text)) {
                return screen;
            }
            assert!(Instant::now() < end, "no {text:?}: {screen:#?}");
            self.app.ask_for_dialog();
            if let Ok(message) = self.messages.recv_timeout(Duration::from_millis(5)) {
                self.app.handle(message);
            }
        }
    }
}

fn next(asked: &Receiver<Asked>) -> Asked {
    asked.recv_timeout(Duration::from_secs(10)).unwrap()
}

#[test]
fn a_dialog_goes_on() {
    let (mut run, asked) = dialog();
    // It took the place of the unused text.
    assert_eq!(run.app.documents.len(), 1);
    run.press("enter");
    run.typed("one");
    run.press("alt+enter");
    run.typed("two");
    assert_eq!(run.text(), "one\ntwo");
    run.press("enter");
    assert_eq!(run.text(), "");
    assert!(!run.app.document().modified() && !run.app.document().is_unused());
    run.press("ctrl+z");
    assert_eq!(run.text(), "");
    let mut first = next(&asked);
    assert!(
        first
            .body
            .contains(r#"[{"content":"one\ntwo","role":"user"}]"#)
    );
    run.header("waiting 0:0");
    assert!(run.app.deadline().is_some());
    first.send(r#"{"message":{"thinking":"let me see"}}"#);
    run.shows("let me see");
    first.reply("# Head");
    first.reply("ing\\n\\nmore");
    let screen = run.shows("more");
    assert!(screen[0].ends_with(" dialog: one two"), "{screen:#?}");
    assert!(screen[1].contains("[not kept]  replying 0:0"));
    assert!(screen[1].starts_with(" Ollama at http://127.0.0.1:"));
    assert!(!screen[1].contains("remote"));
    let expected = ["thinking: 10 characters", "Heading", "", "more"];
    assert_eq!(screen[3..7], expected, "{screen:#?}");
    // A second question would cost twice.
    run.typed("next");
    run.press("enter");
    assert!(run.app.notice.contains("still arriving"));
    assert_eq!(run.text(), "next");
    first.end();
    run.header("7 tokens");
    run.press("enter");
    let second = next(&asked);
    let reply = r##"{"content":"# Heading\n\nmore","role":"assistant"}"##;
    assert!(second.body.contains(reply), "{}", second.body);
    assert!(!second.body.contains("let me see"));
    second.end();
    run.header("7 tokens");
}

#[test]
fn a_stopped_question_comes_back_and_is_not_sent_again() {
    let (mut run, asked) = dialog();
    run.typed("one");
    run.press("enter");
    let mut first = next(&asked);
    first.reply("part");
    run.shows("part");
    // First it stops the reply, then it does what it does elsewhere.
    run.press("f9");
    assert_eq!(run.app.focus, Focus::Preview);
    run.press("esc");
    assert_eq!(run.app.focus, Focus::Preview);
    first.closed();
    run.shows("[stopped: not part of what is sent next]");
    assert_eq!(run.text(), "one");
    run.press("esc");
    assert_eq!(run.app.focus, Focus::Editor);
    run.typed("!");
    run.press("enter");
    let mut second = next(&asked);
    assert!(second.body.contains("[{\"content\":\"one!\""));
    assert!(!second.body.contains("part"));
    // What is being written is not replaced.
    run.typed("other");
    second.send(r#"{"error":"out of memory"}"#);
    run.shows("out of memory: not part");
    assert_eq!(run.text(), "other");
    // Closing stops it too, and asks only about the new message.
    run.press("enter");
    let third = next(&asked);
    run.press("ctrl+w");
    third.closed();
    assert!(run.app.documents[0].dialog.is_none());
}

#[test]
fn a_dialog_is_not_a_file() {
    let (mut run, _asked) = dialog();
    run.typed("words");
    for key in ["ctrl+s", "alt+s", "ctrl+f", "ctrl+r", "f3", "f8"] {
        run.press(key);
        assert!(run.app.notice.contains("nothing in an LLM dialog"), "{key}");
        assert!(run.app.prompt.is_none(), "{key}");
    }
    run.app.run_command(Command::SaveAll);
    assert!(run.app.prompt.is_none() && run.app.flow.is_none());
    // It is kept in case of a crash, and not once it is discarded.
    run.app.keep_all();
    assert_eq!(run.copies(), 1);
    run.app.open(run.path("a.txt"), false);
    run.until("open", |app| app.documents.len() == 2);
    run.typed("x");
    run.press("ctrl+q");
    assert_eq!(run.question(), "The message was not sent.");
    run.press("esc");
    assert!(!run.app.quit && run.app.documents.len() == 2);
    run.press("ctrl+q");
    run.answer("d");
    assert_eq!(run.question(), "a.txt has unsaved changes.");
    run.answer("a");
    run.until("quit", |app| app.quit);
    assert_eq!(run.file("a.txt"), "xtext\n");
    // The commands of a dialog say so elsewhere.
    run.app.quit = false;
    for command in [Command::SendMessage, Command::AddLine, Command::StopReply] {
        run.app.run_command(command);
        assert_eq!(run.app.notice, "only in an LLM dialog");
    }
    assert_eq!(run.text(), "xtext\n");
}

#[test]
fn new_text_after_sending_is_kept_too() {
    let (mut run, asked) = dialog();
    run.typed("a");
    run.app.keep_all();
    assert_eq!(run.app.document().kept, Some(1));
    run.press("enter");
    next(&asked).end();
    run.header("7 tokens");
    // The counting of changes begins again, which must not look like no change.
    run.typed("b");
    assert!(run.app.document().keep_due().is_some());
    assert_ne!(run.app.document().kept, Some(1));
    run.app.keep_all();
    assert_eq!(run.app.document().kept, Some(1));
}

#[test]
fn the_end_stays_in_sight_unless_the_user_scrolls_up() {
    let (mut run, asked) = dialog();
    run.typed("go");
    run.press("enter");
    let mut reply = next(&asked);
    for i in 0..20 {
        reply.reply(&format!("row {i}\\n\\n"));
    }
    let screen = run.shows("row 19");
    assert_eq!(screen[6], "row 19", "{screen:#?}");
    run.press("f9");
    run.press("up");
    reply.reply("row 20\\n\\n");
    let height = |app: &App| {
        let dialog = app.documents[0].dialog.as_ref().unwrap();
        dialog.page.sheet.height()
    };
    let before = height(&run.app);
    let end = Instant::now() + Duration::from_secs(10);
    while height(&run.app) == before {
        assert!(Instant::now() < end);
        run.screen();
        run.app.ask_for_dialog();
        if let Ok(message) = run.messages.recv_timeout(Duration::from_millis(5)) {
            run.app.handle(message);
        }
    }
    let screen = run.screen();
    assert!(!screen.concat().contains("row 20"), "{screen:#?}");
    run.press("ctrl+end");
    run.shows("row 20");
    reply.reply("row 21");
    run.shows("row 21");
}

#[test]
fn mistakes_in_the_settings_can_be_corrected() {
    let mut run = start(&[], &[]);
    fs::create_dir_all(run.path("config")).unwrap();
    fs::write(run.path("config/llm.toml"), "server = 'x'").unwrap();
    run.press("f4");
    run.header("llm.toml: server must be");
    run.typed("a");
    let text = "server = 'ollama'\n[ollama]\naddress = 'http://127.0.0.1:1'\nmodel = 'm'";
    fs::write(run.path("config/llm.toml"), text).unwrap();
    run.press("enter");
    assert!(run.app.notice.contains("reading llm.toml again"));
    // The server did not say where the model runs.
    run.header("(remote?)  [not kept]  m  think: default");
    assert_eq!(run.text(), "a");
    run.press("enter");
    run.shows("cannot reach Ollama at http://127.0.0.1:1");
    assert_eq!(run.text(), "a");
}

#[test]
fn typing_in_the_messages_goes_to_the_box() {
    let (mut run, _asked) = dialog();
    run.screen();
    let click = |run: &mut Run| {
        run.event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 5,
            row: 4,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(run.app.focus, Focus::Preview);
    };
    click(&mut run);
    run.typed("a b");
    click(&mut run);
    run.event(Event::Paste(" c".into()));
    click(&mut run);
    run.press("backspace");
    assert_eq!(run.text(), "a b ");
    assert_eq!(run.app.focus, Focus::Editor);
    // Keys that mean something in the messages keep their meaning.
    click(&mut run);
    for key in ["up", "tab", "enter"] {
        run.press(key);
    }
    assert_eq!(
        (run.text().as_str(), run.app.focus),
        ("a b ", Focus::Preview)
    );
}
