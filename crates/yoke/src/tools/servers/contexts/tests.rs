use std::sync::mpsc::{Receiver, channel};

use serde_json::json;
use yoke_test::WAIT;
use yoke_test::servers::{Keeper, bench};

use super::super::tests::{Place, call};
use super::*;
use crate::tools::servers::{Asking, Info};
use crate::tools::{Allowed, Outcome, run};

/// What yoke does without a pause.
fn requests(keeper: &Keeper) -> Vec<String> {
    std::mem::take(&mut keeper.now().requests)
}

/// A dialog with a server that keeps a state.
struct Dialog {
    place: Place,
    allowed: Allowed,
}

impl Dialog {
    fn new(patience: Duration) -> (Self, Keeper) {
        let mut place = Place::new();
        place.servers.contexts = Contexts::with(patience);
        let keeper = Keeper::new(place.servers.folder.as_ref().unwrap(), bench());
        let allowed = place.open(&["bench"]);
        (Self { place, allowed }, keeper)
    }

    fn work(&self, text: &str) -> Outcome {
        self.place
            .run(&self.allowed, "work", &json!({ "text": text }))
    }

    /// Without waiting for the end.
    fn start(&self, text: &str) -> (Asking, Receiver<Outcome>) {
        let tool = self.allowed.served.tool("work").unwrap();
        let arguments = json!({ "text": text });
        let (send, outcome) = channel();
        let report = move |outcome| drop(send.send(outcome));
        let call = call("work", &arguments);
        let arguments = arguments.as_object().unwrap().clone();
        let servers = &self.place.servers;
        let asking = servers.start(&tool, &call, String::new(), arguments, report);
        (asking, outcome)
    }

    fn end(&self) {
        let ends = self.place.servers.end();
        ends.into_iter().for_each(|end| end.join().unwrap());
    }
}

#[test]
fn a_context_is_made_once_and_ends_with_the_dialog() {
    let (dialog, keeper) = Dialog::new(WAIT);
    assert_eq!(dialog.work("one").result, "done 1");
    assert_eq!(dialog.work("two").result, "done 2");
    // Another dialog has its own.
    let other = Dialog {
        place: Place {
            folder: tempfile::tempdir().unwrap(),
            servers: Servers {
                contexts: Contexts::default(),
                ..dialog.place.servers.clone()
            },
        },
        allowed: dialog.allowed.clone(),
    };
    assert_eq!(other.work("three").result, "done 3");
    assert_eq!(keeper.now().contexts.len(), 2);
    dialog.end();
    assert_eq!(keeper.now().contexts.len(), 1);
    let expected = "PUT context, POST call, POST call, PUT context, POST call, DELETE context";
    assert_eq!(requests(&keeper).join(", "), expected);
    // Nothing begins afterwards, and there is nothing more to end.
    assert_eq!(dialog.work("four").result, "error: the user stopped this");
    dialog.end();
    assert!(requests(&keeper).is_empty());
}

#[test]
fn a_server_without_a_state_hears_nothing_of_contexts() {
    let (info, _) = Info::read(&bench()).unwrap();
    assert!(info.context);
    assert_eq!(Info::read(&info.to_json()).unwrap().0, info);
    for (says, expected) in [
        (Value::Null, Ok(false)),
        (false.into(), Ok(false)),
        (
            "yes".into(),
            Err("yoke does not understand its \"context\""),
        ),
    ] {
        let mut info = bench();
        info["context"] = says;
        let read = Info::read(&info).map(|(info, _)| info.context);
        assert_eq!(read, expected.map_err(str::to_owned));
    }
    // One that says it later is not the one that the dialog knows.
    let place = Place::new();
    let mut plain = bench();
    plain["context"] = false.into();
    let fake = yoke_test::servers::Fake::new(place.servers.folder.as_ref().unwrap(), plain);
    let allowed = place.open(&["bench"]);
    let arguments = json!({ "text": "one" });
    thread::scope(|scope| {
        let outcome = scope.spawn(|| place.run(&allowed, "work", &arguments));
        let put = fake.next();
        assert_eq!(put.body, json!({ "arguments": { "text": "one" } }));
        put.text("done");
        assert_eq!(outcome.join().unwrap().result, "done");
    });
    fake.info.lock().unwrap()["context"] = true.into();
    let outcome = place.run(&allowed, "work", &arguments);
    assert_eq!(outcome.result, format!("error: {CHANGED}"));
    assert!(fake.calls.try_recv().is_err());
}

#[test]
fn a_call_is_repeated_and_done_once() {
    let (dialog, keeper) = Dialog::new(WAIT);
    // The answer is lost, twice, and the third time it is there.
    keeper.set(|bench| bench.cut = 2);
    assert_eq!(dialog.work("one").result, "done 1");
    assert_eq!(keeper.now().done, ["one"]);
    assert_eq!(requests(&keeper).len(), 4);

    // It is still working when the call comes again, and is somewhere else.
    keeper.set(|bench| (bench.cut, bench.hold) = (1, true));
    let (_asking, outcome) = dialog.start("two");
    keeper.until("call", |bench| bench.done.len() == 2);
    keeper.start();
    keeper.until("repeat", |bench| bench.requests.len() == 2);
    keeper.set(|bench| bench.hold = false);
    assert_eq!(outcome.recv_timeout(WAIT).unwrap().result, "done 2");
    assert_eq!(keeper.now().done, ["one", "two"]);

    // It never arrived.
    keeper.set(|bench| bench.drop = 1);
    assert_eq!(dialog.work("three").result, "done 3");

    // The server has not kept the answer. The state is still there.
    keeper.set(|bench| (bench.cut, bench.forgets) = (1, true));
    requests(&keeper);
    assert_eq!(dialog.work("four").result, "error: answer lost");
    assert_eq!(requests(&keeper), ["POST call", "POST call"]);
    assert_eq!(dialog.work("five").result, "done 5");
}

#[test]
fn the_model_hears_that_a_state_is_gone() {
    let (dialog, keeper) = Dialog::new(WAIT);
    assert_eq!(dialog.work("one").result, "done 1");
    keeper.restart();
    let outcome = dialog.work("two");
    assert_eq!(outcome.result, format!("error: {GONE}"));
    assert_eq!(
        outcome.why.unwrap(),
        "bench does not have the state any more"
    );
    assert_eq!(keeper.now().done, ["one"]);
    // The next one begins anew.
    assert_eq!(dialog.work("three").result, "done 2");

    // It was restarted while the call was running, so nobody repeats that.
    keeper.set(|bench| (bench.cut, bench.hold) = (1, true));
    let (_asking, outcome) = dialog.start("four");
    keeper.until("call", |bench| bench.done.len() == 3);
    keeper.restart();
    let outcome = outcome.recv_timeout(WAIT).unwrap();
    assert_eq!(outcome.result, format!("error: {GONE_MEANWHILE}"));
    assert_eq!(keeper.now().done, ["one", "three", "four"]);
}

#[test]
fn a_dialog_that_goes_on_hears_that_its_state_is_gone() {
    let (dialog, keeper) = Dialog::new(WAIT);
    dialog.place.servers.contexts.lose("bench");
    assert_eq!(dialog.work("one").result, format!("error: {GONE}"));
    assert!(requests(&keeper).is_empty());
    assert_eq!(dialog.work("two").result, "done 1");
}

#[test]
fn a_call_is_stopped_by_a_request() {
    let (dialog, keeper) = Dialog::new(WAIT);
    keeper.set(|bench| bench.hold = true);
    let (asking, outcome) = dialog.start("one");
    keeper.until("call", |bench| bench.done.len() == 1);
    drop(asking);
    keeper.until("stop", |bench| bench.requests.contains(&"POST stop".into()));
    keeper.set(|bench| bench.hold = false);
    assert!(outcome.recv_timeout(WAIT).is_err());
    // The next one waits until that is over, and keeps the state.
    assert_eq!(dialog.work("two").result, "done 2");
    assert_eq!(keeper.now().contexts.len(), 1);

    // Of a step that was stopped, nothing more begins.
    let mut allowed = dialog.allowed.clone();
    let calls = [call("work", &json!({ "text": "three" }))];
    let stop = AtomicBool::new(true);
    let outcomes = run(None, &dialog.place.servers, &mut allowed, &calls, &stop);
    assert_eq!(outcomes[0].result, "error: stopped");
    assert_eq!(keeper.now().done.len(), 2);
}

#[test]
fn a_call_can_be_stopped_while_the_connection_is_broken() {
    let (dialog, keeper) = Dialog::new(WAIT);
    assert_eq!(dialog.work("one").result, "done 1");
    keeper.set(|bench| (bench.cut, bench.hold) = (1, true));
    let (asking, _outcome) = dialog.start("two");
    keeper.until("call", |bench| bench.done.len() == 2);
    keeper.away();
    drop(asking);
    // Nothing comes again but the stop.
    let before = keeper
        .now()
        .requests
        .iter()
        .filter(|r| *r == "POST call")
        .count();
    keeper.back();
    keeper.until("stop", |bench| bench.requests.contains(&"POST stop".into()));
    let after = keeper
        .now()
        .requests
        .iter()
        .filter(|r| *r == "POST call")
        .count();
    assert!(after <= before + 1, "{:?}", keeper.now().requests);
    keeper.set(|bench| bench.hold = false);
    assert_eq!(dialog.work("three").result, "done 3");
    assert_eq!(keeper.now().done, ["one", "two", "three"]);
}

#[test]
fn a_call_that_was_given_up_is_stopped_before_the_next() {
    let (dialog, keeper) = Dialog::new(Duration::from_millis(300));
    assert_eq!(dialog.work("one").result, "done 1");
    keeper.set(|bench| (bench.cut, bench.hold) = (1, true));
    let (_asking, outcome) = dialog.start("two");
    keeper.until("call", |bench| bench.done.len() == 2);
    keeper.away();
    let outcome = outcome.recv_timeout(WAIT).unwrap();
    assert_eq!(outcome.result, format!("error: {UNKNOWN}"));
    assert!(outcome.why.unwrap().contains("bench: it does not run"));
    keeper.back();
    requests(&keeper);
    // It would never end by itself.
    let (_asking, outcome) = dialog.start("three");
    keeper.until("call", |bench| bench.done.len() == 3);
    assert_eq!(requests(&keeper), ["POST stop", "POST call"]);
    keeper.set(|bench| bench.hold = false);
    assert_eq!(outcome.recv_timeout(WAIT).unwrap().result, "done 3");

    // One that never began is no such case.
    keeper.away();
    let outcome = dialog.work("four");
    assert_eq!(outcome.result, format!("error: {UNREACHABLE}"));
}

#[test]
fn the_end_of_a_dialog_ends_a_call_too() {
    let (dialog, keeper) = Dialog::new(WAIT);
    keeper.set(|bench| bench.hold = true);
    let (asking, _outcome) = dialog.start("one");
    keeper.until("call", |bench| bench.done.len() == 1);
    let ends = dialog.place.servers.end();
    drop(asking);
    let begun = Instant::now();
    finish(&ends);
    assert!(begun.elapsed() < Duration::from_secs(2));
    keeper.until("end", |bench| bench.contexts.is_empty());
    assert_eq!(requests(&keeper).last().unwrap(), "DELETE context");
}
