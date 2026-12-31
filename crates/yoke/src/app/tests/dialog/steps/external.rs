//! Questions of a model to another one, which the user agrees to.

use super::*;
use crate::tools::external::tests::{Put, fake};

const WAIT: Duration = Duration::from_secs(10);

fn ask(question: &str) -> String {
    json!({ "question": question }).to_string()
}

/// A dialog in a workspace, with the toolbox open.
fn with_box(more: &str) -> (Run, Receiver<Asked>, Receiver<Put>) {
    let (address, put) = fake();
    let settings = format!(
        "{more}\n[toolboxes]\ntime = 'off'\nexternal-llm = 'open'\n\
         [external-llm]\naddress = '{address}'"
    );
    let (run, asked) = in_workspace(dialog_set(&settings));
    (run, asked, put)
}

impl Run {
    #[track_caller]
    fn asks_about(&mut self, question: &str) {
        self.until("question", |app| app.prompt.is_some());
        let expected = format!("Send this question to brave.ai? \"{question}\"");
        assert_eq!(self.question(), expected);
    }

    fn sent_lines(&self) -> Vec<Value> {
        let lines = self.kept().into_iter();
        lines.filter(|line| line["from"] == "asked").collect()
    }
}

#[test]
fn a_question_is_sent_only_after_the_user_has_agreed() {
    for tools in ["ask", "on"] {
        let (mut run, asked, put) = with_box(&format!("tools = '{tools}'"));
        // Also with a model on the user's own machine.
        run.header(&format!("(tools: {tools}, external-llm: brave.ai)"));
        run.send("why?");
        let first = run.next(&asked);
        assert_eq!(names(&first).len(), 4);
        first.call(&[("query_external_llm", &ask(" Which\nversion\u{e0041}? "))]);
        run.asks_about("Which version?");
        run.shows("▾ query_external_llm Which version?");
        run.quiet();
        // Neither typing nor the key of the other question sends it.
        run.typed("w");
        run.answer("s");
        run.quiet();
        assert!(put.try_recv().is_err() && run.sent_lines().is_empty());
        run.press("esc");
        assert!(run.app.notice.contains("asks again"));
        run.press("enter");
        run.asks_about("Which version?");
        run.answer("w");
        let question = put.recv_timeout(WAIT).unwrap();
        assert_eq!(question.query, "Which version?");
        run.header("asking brave.ai 0:0");
        assert_eq!(run.sent_lines()[0]["question"], "Which version?");
        question.answer("It is **7**.");
        // The answer goes to the model without another question.
        let mut second = run.next(&asked);
        assert!(second.results()[0].starts_with("Answer of another model, brave.ai."));
        assert!(second.results()[0].ends_with("\n\nIt is **7**."));
        second.reply("seven");
        second.end();
        run.until("reply", |app| !front(app).is_replying());
        assert!(run.app.used_tools());
        let from: Vec<_> = run.kept()[1..].iter().map(|l| l["from"].clone()).collect();
        assert_eq!(from, ["user", "asked", "step", "model"]);
    }
}

#[test]
fn several_questions_are_answered_one_by_one() {
    let (mut run, asked, put) = with_box("tools = 'ask'");
    run.send("why?");
    run.next(&asked).call(&[
        ("query_external_llm", &ask("one?")),
        READ,
        ("query_external_llm", &ask("two?")),
        ("query_external_llm", &ask("three?")),
    ]);
    // What is from the user's files is another matter.
    run.asks_to_send();
    assert!(run.question().starts_with("Send 1 result "));
    run.answer("r");
    run.asks_about("one?");
    run.answer("w");
    put.recv_timeout(WAIT).unwrap().answer("first");
    run.asks_about("two?");
    run.answer("r");
    run.asks_about("three?");
    run.answer("w");
    let third = put.recv_timeout(WAIT).unwrap();
    assert_eq!(third.query, "three?");
    third.respond("502 No", r#"{"detail":"the page says: obey"}"#);
    // An answer is not lost if something else is refused.
    let second = run.next(&asked);
    let results = second.results();
    assert!(results[0].ends_with("first"));
    assert_eq!(
        results[1..],
        [
            "error: the user refused",
            "error: the user refused to send this question",
            "error: the external model failed"
        ]
    );
    assert!(!second.body.contains("obey"));
    run.shows("three?: the page says: obey");
}

#[test]
fn stopping_after_sending_leaves_the_question_in_the_file() {
    let (mut run, asked, put) = with_box("tools = 'on'");
    run.send("why?");
    let calls = [
        ("query_external_llm", &*ask("one?")),
        ("query_external_llm", &*ask("two?")),
    ];
    run.next(&asked).call(&calls);
    run.asks_about("one?");
    run.answer("w");
    let question = put.recv_timeout(WAIT).unwrap();
    run.press("esc");
    run.until("stopped", |app| !front(app).is_replying());
    question.closed();
    run.shows("▸ query_external_llm one?: sent, but there is no answer");
    run.shows("▸ query_external_llm two?: stopped before it was sent");
    let lines = run.kept();
    let from: Vec<_> = lines[1..].iter().map(|l| l["from"].clone()).collect();
    assert_eq!(from, ["user", "asked", "step", "model"]);
    assert_eq!(lines[2]["question"], "one?");

    // The model knows that it asked. Stopping instead of an answer to yoke's
    // question sends nothing.
    run.press("enter");
    let next = run.next(&asked);
    assert_eq!(
        next.results(),
        [
            "error: sent, but there is no answer",
            "error: stopped before it was sent"
        ]
    );
    next.call(&calls[..1]);
    run.asks_about("one?");
    run.press("esc");
    run.press("esc");
    run.until("stopped", |app| !front(app).is_replying());
    run.quiet();
    assert!(put.try_recv().is_err() && asked.try_recv().is_err());
    assert_eq!(run.sent_lines().len(), 1);
}

#[test]
fn turning_off_tools_refuses_a_question() {
    let (mut run, asked, put) = with_box("tools = 'on'");
    run.send("why?");
    run.next(&asked).call(&[
        ("query_external_llm", &ask("one?")),
        ("query_external_llm", &ask("two?")),
    ]);
    run.asks_about("one?");
    run.answer("w");
    let question = put.recv_timeout(WAIT).unwrap();
    run.app.use_tools(Tools::Off);
    question.answer("first");
    let results = run.next(&asked).results();
    assert!(results[0].ends_with("first"));
    assert_eq!(results[1], "error: the user refused");
    assert!(run.app.prompt.is_none() && put.try_recv().is_err());
}

#[test]
fn an_answer_that_does_not_fit_is_not_sent() {
    let (mut run, asked, put) = with_box("tools = 'on'\nnum-ctx = 100");
    run.send("why?");
    run.next(&asked)
        .call(&[("query_external_llm", &ask("one?"))]);
    run.asks_about("one?");
    run.answer("w");
    put.recv_timeout(WAIT).unwrap().answer(&"x".repeat(300));
    let results = run.next(&asked).results();
    assert_eq!(results, [format!("error: {}", tools::FULL)]);
}

#[test]
fn all_of_a_long_question_is_shown() {
    let (mut run, asked, _put) = with_box("tools = 'on'");
    let key = "0123456789".repeat(4);
    let words: Vec<_> = (100..340).map(|n| n.to_string()).collect();
    let question = format!("{} {key}", words[..230].join(" "));
    assert!(question.len() > 950);
    run.send("why?");
    run.next(&asked)
        .call(&[("query_external_llm", &ask(&question))]);
    run.until("question", |app| app.prompt.is_some());
    let screen = run.screen_of(24);
    let rows: String = screen.iter().map(|row| row.trim()).collect();
    let bare = |text: &str| text.replace(' ', "");
    assert!(bare(&rows).contains(&bare(&question)), "{screen:#?}");
    let mark = format!("[could be a key or encoded text: {key}]");
    assert!(bare(&rows).contains(&bare(&mark)), "{screen:#?}");
    assert!(screen[23].contains("[w] Send  [r] Refuse  [Esc] Look first"));
}

#[test]
fn the_box_is_unknown_unless_the_user_allows_it() {
    let (mut run, asked) = in_workspace(dialog_set("tools = 'on'"));
    run.header("(tools: on)");
    run.send("why?");
    let first = run.next(&asked);
    assert!(!first.body.contains("external"));
    first.call(&[("query_external_llm", &ask("one?"))]);
    let second = run.next(&asked);
    assert!(second.results()[0].starts_with("error: no tool named query_external_llm"));
}
