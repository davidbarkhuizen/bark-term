//! What is left of a question that was interrupted.

use super::edits::edit;
use super::*;

const LIST: (&str, &str) = ("list_files", "{}");

impl Asked {
    fn messages(&self) -> Vec<Value> {
        self.json()["messages"].as_array().unwrap().clone()
    }

    /// The last message of the user.
    fn said(&self) -> String {
        let messages = self.messages();
        let last = messages.iter().rfind(|m| m["role"] == "user").unwrap();
        last["content"].as_str().unwrap().to_owned()
    }

    /// Ends the connection in the middle of a reply.
    fn breaks_off(mut self) {
        self.reply("half");
    }

    fn fails_after_half(mut self) {
        self.reply("half");
        self.fails();
    }
}

impl Run {
    fn stopped(&mut self) {
        self.until("stopped", |app| !front(app).is_replying());
    }

    fn reopen(&mut self) {
        let file = fs::read_dir(self.path("state/dialogs")).unwrap().next();
        let file = file.unwrap().unwrap().path();
        self.press("ctrl+w");
        self.app.open_dialog(file);
        self.until("opened", |app| app.wait.is_none());
        self.header("small");
    }
}

#[test]
fn enter_goes_on_in_the_same_round() {
    let (mut run, asked) = workspace("tools = 'on'");
    set(&mut run, "server =", "max-steps = 3\nserver =");
    run.header("small");
    run.send("one");
    run.next(&asked).call(&[READ]);
    let second = run.next(&asked);
    let body = second.body.clone();
    run.press("esc");
    second.closed();
    run.shows("[stopped. 1 step is kept. Enter goes on, or write what to do instead]");
    assert_eq!(run.text(), "", "the question does not come back");

    // The model does not notice anything, however it was interrupted.
    run.press("enter");
    let again = run.next(&asked);
    assert_eq!(again.body, body);
    again.fails_after_half();
    run.stopped();
    run.shows("1 step is kept. Enter");
    run.press("enter");
    let again = run.next(&asked);
    assert_eq!(again.body, body);
    // Nothing of the half reply is left.
    assert!(!run.screen().concat().contains("half"));

    // Also after the dialog was closed in the middle.
    run.reopen();
    run.shows("[stopped. 1 step is kept.");
    run.quiet();
    assert!(asked.try_recv().is_err(), "nothing is sent by itself");
    run.app.use_tools(Tools::On);
    run.press("enter");
    let again = run.next(&asked);
    assert_eq!(again.body, body);

    // The steps are counted on, and the end is one of the same question.
    again.call(&[READ]);
    run.header("2 of 3 steps");
    run.next(&asked).call(&[READ]);
    run.next(&asked).call(&[READ]);
    let mut last = run.next(&asked);
    assert_eq!(last.results()[3], format!("error: {}", tools::NO_MORE));
    let body = last.body.clone();
    run.press("esc");
    run.stopped();
    // What was over stays over.
    run.press("enter");
    last = run.next(&asked);
    assert_eq!(last.body, body);
    last.reply("done");
    last.end();
    run.shows("[stopped after 3 steps. Enter goes on, or write what to do next]");
    run.reopen();
    let read = front(&run.app).exchanges();
    assert_eq!((read.len(), read[0].steps.len()), (1, 4));
    assert_eq!(read[0].reply, "done");
}

#[test]
fn another_message_takes_the_steps_along_with_a_note() {
    let (mut run, asked) = workspace("tools = 'on'");
    run.send("one");
    run.next(&asked).call(&[READ, LIST]);
    run.next(&asked).fails_after_half();
    run.stopped();
    run.shows("content_filter. 1 step is");
    run.send("look again");
    let second = run.next(&asked);
    let roles: Vec<_> = second
        .messages()
        .iter()
        .map(|m| m["role"].clone())
        .collect();
    assert_eq!(roles, ["user", "assistant", "tool", "tool", "user"]);
    let said = second.said();
    let note = "[yoke: you were interrupted after 1 step, by an error that had nothing to do with your work. ";
    assert!(
        said.starts_with(note) && said.ends_with(":]\n\nlook again"),
        "{said}"
    );
    assert!(!second.body.contains("half"));
    run.shows("▸ yoke told the model: you were interrupted");
    // What the user wrote is as it was.
    assert_eq!(front(&run.app).exchanges()[1].question, "look again");
    // Without a step, the question comes back, and the note is not lost.
    run.press("esc");
    second.closed();
    run.stopped();
    assert_eq!(run.text(), "look again");
    run.press("enter");
    let mut third = run.next(&asked);
    assert_eq!(third.said(), said);
    let sent = |asked: &Asked| asked.messages()[..5].to_vec();
    let before = sent(&third);
    third.reply("done");
    third.end();
    run.header("7 tokens");

    // It is the same later, also after opening the dialog again.
    run.reopen();
    run.app.use_tools(Tools::On);
    run.send("next");
    let fourth = run.next(&asked);
    assert_eq!(sent(&fourth), before);
    assert_eq!(fourth.said(), "next", "the note is given once");
}

#[test]
fn after_the_limit_the_model_is_told_that_it_can_go_on() {
    let (mut run, asked) = workspace("tools = 'on'");
    set(&mut run, "server =", "max-steps = 1\nserver =");
    run.header("small");
    run.send("one");
    run.next(&asked).call(&[READ]);
    run.next(&asked).call(&[READ]);
    let mut last = run.next(&asked);
    last.reply("done");
    last.end();
    run.shows("[stopped after 1 step. Enter goes on");
    run.press("enter");
    let next = run.next(&asked);
    let said = next.said();
    let note =
        "[yoke: the limit for one question stopped you after 1 step. You can use tools again now. ";
    assert!(
        said.starts_with(note) && said.ends_with("\n\nGo on."),
        "{said}"
    );
    next.call(&[READ]);
    assert_eq!(run.next(&asked).results().len(), 3);
}

#[test]
fn tools_are_off_while_the_settings_have_a_mistake() {
    let (mut run, asked) = workspace("tools = 'on'");
    run.send("one");
    run.next(&asked).call(&[READ]);
    run.next(&asked);
    run.press("esc");
    run.shows("1 step is kept. Enter goes on");
    fs::write(run.path("config/llm.toml"), "server = 'x'").unwrap();
    run.app.use_server(yoke_llm::Kind::Ollama);
    run.header("llm.toml: server must be");
    run.shows("1 step is kept, but not sent while tools are off]");
}

#[test]
fn going_on_needs_what_the_steps_are_made_of() {
    let (mut run, asked) = workspace("tools = 'on'");
    // Nothing to go on with.
    run.press("enter");
    run.quiet();
    assert!(asked.try_recv().is_err());
    run.send("one");
    run.next(&asked).call(&[READ]);
    run.next(&asked);
    run.press("esc");
    run.stopped();
    run.app.use_tools(Tools::Off);
    run.shows("1 step is kept, but not sent while tools are off]");
    run.press("enter");
    assert!(run.app.notice.starts_with("turn on tools to go on"));
    run.send("without");
    let without = run.next(&asked);
    assert_eq!(without.messages().len(), 1);
    assert_eq!(without.said(), "without");
    run.press("esc");
    run.stopped();
    for _ in 0.."without".len() {
        run.press("backspace");
    }

    // With other settings, it is another round.
    run.app.use_tools(Tools::On);
    run.app.run_command(Command::ToggleEdits);
    run.send("two");
    run.next(&asked).call(&[READ]);
    run.next(&asked);
    run.press("esc");
    run.stopped();
    run.app.run_command(Command::ToggleEdits);
    run.press("enter");
    let next = run.next(&asked);
    assert_eq!(next.results().len(), 2);
    assert!(next.said().ends_with("\n\nGo on."));
    assert!(next.said().contains("as the user stopped you"));
}

#[test]
fn a_server_that_is_away_is_waited_for() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    run.yolo();
    run.app.pause = Duration::from_millis(5);
    run.send("one");
    run.next(&asked)
        .call(&[("edit_file", &edit("a.txt", "text", "text\nmore"))]);
    let mut second = run.next(&asked);
    let body = second.body.clone();
    // It breaks off before, in the text, in a call and with an error.
    drop(second);
    second = run.next(&asked);
    assert_eq!(second.body, body);
    second.breaks_off();
    second = run.next(&asked);
    assert_eq!(second.body, body);
    second
        .stream
        .write_all(br#"{"message":{"tool_calls":[{"function":{"name":"edit_f"#)
        .unwrap();
    drop(second);
    second = run.next(&asked);
    assert_eq!(second.body, body);
    second.send(r#"{"error":"out of memory"}"#);
    second = run.next(&asked);
    assert_eq!(second.body, body);
    // The change was made once, and nothing is left of the half replies.
    assert_eq!(run.on_disk("a.txt"), "text\nmore\n");
    assert!(!run.screen().concat().contains("half"));
    second.call(&[READ]);
    // A whole reply begins the count again.
    for _ in 0..4 {
        run.next(&asked).breaks_off();
    }
    let mut last = run.next(&asked);
    last.reply("done");
    last.end();
    run.shows("done");
    run.shows("3 requests");
    let from: Vec<_> = run.kept()[1..].iter().map(|l| l["from"].clone()).collect();
    assert_eq!(from, ["user", "step", "step", "model"]);
}

#[test]
fn replies_that_keep_breaking_off_hold_the_question() {
    let (mut run, asked) = workspace("tools = 'on'");
    run.app.pause = Duration::from_millis(1);
    run.send("one");
    run.next(&asked).call(&[READ]);
    for _ in 0..5 {
        run.next(&asked).breaks_off();
    }
    run.stopped();
    run.shows("row. 1 step is kept. Enter goes on");
    run.quiet();
    assert!(asked.try_recv().is_err());
    run.press("enter");
    assert_eq!(run.next(&asked).results().len(), 1);
}

#[test]
fn the_user_sees_the_pause_and_can_end_it() {
    let (mut run, asked) = workspace("tools = 'on'");
    run.app.pause = Duration::from_secs(1_000);
    run.send("one");
    drop(run.next(&asked));
    run.header("waiting for the server: again in 16:40");
    run.shows("ended the reply early. 1 try. Enter");
    // It is drawn again when the header changes, and not before.
    let due = front(&run.app).due().unwrap();
    assert!(due <= Instant::now() + Duration::from_secs(1));
    // The box stays usable.
    run.typed("later");
    run.press("enter");
    assert!(run.app.notice.starts_with("still waiting for the server"));
    assert_eq!(run.text(), "later");
    for _ in 0.."later".len() {
        run.press("backspace");
    }
    // It goes on behind another tab too.
    run.press("enter");
    run.app.pause = Duration::from_millis(5);
    let next = run.next(&asked);
    run.press("ctrl+n");
    next.breaks_off();
    run.next(&asked).call(&[READ]);
    run.app.pause = Duration::from_secs(1_000);
    drop(run.next(&asked));
    let index = (0..run.app.documents.len()).find(|i| run.app.documents[*i].dialog.is_some());
    run.app.show(index.unwrap());
    run.header("again in");
    run.shows("ended the reply early. 1 try, 1");
    run.press("esc");
    run.stopped();
    run.shows("[stopped. 1 step is kept.");
    assert_eq!(run.text(), "");

    // Quitting while it waits loses nothing.
    run.press("enter");
    drop(run.next(&asked));
    run.header("again in");
    run.reopen();
    run.shows("[stopped. 1 step is kept.");
    run.quiet();
    assert!(asked.try_recv().is_err());
}

#[test]
fn without_a_step_the_question_comes_back_from_a_pause() {
    let (mut run, asked) = workspace("tools = 'on'");
    run.send("one");
    drop(run.next(&asked));
    run.header("again in 0:0");
    run.press("esc");
    run.stopped();
    run.shows("[stopped: not part of what is sent next]");
    assert_eq!(run.text(), "one");
}

#[test]
fn a_new_key_counts_in_an_open_dialog() {
    let (mut run, asked) = workspace("tools = 'on'");
    let refuse = |run: &mut Run, refused| {
        let dialog = run.app.document().dialog.as_mut();
        dialog.unwrap().refuse_key(refused)
    };
    refuse(&mut run, true);
    let path = run.app.files.llm.clone().unwrap();
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("127.0.0.1", "localhost")).unwrap();
    run.send("one");
    run.next(&asked);
    run.header("Ollama at localhost:");
    assert!(!refuse(&mut run, false));
}

const LEFT: &str = "[yoke: you can use tools in ";

#[test]
fn the_model_is_told_once_that_the_limit_is_near() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    set(
        &mut run,
        "server =",
        "max-steps = 4\nwarn-steps = 2\nserver =",
    );
    run.header("small");
    run.yolo();
    run.send("one");
    run.next(&asked).call(&[READ]);
    let second = run.next(&asked);
    assert!(!second.body.contains("[yoke"));
    // It is there once, below the last of the results.
    second.call(&[LIST, READ]);
    let third = run.next(&asked);
    let results = third.results();
    let note = format!(
        "{LEFT}2 more steps for this question. Finish within them, or stop at a good place and \
         say what is done and what is left. The user can then let you go on.]"
    );
    assert_eq!(results[2], format!("1: text\n\n{note}"));
    assert_eq!(third.body.matches(LEFT).count(), 1);
    // What the model knows of the file is as before.
    let new = json!({ "path": "a.txt", "text": "new\n" }).to_string();
    third.call(&[("replace_file", &new)]);
    let fourth = run.next(&asked);
    assert_eq!(run.on_disk("a.txt"), "new\n");
    assert_eq!(fourth.body.matches(LEFT).count(), 1);
    let before = fourth.results();
    run.press("esc");
    run.stopped();
    // It is the same in the file, and is not in the result there.
    let kept = run.kept();
    assert_eq!(kept[3]["note"], note);
    assert_eq!(kept[3]["calls"][1]["result"], "1: text\n");
    run.reopen();
    run.press("enter");
    assert_eq!(run.next(&asked).results(), before);
}

#[test]
fn the_warning_can_be_off_and_is_not_given_without_a_limit() {
    for settings in ["max-steps = 1", "max-steps = 3\nwarn-steps = 'off'"] {
        let (mut run, asked) = workspace("tools = 'on'");
        set(&mut run, "server =", &format!("{settings}\nserver ="));
        run.header("small");
        run.send("one");
        loop {
            let next = run.next(&asked);
            assert!(!next.body.contains("[yoke"), "{settings}");
            if next.body.contains(tools::NO_MORE) {
                break;
            }
            next.call(&[READ]);
        }
    }
}
