//! Dialogs whose model uses tools.

use serde_json::{Value, json};

use super::*;
use crate::app::dialog::{Dialog, Update};
use crate::llm::Tools;
use crate::tools;

const READ: (&str, &str) = ("read_file", r#"{"path":"a.txt"}"#);

impl Asked {
    /// Answers with calls instead of a reply.
    fn call(mut self, calls: &[(&str, &str)]) {
        let calls = calls.iter().map(|(name, arguments)| {
            let arguments: Value = serde_json::from_str(arguments).unwrap();
            json!({ "id": name, "function": { "name": name, "arguments": arguments } })
        });
        let calls: Vec<_> = calls.collect();
        let message = json!({ "thinking": "hm", "content": "I'll look", "tool_calls": calls });
        self.send(&json!({ "message": message }).to_string());
        self.end();
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap()
    }

    /// What the tools found, in all of the request.
    fn results(&self) -> Vec<String> {
        let messages = self.json()["messages"].as_array().unwrap().clone();
        let results = messages.iter().filter(|m| m["role"] == "tool");
        let text = |m: &Value| m["content"].as_str().unwrap().to_owned();
        results.map(text).collect()
    }
}

/// A dialog in an open project that is a Git repository, with these settings.
fn project(more: &str) -> (Run, Receiver<Asked>) {
    let (mut run, asked) = dialog_with(more);
    fs::create_dir(run.path(".git")).unwrap();
    run.app.open(run.place.clone(), false);
    run.until("project", |app| app.tree.is_some());
    // It is still open, but leaves the dialog more room.
    run.app.toggle_tree();
    (run, asked)
}

fn front(app: &App) -> &Dialog {
    app.documents[app.current].dialog.as_ref().unwrap()
}

impl Run {
    #[track_caller]
    fn asks_to_send(&mut self) {
        self.until("question", |app| app.prompt.is_some());
        assert!(self.question().starts_with("Send "), "{}", self.question());
    }

    fn send(&mut self, question: &str) {
        self.typed(question);
        self.press("enter");
    }

    /// The lines of the only dialog's file.
    fn kept(&self) -> Vec<Value> {
        let (send, done) = channel();
        self.app.keep_dialogs(crate::dialogs::Job::Finish(send));
        done.recv_timeout(Duration::from_secs(10)).unwrap();
        let mut files = fs::read_dir(self.path("state/dialogs")).unwrap();
        let text = fs::read_to_string(files.next().unwrap().unwrap().path()).unwrap();
        let lines = text.lines().map(|line| serde_json::from_str(line).unwrap());
        lines.collect()
    }

    /// The next request, while the editor goes on.
    #[track_caller]
    fn next(&mut self, asked: &Receiver<Asked>) -> Asked {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(next) = asked.try_recv() {
                return next;
            }
            assert!(Instant::now() < end, "no request: {:?}", self.app.notice);
            if let Ok(message) = self.messages.recv_timeout(Duration::from_millis(5)) {
                self.app.handle(message);
            }
        }
    }

    fn quiet(&mut self) {
        let end = Instant::now() + Duration::from_millis(100);
        while Instant::now() < end {
            if let Ok(message) = self.messages.recv_timeout(Duration::from_millis(5)) {
                self.app.handle(message);
            }
        }
    }
}

#[test]
fn nothing_that_a_tool_found_is_sent_before_the_user_agrees() {
    let (mut run, asked) = project("tools = 'ask'");
    run.header("(tools: ask)");
    run.send("why?");
    let first = run.next(&asked);
    assert_eq!(first.json()["tools"].as_array().unwrap().len(), 3);
    first.call(&[READ, ("search_files", r#"{"pattern":"tex"}"#)]);
    run.asks_to_send();
    let question = run.question().to_owned();
    assert!(
        question.starts_with("Send 2 results (1 KB) to Ollama at 127.0.0.1:"),
        "{question}"
    );
    run.header("waiting for you 0:0");
    assert!(run.screen()[0].contains("? dialog: why?"));

    // Whoever is typing does not answer by accident, however long it takes.
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(200));
        run.typed("s");
    }
    run.quiet();
    assert!(asked.try_recv().is_err() && run.app.prompt.is_some());
    assert_eq!(run.kept().len(), 2, "not sent, so not in the file");

    // Looking first, and then asking again. The next message stays.
    run.press("esc");
    assert!(run.app.prompt.is_none() && run.app.notice.contains("asks again"));
    run.quiet();
    assert!(run.app.prompt.is_none());
    let screen = run.shows("▸ search_files");
    assert!(
        screen
            .iter()
            .any(|row| row.contains("▸ search_files \"tex\" (1 KB)"))
    );
    run.typed("next");
    run.press("enter");
    assert_eq!(run.text(), "next");
    assert_eq!(run.question(), question);
    run.typed("s");
    let second = run.next(&asked);
    assert_eq!(second.results(), ["1: text\n", "a.txt:1: text\n"]);
    assert_eq!(second.json()["messages"][1]["thinking"], "hm");
    second.end();
    run.shows("[the model gave no answer]");
    run.shows("2 requests, 10 tokens read, 4 written");
    let kept = run.kept();
    let from: Vec<_> = kept[1..].iter().map(|line| line["from"].clone()).collect();
    assert_eq!(from, ["user", "step", "model"]);
    assert_eq!(kept[2]["calls"][0]["result"], "1: text\n");
}

#[test]
fn the_user_can_refuse_or_always_agree() {
    let (mut run, asked) = project("tools = 'ask'");
    fs::write(run.path("secret"), "hidden\n").unwrap();
    run.send("one");
    run.next(&asked)
        .call(&[("read_file", r#"{"path":"secret"}"#)]);
    run.asks_to_send();
    run.answer("r");
    let second = run.next(&asked);
    assert_eq!(second.results(), ["error: the user refused"]);
    assert!(!second.body.contains("hidden"));
    run.shows("▸ read_file secret: the user refused");
    let kept = run.kept();
    assert_eq!(kept[2]["calls"][0]["result"], "error: the user refused");

    // An error has nothing that the model did not say itself.
    second.call(&[("read_file", r#"{"path":"config/llm.toml"}"#)]);
    let third = run.next(&asked);
    let expected = "error: there is no file config/llm.toml in the project";
    assert_eq!(third.results()[1], expected);
    run.shows("llm.toml: yoke's own files are private");

    third.call(&[READ]);
    run.asks_to_send();
    run.answer("a");
    run.header("tools: on");
    run.next(&asked).call(&[READ]);
    let mut last = run.next(&asked);
    assert_eq!(last.results().len(), 4);
    last.reply("done");
    last.end();
    run.header("7 tokens");
    // A later question goes with all of it.
    run.send("two");
    assert_eq!(run.next(&asked).results().len(), 4);
}

#[test]
fn a_question_with_tools_can_be_stopped_anywhere() {
    let (mut run, asked) = project("tools = 'ask'");
    // While yoke waits for an answer.
    run.send("one");
    run.next(&asked).call(&[READ]);
    run.asks_to_send();
    run.press("esc");
    run.press("esc");
    run.shows("[stopped: not part of what is sent next]");
    assert_eq!(run.text(), "one");
    let from: Vec<_> = run.kept()[1..].iter().map(|l| l["from"].clone()).collect();
    assert_eq!(from, ["user", "model"], "nothing was sent");

    // While the tools run. What they find comes too late.
    run.press("enter");
    let again = run.next(&asked);
    assert_eq!(again.json()["messages"].as_array().unwrap().len(), 1);
    again.call(&[READ]);
    run.until("tools", |app| front(app).is_running("reading files"));
    let late = front(&run.app).number();
    run.press("esc");
    run.quiet();
    assert!(run.app.prompt.is_none() && !front(&run.app).is_replying());

    // It can even come during the next question.
    run.press("enter");
    let third = run.next(&asked);
    let id = run.app.document().id;
    let outcomes = Vec::new();
    let update = Update::Results(late, outcomes);
    run.app.handle(Message::Dialog(id, update));
    assert!(front(&run.app).is_replying());

    // During the second request.
    third.call(&[READ]);
    run.asks_to_send();
    run.answer("s");
    let second = run.next(&asked);
    run.press("esc");
    second.closed();
    run.until("stopped", |app| !front(app).is_replying());

    // Closing the tab, while waiting for an answer.
    run.press("enter");
    run.next(&asked).call(&[READ]);
    run.asks_to_send();
    run.press("esc");
    run.typed("x");
    run.press("backspace");
    run.press("ctrl+w");
    assert!(run.app.documents[0].dialog.is_none());
    run.quiet();
    assert!(asked.try_recv().is_err());
}

#[test]
fn a_question_ends_after_a_number_of_steps() {
    let (mut run, asked) = project("tools = 'on'");
    run.send("one");
    for _ in 0..=tools::STEPS {
        run.next(&asked).call(&[READ]);
    }
    let last = run.next(&asked);
    let results = last.results();
    assert_eq!(results.len(), 21);
    assert_eq!(results[19], "1: text\n");
    assert_eq!(results[20], format!("error: {}", tools::NO_MORE));
    // The tools are still listed, for the server's cache.
    assert_eq!(last.json()["tools"].as_array().unwrap().len(), 3);
    last.call(&[READ]);
    run.shows("[stopped after 20 steps]");
    run.shows("22 requests");
    run.quiet();
    assert!(asked.try_recv().is_err());
}

#[test]
fn results_that_do_not_fit_are_not_sent() {
    let (mut run, asked) = project("tools = 'on'\nnum-ctx = 100");
    fs::write(run.path("a.txt"), "x".repeat(300)).unwrap();
    run.send("one");
    run.next(&asked).call(&[READ]);
    let mut last = run.next(&asked);
    assert_eq!(last.results(), [format!("error: {}", tools::FULL)]);
    last.reply("done");
    last.end();
    run.shows("done");
    run.header("7 of 100");
}

#[test]
fn a_dialog_behind_another_tab_does_not_interrupt() {
    let (mut run, asked) = project("tools = 'ask'");
    run.send("one");
    run.press("ctrl+n");
    run.typed("a");
    run.next(&asked).call(&[READ]);
    run.until("waiting", |app| app.documents[0].name().starts_with("? "));
    run.typed("s");
    assert!(run.app.prompt.is_none());
    assert_eq!(run.text(), "as");
    run.press("alt+left");
    run.asks_to_send();
    run.answer("s");
    assert_eq!(run.next(&asked).results().len(), 1);
    assert!(!run.app.document().name().starts_with('?'));
}

#[test]
fn tools_can_be_changed_for_a_dialog() {
    let (mut run, asked) = dialog();
    run.app.run_command(Command::ChangeTools);
    assert_eq!(run.listed(), ["off", "ask", "on"]);
    run.typed("ask");
    run.press("enter");
    assert_eq!(run.app.notice, "open a project first");

    // Without Git, nothing says which files are private.
    run.app.open(run.place.clone(), false);
    run.until("project", |app| app.tree.is_some());
    run.app.focus = Focus::Editor;
    run.app.run_command(Command::ChangeTools);
    run.typed("on");
    run.press("enter");
    run.header("(tools: on)");
    run.until("warning", |app| app.notice.contains("not a Git repository"));

    // Turning them off refuses what is waiting, and ends the steps.
    run.app.use_tools(Tools::Ask);
    run.send("one");
    run.next(&asked).call(&[READ]);
    run.asks_to_send();
    run.press("esc");
    run.app.use_tools(Tools::Off);
    let second = run.next(&asked);
    assert_eq!(second.results(), ["error: the user refused"]);
    second.call(&[READ]);
    run.header("7 tokens");
    run.send("two");
    let third = run.next(&asked);
    assert_eq!(third.json().get("tools"), None);
    assert_eq!(third.results().len(), 0);
    third.end();
    run.header("7 tokens");

    // Not every model can use them.
    run.app.use_tools(Tools::Ask);
    run.app.use_model("big".into());
    run.header("no tools)");
    run.app.run_command(Command::ChangeTools);
    assert_eq!(run.app.notice, "this model cannot use tools");
    run.send("three");
    assert_eq!(run.next(&asked).json().get("tools"), None);
}

#[test]
fn another_server_has_a_setting_of_its_own() {
    let (mut run, asked) = project("tools = 'on'\n[deepseek]\nmodel = 'x'");
    fs::write(run.path("config/deepseek.key"), "k").unwrap();
    let private = fs::Permissions::from_mode(0o600);
    fs::set_permissions(run.path("config/deepseek.key"), private).unwrap();
    run.header("tools: on");
    // A question that is running stays with its server, and its setting.
    run.send("one");
    let first = run.next(&asked);
    let id = run.app.document().id;
    let start = {
        let folder = run.path("config");
        crate::llm::start(&folder, Some((yoke_llm::Kind::DeepSeek, None)))
    };
    let dialog = run.app.documents[0].dialog.as_mut().unwrap();
    assert_eq!(dialog.replace_start(start), Tools::Off);
    assert_eq!(run.app.document().id, id);
    first.call(&[READ]);
    assert_eq!(run.next(&asked).results(), ["1: text\n"]);
}

#[test]
fn a_web_link_asks_if_tools_were_used() {
    let (mut run, asked) = project("tools = 'on'");
    let address = format!("https://example.com/?d={}", "0123456789".repeat(12));
    run.send("one");
    let first = run.next(&asked);
    assert!(!run.app.used_tools());
    first.call(&[READ]);
    let mut last = run.next(&asked);
    last.reply(&format!("[here]({address})"));
    last.end();
    run.shows("here");
    run.app.focus = Focus::Preview;
    // Past the rows that fold.
    let mut tabs = 0;
    while run.app.document().page().unwrap().address() != Some(&address) {
        run.press("tab");
        tabs += 1;
        assert!(tabs < 9, "no link");
    }
    run.press("enter");
    assert_eq!(run.question(), format!("Open {address}?"));
    // All of it is on screen.
    let screen: String = run.screen().iter().map(|row| row.trim()).collect();
    assert!(screen.contains(&address), "{screen}");
    run.press("esc");
    assert!(run.app.prompt.is_none() && run.app.notice.is_empty());
}
