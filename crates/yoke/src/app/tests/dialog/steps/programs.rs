//! Programs that a model has written, which the user agrees to once.

use yoke_test::servers::{Keeper, lab};

use super::*;
use crate::approval::{Approval, Classifier, Decision};

const WORK: (&str, &str) = ("work", r#"{"text":"build"}"#);
const RUN: (&str, &str) = ("run", r#"{"text":"one"}"#);
const AGAIN: (&str, &str) = ("run", r#"{"text":"two"}"#);
const QUESTION: &str = "Let this dialog run programs on sandbox-host?";

/// A dialog that can use a server with them, on another machine.
fn with_lab(tools: &str) -> (Run, Receiver<Asked>, Keeper) {
    let (run, asked) = dialog_set(&format!(
        "tools = '{tools}'\n[toolboxes]\ntime = 'off'\nbench = 'open'"
    ));
    let keeper = Keeper::new(&run.path("tool-servers"), lab());
    keeper.on("sandbox-host");
    (run, asked, keeper)
}

fn done(keeper: &Keeper) -> Vec<String> {
    keeper.now().done.clone()
}

#[test]
fn nothing_runs_before_the_user_agrees_and_one_answer_is_enough() {
    for tools in ["ask", "on"] {
        let (mut run, asked, keeper) = with_lab(tools);
        run.send("go");
        run.next(&asked).call(&[WORK, RUN]);
        run.asks(QUESTION);
        run.header("waiting for you");
        run.shows("[wants to run a program: run]");
        run.shows("text: one");
        // Not even what comes before it in the step. No other key agrees.
        for key in ["s", "w", "c", "a"] {
            run.answer(key);
        }
        run.quiet();
        assert!(done(&keeper).is_empty() && run.app.prompt.is_some());
        run.press("esc");
        assert!(run.app.notice.contains("asks again"));
        run.press("enter");
        run.asks(QUESTION);
        run.answer("x");
        let second = run.next(&asked);
        assert_eq!(second.results(), ["done 1", "done 2"]);
        run.header("but no workspace, programs, bench)");

        // One answer holds for the dialog.
        second.call(&[AGAIN]);
        let third = run.next(&asked);
        assert_eq!(third.results()[2], "done 3");
        run.ends(third, "yes");
        run.send("more");
        run.next(&asked).call(&[RUN]);
        let fourth = run.next(&asked);
        assert_eq!(fourth.results()[3], "done 4");
        run.ends(fourth, "yes");
        let by: Vec<_> = run.kept_calls().iter().map(|c| c["by"].clone()).collect();
        let user = Value::from("user");
        assert_eq!(by, [Value::Null, user.clone(), user.clone(), user]);

        // One that is opened again asks again.
        run.reopen();
        run.send("more");
        run.next(&asked).call(&[RUN]);
        run.asks(QUESTION);
        assert_eq!(done(&keeper).len(), 4);
    }
}

#[test]
fn refusing_leaves_the_rest_and_the_next_one_asks_again() {
    let (mut run, asked, keeper) = with_lab("on");
    run.send("go");
    run.next(&asked).call(&[WORK, RUN]);
    run.asks(QUESTION);
    run.answer("r");
    let second = run.next(&asked);
    assert_eq!(second.results(), ["done 1", "error: the user refused"]);
    assert_eq!(done(&keeper), ["build"]);
    second.call(&[RUN]);
    run.asks(QUESTION);
    // Stopping instead of an answer runs nothing.
    run.press("esc");
    run.press("esc");
    run.ended();
    run.quiet();
    assert_eq!(done(&keeper), ["build"]);
    // Turning off tools is a refusal too, and ends what the server keeps.
    run.send("go on");
    run.next(&asked).call(&[RUN]);
    run.asks(QUESTION);
    run.app.use_tools(Tools::Off);
    // An answer that comes too late means nothing.
    run.answer("x");
    let last = run.next(&asked);
    assert_eq!(last.results().last().unwrap(), "error: the user refused");
    keeper.until("end", |bench| bench.contexts.is_empty());
    assert_eq!(done(&keeper), ["build"]);
}

#[test]
fn what_was_agreed_can_be_taken_back_while_something_runs() {
    let (mut run, asked, keeper) = with_lab("on");
    run.app.run_command(Command::TogglePrograms);
    assert_eq!(run.app.notice, "no tool of this dialog runs programs");
    run.send("go");
    run.next(&asked).call(&[RUN]);
    run.asks(QUESTION);
    run.answer("x");
    let second = run.next(&asked);
    keeper.set(|bench| bench.hold = true);
    second.call(&[AGAIN, RUN]);
    run.until("call", |_| keeper.now().done.len() == 2);
    run.header("running programs");
    run.app.run_command(Command::TogglePrograms);
    assert!(run.app.notice.starts_with("programs are stopped"));
    // The dialog goes on, and the later call does not even begin.
    let third = run.next(&asked);
    assert_eq!(third.results()[1..], ["error: the user stopped this"; 2]);
    keeper.until("end", |bench| bench.contexts.is_empty());
    keeper.set(|bench| bench.hold = false);
    assert_eq!(done(&keeper), ["one", "two"]);

    // The next one is asked about, and hears that the state is gone.
    third.call(&[RUN]);
    run.asks(QUESTION);
    run.answer("x");
    let fourth = run.next(&asked);
    let gone = "error: the state of this tool is gone";
    assert!(fourth.results()[3].starts_with(gone));
    run.ends(fourth, "yes");

    // The command also agrees in advance.
    run.app.run_command(Command::TogglePrograms);
    run.app.run_command(Command::TogglePrograms);
    run.until("agreed", |app| {
        app.notice
            .starts_with("the model may run programs on sandbox-host")
    });
    run.send("more");
    run.next(&asked).call(&[RUN]);
    let fifth = run.next(&asked);
    assert!(fifth.results()[4].starts_with(gone));
    fifth.call(&[RUN]);
    assert_eq!(run.next(&asked).results()[5], "done 3");
}

#[test]
fn another_machine_is_another_question() {
    let (mut run, asked, keeper) = with_lab("on");
    run.send("go");
    run.next(&asked).call(&[RUN]);
    run.asks(QUESTION);
    run.answer("x");
    let second = run.next(&asked);
    // As if the connection is gone, and the server was started here.
    keeper.set(|bench| bench.machine = None);
    keeper.back();
    second.call(&[AGAIN]);
    run.asks("Let this dialog run programs with lab?");
    assert_eq!(done(&keeper), ["one"]);
    run.answer("x");
    let third = run.next(&asked);
    assert_eq!(third.results()[1], "done 2");
    // Without a server, there is nothing to ask.
    keeper.away();
    third.call(&[RUN]);
    let fourth = run.next(&asked);
    assert!(fourth.results()[2].starts_with("error: the tool cannot be reached"));
}

#[test]
fn nobody_is_asked_in_yolo_mode() {
    let (mut run, asked, keeper) = with_lab("ask");
    run.send("go");
    run.next(&asked).call(&[RUN]);
    run.asks(QUESTION);
    run.app.run_command(Command::ToggleYolo);
    assert!(run.app.prompt.is_none());
    let second = run.next(&asked);
    assert_eq!(second.results(), ["done 1"]);
    run.shows("▸ run one [yolo]");
    second.call(&[AGAIN]);
    let third = run.next(&asked);
    assert_eq!(third.results()[1], "done 2");
    // What it allowed does not count afterwards.
    run.app.run_command(Command::ToggleYolo);
    third.call(&[RUN]);
    run.asks(QUESTION);
    assert_eq!(done(&keeper).len(), 2);
}

#[test]
fn a_classifier_answers_for_one_step() {
    let (mut run, asked, keeper) = with_lab("on");
    let stand_in = |answer| Approval::Classifier(Classifier::StandIn(answer));
    run.app.set_approval(stand_in(Decision::Allow));
    run.send("go");
    run.next(&asked).call(&[RUN]);
    let second = run.next(&asked);
    assert_eq!(second.results(), ["done 1"]);
    run.app.set_approval(stand_in(Decision::Refuse));
    second.call(&[AGAIN]);
    let third = run.next(&asked);
    assert_eq!(third.results()[1], "error: not allowed");
    run.shows("refused by the stand-in, set to refuse");
    run.app.set_approval(stand_in(Decision::Ask));
    third.call(&[RUN]);
    run.asks(&format!("{QUESTION} (stand-in: set to ask)"));
    run.app.set_approval(Approval::Settings);
    run.answer("x");
    assert_eq!(run.next(&asked).results()[2], "done 2");
    assert_eq!(done(&keeper).len(), 2);
}

#[test]
fn another_workspace_ends_what_runs() {
    let (run, asked, keeper) = with_lab("on");
    let (mut run, asked) = in_workspace((run, asked));
    run.send("go");
    run.next(&asked).call(&[RUN]);
    run.asks(QUESTION);
    run.answer("x");
    let second = run.next(&asked);
    run.ends(second, "yes");
    assert_eq!(keeper.now().contexts.len(), 1);
    let other = run.path("other");
    fs::create_dir(&other).unwrap();
    run.app.open_folder(other);
    keeper.until("end", |bench| bench.contexts.is_empty());
    run.back();
    run.send("more");
    run.next(&asked).call(&[RUN]);
    run.asks(QUESTION);
}
