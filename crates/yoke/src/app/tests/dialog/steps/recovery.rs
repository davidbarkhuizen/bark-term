//! What is left of a question that was interrupted.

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
    again.breaks_off();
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
    run.next(&asked).breaks_off();
    run.stopped();
    run.shows("ended the reply early. 1 step is");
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
