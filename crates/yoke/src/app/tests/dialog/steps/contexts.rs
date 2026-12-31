//! Tool servers that keep a state for a dialog.

use yoke_test::servers::{Keeper, bench};

use super::*;

const WORK: (&str, &str) = ("work", r#"{"text":"one"}"#);
const MORE: (&str, &str) = ("work", r#"{"text":"two"}"#);

/// A dialog that can use one.
fn with_bench() -> (Run, Receiver<Asked>, Keeper) {
    let (run, asked) = dialog_set("tools = 'ask'\n[toolboxes]\ntime = 'off'\nbench = 'open'");
    let keeper = Keeper::new(&run.path("tool-servers"), bench());
    (run, asked, keeper)
}

/// How many requests of this kind there were.
fn count(keeper: &Keeper, kind: &str) -> usize {
    let now = keeper.now();
    now.requests
        .iter()
        .filter(|request| *request == kind)
        .count()
}

#[test]
fn a_state_lasts_as_long_as_the_tab_of_its_dialog() {
    let (mut run, asked, keeper) = with_bench();
    run.send("go");
    run.next(&asked).call(&[WORK, MORE]);
    let second = run.next(&asked);
    assert_eq!(second.results(), ["done 1", "done 2"]);
    run.ends(second, "yes");
    run.send("again");
    run.next(&asked).call(&[WORK]);
    let next = run.next(&asked);
    assert_eq!(next.results()[2], "done 3");
    run.ends(next, "yes");
    assert_eq!(count(&keeper, "PUT context"), 1);

    // One that is opened again begins anew, and the model hears that.
    run.reopen();
    keeper.until("end", |bench| bench.contexts.is_empty());
    run.send("more");
    run.next(&asked).call(&[WORK]);
    let next = run.next(&asked);
    let results = next.results();
    let gone = "error: the state of this tool is gone, with all files and sessions in it.";
    assert!(results[3].starts_with(gone), "{results:?}");
    next.call(&[WORK]);
    let last = run.next(&asked);
    assert_eq!(last.results()[4], "done 4");
    run.ends(last, "yes");
    assert_eq!(keeper.now().contexts.len(), 1);

    // Another dialog has another one.
    run.press("alt+y");
    run.header("think: default");
    run.send("go");
    run.next(&asked).call(&[WORK]);
    let other = run.next(&asked);
    run.ends(other, "yes");
    assert_eq!(keeper.now().contexts.len(), 2);
    run.app.run_command(Command::CloseTab);
    keeper.until("end", |bench| bench.contexts.len() == 1);
}

#[test]
fn stopping_and_going_on_keeps_the_state() {
    let (mut run, asked, keeper) = with_bench();
    keeper.set(|bench| bench.hold = true);
    run.send("go");
    run.next(&asked).call(&[WORK, MORE]);
    run.until("call", |_| keeper.now().done.len() == 1);
    run.header("using tools");
    run.press("esc");
    run.ended();
    keeper.until("stop", |bench| bench.requests.contains(&"POST stop".into()));
    keeper.set(|bench| bench.hold = false);
    // Nothing was done after the stop.
    run.quiet();
    assert_eq!(keeper.now().done, ["one"]);
    run.app.run_command(Command::SelectAll);
    run.send("again");
    run.next(&asked).call(&[MORE]);
    assert_eq!(run.next(&asked).results(), ["done 2"]);
    assert_eq!(count(&keeper, "PUT context"), 1);
}

#[test]
fn closing_and_quitting_do_not_wait_for_a_call() {
    // The first closes the tab, and the second quits.
    for quits in [false, true] {
        let (mut run, asked, keeper) = with_bench();
        keeper.set(|bench| bench.hold = true);
        run.send("go");
        run.next(&asked).call(&[WORK]);
        run.until("call", |_| keeper.now().done.len() == 1);
        let begun = Instant::now();
        let folder = run.folder.take();
        if quits {
            run.app.close();
        } else {
            run.app.run_command(Command::CloseTab);
        }
        assert!(begun.elapsed() < Duration::from_secs(2));
        keeper.until("end", |bench| bench.contexts.is_empty());
        drop(folder);
    }

    // Nor for a server that does not answer.
    let (mut run, asked, keeper) = with_bench();
    run.send("go");
    run.next(&asked).call(&[WORK]);
    let next = run.next(&asked);
    run.ends(next, "yes");
    let held = keeper.now();
    let begun = Instant::now();
    let folder = run.folder.take();
    run.app.close();
    assert!(begun.elapsed() < Duration::from_secs(2));
    drop(held);
    drop(folder);
}
