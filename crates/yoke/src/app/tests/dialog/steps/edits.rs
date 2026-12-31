//! Changes to files that a model proposes.

use super::*;
use crate::document::Document;

const DONE: &str = "changed a.txt at line 1, and saved it";

pub(super) fn edit(path: &str, old: &str, new: &str) -> String {
    json!({ "path": path, "old_text": old, "new_text": new }).to_string()
}

impl Run {
    #[track_caller]
    fn asks_to_change(&mut self, question: &str) {
        self.until("question", |app| app.prompt.is_some());
        assert_eq!(self.question(), question);
    }

    fn tab(&mut self, name: &str) -> &mut Document {
        let path = self.path(name);
        let mut all = self.app.documents.iter_mut();
        all.find(|d| d.path.as_ref() == Some(&path)).expect(name)
    }

    fn tab_text(&mut self, name: &str) -> String {
        self.tab(name).buffer.rope().to_string()
    }

    fn tabs(&self) -> usize {
        self.app.documents.len()
    }

    fn open_tab(&mut self, name: &str) {
        self.app.open(self.path(name), false);
        self.until("opened", |app| app.wait.is_none());
    }

    /// The dialog is the first tab.
    fn back(&mut self) {
        self.app.show(0);
        self.app.focus = Focus::Editor;
        self.quiet();
    }
}

#[test]
fn a_change_is_made_in_a_tab_if_the_user_agrees() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    run.header("(tools: on, edits)");
    fs::write(run.path("b.txt"), "one\r\ntwo\r\nthree\r\nfour\r\n").unwrap();
    run.send("fix");
    let first = run.next(&asked);
    assert_eq!(first.json()["tools"].as_array().unwrap().len(), 6);
    first.call(&[
        ("edit_file", &edit("b.txt", "two", "2\nmore")),
        ("edit_file", &edit("a.txt", "text", "words")),
        ("edit_file", &edit("b.txt", "four\n", "")),
    ]);
    // Also with tools on, and all of it is shown.
    run.asks_to_change("Make 3 changes in 2 files?");
    run.shows("- four");
    let screen = run.screen_of(40);
    let at = screen
        .iter()
        .position(|row| row.starts_with("▾ edit_file b.txt, line 2"))
        .unwrap();
    let wanted = [
        "b.txt:2", "  one", "- two", "+ 2", "+ more", "  three", "  four",
    ];
    assert_eq!(screen[at + 1..=at + wanted.len()], wanted);
    run.quiet();
    assert!(asked.try_recv().is_err());
    assert_eq!((run.tabs(), run.kept().len()), (1, 2));
    run.app.asked_at = None;

    run.press("esc");
    assert!(run.app.notice.contains("asks again"));
    run.typed("next");
    run.press("enter");
    run.asks_to_change("Make 3 changes in 2 files?");
    run.typed("c");
    let second = run.next(&asked);
    assert_eq!(second.results()[1], DONE);
    // The tabs are there, but not in front, and all is saved.
    assert_eq!((run.tabs(), run.app.current), (3, 0));
    assert_eq!((run.text(), run.app.focus), ("next".into(), Focus::Editor));
    assert_eq!(run.tab_text("a.txt"), "words\n");
    assert_eq!(run.tab_text("b.txt"), "one\r\n2\r\nmore\r\nthree\r\n");
    assert_eq!(fs::read_to_string(run.path("a.txt")).unwrap(), "words\n");
    let saved = fs::read_to_string(run.path("b.txt")).unwrap();
    assert_eq!(saved, "one\r\n2\r\nmore\r\nthree\r\n");
    assert!(!run.tab("b.txt").modified() && run.tab("b.txt").crlf);
    // It is one step to undo, and folded now.
    assert!(run.tab("b.txt").buffer.undo());
    assert!(run.tab("b.txt").modified());
    assert!(!run.tab("b.txt").buffer.undo());
    let screen = run.shows("▸ edit_file b.txt, line 2");
    assert!(!screen.iter().any(|row| row.contains("+ more")));
    let kept = run.kept();
    assert_eq!(kept[1]["edits"], true);
    assert_eq!(kept[2]["calls"][1]["result"], DONE);

    // Refusing. The dialog in the file has only what is true.
    second.call(&[("edit_file", &edit("a.txt", "words", "x"))]);
    run.asks_to_change("Make 1 change in a.txt?");
    run.answer("r");
    let mut third = run.next(&asked);
    assert_eq!(third.results()[3], "error: the user refused");
    assert_eq!(run.tab_text("a.txt"), "words\n");

    // A link in the row goes there.
    third.reply("done");
    third.end();
    run.header("7 tokens");
    run.app.focus = Focus::Preview;
    for _ in 0..9 {
        let address = run
            .app
            .document()
            .page()
            .unwrap()
            .address()
            .unwrap_or("")
            .to_owned();
        if address == "./b.txt#L2" {
            break;
        }
        run.press("tab");
        let on_change = run.app.document().page().unwrap().address() == Some("fold:1");
        if on_change {
            run.press("enter");
            run.shows("b.txt:2");
        }
    }
    run.press("enter");
    let path = run.path("b.txt");
    run.until("file", |app| {
        app.documents[app.current].path.as_ref() == Some(&path)
    });
}

#[test]
fn sending_and_changing_are_two_questions() {
    let (mut run, asked) = workspace("tools = 'ask'\nedits = 'ask'");
    let change = edit("a.txt", "text", "words");
    run.send("fix");
    run.next(&asked).call(&[READ, ("edit_file", &change)]);
    run.asks_to_send();
    assert!(
        run.question().starts_with("Send 1 result (1 KB)"),
        "{}",
        run.question()
    );
    // Refusing one is not refusing the other, and the keys differ.
    run.answer("r");
    run.asks_to_change("Make 1 change in a.txt?");
    run.answer("s");
    assert!(run.app.prompt.is_some());
    run.answer("c");
    let second = run.next(&asked);
    assert_eq!(second.results(), ["error: the user refused", DONE]);

    // Whether a text is there is something that was found.
    second.call(&[("edit_file", &change)]);
    run.asks_to_send();
    run.quiet();
    assert!(asked.try_recv().is_err());
    run.answer("a");
    let third = run.next(&asked);
    assert!(third.results()[2].contains("old_text is not in a.txt"));
    third.call(&[("edit_file", &edit("a.txt", "words", "text"))]);
    run.asks_to_change("Make 1 change in a.txt?");
}

#[test]
fn a_change_is_made_only_to_the_text_it_was_shown_for() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    fs::write(run.path("b.txt"), "b\n").unwrap();
    run.open_tab("a.txt");
    run.back();
    run.send("fix");
    let calls = |a: &str| {
        [
            ("edit_file", edit("a.txt", a, "A")),
            ("edit_file", edit("b.txt", "b", "B")),
        ]
    };
    let call = |asked: Asked, a: &str| {
        let calls = calls(a);
        let calls: Vec<_> = calls
            .iter()
            .map(|(name, call)| (*name, call.as_str()))
            .collect();
        asked.call(&calls);
    };
    let question = "Make 2 changes in 2 files?";
    let unsaved = "Make 2 changes in 2 files? a.txt has unsaved text of yours, so it is \
                   changed but not saved.";
    call(run.next(&asked), "text");
    run.asks_to_change(question);

    // It still fits, so the user sees it again.
    run.tab("a.txt").buffer.insert("new ");
    run.answer("c");
    run.until("again", |app| app.prompt.is_some());
    assert!(run.app.notice.contains("look at the changes again"));
    assert_eq!(
        (run.tab_text("a.txt"), run.tabs()),
        ("new text\n".into(), 2)
    );
    run.shows("+ new A");

    // Another program has changed the other file, and neither is changed.
    fs::write(run.path("b.txt"), "other\n").unwrap();
    run.answer("c");
    let second = run.next(&asked);
    let expected = "error: the file has changed meanwhile. Read it again";
    assert_eq!(second.results(), [expected, expected]);
    assert_eq!(
        (run.tab_text("a.txt"), run.tabs()),
        ("new text\n".into(), 2)
    );

    // Its tab was closed, or it was opened.
    fs::write(run.path("b.txt"), "b\n").unwrap();
    call(second, "text");
    run.asks_to_change(unsaved);
    run.press("esc");
    run.open_tab("b.txt");
    let place = run.path("a.txt");
    run.app
        .documents
        .retain(|d| d.path.as_ref() != Some(&place));
    run.back();
    run.press("enter");
    run.asks_to_change(question);
    run.answer("c");
    run.until("again", |app| app.prompt.is_some());
    run.answer("c");
    run.next(&asked);
    assert_eq!(
        (run.tab_text("a.txt"), run.tab_text("b.txt")),
        ("A\n".into(), "B\n".into())
    );
}

#[test]
fn a_change_that_was_not_made_never_looks_made() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'\nnum-ctx = 1000");
    let change = edit("a.txt", "text", "words");
    let call = [("edit_file", change.as_str())];
    let question = "Make 1 change in a.txt?";

    // Stopping while the user is asked.
    run.send("one");
    run.next(&asked).call(&call);
    run.asks_to_change(question);
    run.press("esc");
    run.press("esc");
    run.shows("[stopped: not part of what is sent next]");
    run.shows("edit_file a.txt: stopped before it was made");
    assert_eq!(run.tabs(), 1);

    // Turning edits or tools off.
    run.press("enter");
    let next = run.next(&asked);
    assert_eq!(next.json()["messages"].as_array().unwrap().len(), 1);
    next.call(&call);
    run.asks_to_change(question);
    run.press("esc");
    run.app.run_command(Command::ToggleEdits);
    let second = run.next(&asked);
    assert_eq!(second.results(), ["error: the user refused"]);
    // The same tools are listed, but this one does nothing.
    assert_eq!(second.json()["tools"].as_array().unwrap().len(), 6);
    second.call(&call);
    let third = run.next(&asked);
    assert!(third.results()[1].contains("no tool named edit_file"));
    run.press("esc");
    third.closed();
    run.until("stopped", |app| !front(app).is_replying());
    run.app.run_command(Command::ToggleEdits);
    run.press("enter");
    run.next(&asked).call(&call);
    run.asks_to_change(question);
    run.press("esc");
    run.app.use_tools(Tools::Off);
    assert_eq!(run.next(&asked).results()[2], "error: the user refused");
    assert_eq!(
        (run.tabs(), fs::read_to_string(run.path("a.txt")).unwrap()),
        (1, "text\n".into())
    );
}

#[test]
fn a_question_after_a_stopped_change_knows_of_it() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    run.send("fix");
    run.next(&asked)
        .call(&[("edit_file", &edit("a.txt", "text", "text\nmore"))]);
    run.asks_to_change("Make 1 change in a.txt?");
    run.answer("c");
    let second = run.next(&asked);
    run.press("esc");
    second.closed();
    run.shows("[stopped. 1 step is kept.");
    assert_eq!(run.tab_text("a.txt"), "text\nmore\n");
    run.send("go on");
    let body = run.next(&asked).json();
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages[2]["role"], "tool");
    assert!(
        messages[2]["content"]
            .as_str()
            .unwrap()
            .starts_with("changed a.txt at line 2")
    );
    assert!(messages[3]["content"].as_str().unwrap().ends_with("go on"));
}

#[test]
fn edits_are_allowed_for_a_dialog() {
    let (mut run, _asked) = workspace("tools = 'off'");
    run.app.run_command(Command::ToggleEdits);
    assert!(run.app.notice.contains("turn on tools first"));
    run.app.use_tools(Tools::Ask);
    run.app.run_command(Command::ToggleEdits);
    run.header("(tools: ask, edits)");
    run.app.run_command(Command::ToggleEdits);
    run.header("(tools: ask)");
    run.press("ctrl+n");
    run.app.run_command(Command::ToggleEdits);
    assert_eq!(run.app.notice, "only in an LLM dialog");
}

#[test]
fn stopping_edits_counts_before_the_question_about_them() {
    let (mut run, asked) = workspace("tools = 'ask'\nedits = 'ask'");
    run.send("fix");
    run.next(&asked)
        .call(&[READ, ("edit_file", &edit("a.txt", "text", "words"))]);
    run.asks_to_send();
    run.press("esc");
    run.app.run_command(Command::ToggleEdits);
    run.press("enter");
    run.asks_to_send();
    run.answer("s");
    let second = run.next(&asked);
    assert_eq!(second.results(), ["1: text\n", "error: the user refused"]);
    assert_eq!(run.tabs(), 1);
}
