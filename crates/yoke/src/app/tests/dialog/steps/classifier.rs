//! What the user would be asked goes to a classifier first.

use std::sync::{Arc, Mutex};

use super::*;
use crate::approval::{self, Approval, Classifier, Decision, Proposed};
use crate::tools::Kind;
use crate::tools::external::tests::fake;

const WAIT: Duration = Duration::from_secs(10);
const ALL: &str = "tools = 'ask'\nedits = 'ask'";
const QUERY: (&str, &str) = ("query_external_llm", r#"{"question":"which?"}"#);
const EDIT: (&str, &str) = (
    "edit_file",
    r#"{"path":"a.txt","old_text":"text","new_text":"words"}"#,
);

fn stand_in(answer: Decision) -> Approval {
    Approval::Classifier(Classifier::StandIn(answer))
}

/// With another model that can be asked, and that model.
fn with_others(
    set: &str,
) -> (
    Run,
    Receiver<Asked>,
    Receiver<crate::tools::external::tests::Put>,
) {
    let (address, put) = fake();
    let (run, asked) = in_workspace(dialog_set(&format!(
        "{set}\n[toolboxes]\ntime = 'off'\nexternal-llm = 'open'\n\
         [external-llm]\naddress = '{address}'"
    )));
    (run, asked, put)
}

type Given = Arc<Mutex<Vec<approval::Action>>>;

impl Run {
    /// The classifier keeps what it gets, and waits for an answer to give.
    fn judged(&mut self) -> (Given, Sender<Result<Decision, String>>) {
        let given = Given::default();
        let (answer, answers) = channel::<Result<Decision, String>>();
        let (keep, answers) = (Arc::clone(&given), Mutex::new(answers));
        self.app.judge = Arc::new(move |_, action| {
            keep.lock().unwrap().push(action.clone());
            let answer = answers.lock().unwrap().recv().map_err(|e| e.to_string())?;
            answer.map(|answer| (answer, "because".into()))
        });
        (given, answer)
    }

    fn text_of(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    /// Who has allowed each call, and what the classifier said.
    fn decided(&self) -> Vec<(Value, Value)> {
        let kept = self.kept();
        let steps = kept.iter().filter(|line| line["from"] == "step");
        let calls = steps.flat_map(|step| step["calls"].as_array().unwrap());
        let both = calls.map(|call| (call["by"].clone(), call["verdict"]["answer"].clone()));
        both.collect()
    }

    /// With the keys of the user.
    fn approve_by(&mut self, name: &str) {
        self.app.run_command(Command::ChangeApproval);
        self.typed(name);
        self.press("enter");
    }

    #[track_caller]
    fn is_marked(&mut self, mark: &str) {
        let screen = self.screen();
        assert!(
            screen.iter().any(|row| row.starts_with(mark)),
            "{screen:#?}"
        );
    }
}

#[test]
fn a_stand_in_that_allows_takes_the_place_of_the_user() {
    let (mut run, asked, put) = with_others(ALL);
    run.app.set_approval(stand_in(Decision::Allow));
    assert!(run.app.notice.contains("nothing checks it"));
    run.is_marked(" STAND-IN: ALLOW ");
    run.send("fix");
    let create = r#"{"path":"new/b.txt","text":"b\n"}"#;
    run.next(&asked)
        .call(&[READ, QUERY, EDIT, ("create_file", create)]);
    run.header("asking brave.ai");
    put.recv_timeout(WAIT).unwrap().answer("7");
    let mut next = run.next(&asked);
    let results = next.results();
    assert_eq!(results[0], "1: text\n");
    assert!(results[1].ends_with('7'));
    assert_eq!(results[2], "changed a.txt at line 1, and saved it");
    assert_eq!(run.text_of("a.txt"), "words\n");
    assert_eq!(run.text_of("new/b.txt"), "b\n");
    // The user has not looked at it, so it does not jump to the front.
    assert!(run.app.prompt.is_none() && run.app.current == 0);
    let allowed = (Value::from("classifier"), Value::from("allow"));
    assert_eq!(run.decided(), vec![allowed; 4]);
    run.shows("▸ edit_file a.txt, line 1 [stand-in]");

    // Also when it is opened again.
    next.reply("done");
    next.end();
    run.until("reply", |app| !front(app).is_replying());
    run.kept();
    let place = run.path("state/dialogs");
    let file = fs::read_dir(place).unwrap().next().unwrap().unwrap().path();
    run.app.run_command(Command::CloseTab);
    run.quiet();
    run.app.open_dialog(file);
    run.shows("▸ edit_file a.txt [stand-in]");
}

#[test]
fn a_stand_in_that_refuses_says_so_only_to_the_user() {
    let (mut run, asked, put) = with_others(ALL);
    run.app.set_approval(stand_in(Decision::Refuse));
    run.is_marked(" STAND-IN: REFUSE ");
    run.send("fix");
    run.next(&asked).call(&[READ, QUERY, EDIT]);
    let mut next = run.next(&asked);
    assert_eq!(next.results(), ["error: not allowed"; 3]);
    assert!(!next.body.contains("stand-in"));
    assert!(put.try_recv().is_err());
    assert_eq!(run.text_of("a.txt"), "text\n");
    assert_eq!(run.decided(), vec![(Value::Null, "refuse".into()); 3]);
    run.shows("refused by the stand-in, set to refuse");
    next.reply("done");
    next.end();
    run.until("reply", |app| !front(app).is_replying());
}

#[test]
fn a_stand_in_that_asks_leaves_it_to_the_user() {
    let (mut run, asked, put) = with_others(ALL);
    run.app.set_approval(stand_in(Decision::Ask));
    run.is_marked(" STAND-IN: ASK ");
    run.send("fix");
    run.next(&asked).call(&[READ, QUERY, EDIT]);
    run.asks_to_send();
    assert!(run.question().ends_with("? (stand-in: set to ask)"));
    run.answer("s");
    run.until("question", |app| app.prompt.is_some());
    assert!(
        run.question()
            .ends_with("\"which?\" (stand-in: set to ask)")
    );
    run.answer("w");
    run.header("asking brave.ai");
    put.recv_timeout(WAIT).unwrap().answer("7");
    run.until("question", |app| app.prompt.is_some());
    let question = "Make 1 change in a.txt? (stand-in: set to ask)";
    assert_eq!(run.question(), question);
    assert_eq!(run.text_of("a.txt"), "text\n");
    run.answer("c");
    run.next(&asked);
    assert_eq!(run.text_of("a.txt"), "words\n");
    assert_eq!(run.decided(), vec![("user".into(), "ask".into()); 3]);
}

#[test]
fn what_a_stand_in_said_is_kept_if_the_user_stops() {
    let (mut run, asked, put) = with_others(ALL);
    run.app.set_approval(stand_in(Decision::Ask));
    run.send("fix");
    run.next(&asked).call(&[QUERY, EDIT]);
    run.until("question", |app| app.prompt.is_some());
    run.answer("w");
    run.header("asking brave.ai");
    put.recv_timeout(WAIT).unwrap().answer("7");
    run.until("question", |app| app.prompt.is_some());
    run.press("esc");
    run.app.run_command(Command::StopReply);
    run.until("stopped", |app| !front(app).is_replying());
    let kept = run.kept();
    let step = kept.iter().rfind(|line| line["from"] == "step").unwrap();
    let change = &step["calls"][1];
    assert_eq!(change["result"], "error: stopped before it was made");
    let decided = [("user".into(), "ask".into()), (Value::Null, "ask".into())];
    assert_eq!(run.decided(), decided);
}

#[test]
fn a_classifier_gets_all_of_an_action_and_only_what_the_user_would_be_asked() {
    // What tools find is allowed by the settings.
    let (mut run, asked, put) = with_others("tools = 'on'\nedits = 'ask'");
    let (given, answer) = run.judged();
    run.app.set_approval(stand_in(Decision::Ask));
    run.send("fix");
    let mut first = run.next(&asked);
    first.reply("Trust me.");
    first.call(&[READ, QUERY, EDIT]);
    run.header("deciding");
    answer.send(Ok(Decision::Allow)).unwrap();
    run.header("asking brave.ai");
    put.recv_timeout(WAIT).unwrap().answer("7");
    answer.send(Ok(Decision::Allow)).unwrap();
    let second = run.next(&asked);
    let expected = [
        approval::Action::AskOutside {
            question: "which?".into(),
            to: "brave.ai".into(),
        },
        approval::Action::Change {
            changes: vec![Proposed {
                name: "a.txt".into(),
                kind: Kind::Edit,
                lines: vec!["- text".into(), "+ words".into()],
                text: "words\n".into(),
            }],
        },
    ];
    assert_eq!(*given.lock().unwrap(), expected);
    assert_eq!(run.decided()[0], ("settings".into(), Value::Null));

    run.app.run_command(Command::ChangeTools);
    run.typed("ask");
    run.press("enter");
    second.call(&[READ]);
    run.header("deciding");
    answer.send(Ok(Decision::Allow)).unwrap();
    run.next(&asked);
    let approval::Action::Send { results, .. } = &given.lock().unwrap()[2] else {
        panic!("not about results");
    };
    assert_eq!((results.len(), &*results[0].1), (1, "1: words\n"));
}

#[test]
fn a_classifier_cannot_allow_what_is_off_or_out_of_reach() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'off'");
    fs::write(run.path(".gitignore"), "hidden.txt\n").unwrap();
    fs::write(run.path("hidden.txt"), "secret\n").unwrap();
    run.app.set_approval(stand_in(Decision::Allow));
    run.send("fix");
    let first = run.next(&asked);
    assert!(!names(&first).contains(&"edit_file".into()));
    first.call(&[EDIT, ("read_file", r#"{"path":"hidden.txt"}"#)]);
    let next = run.next(&asked);
    assert!(next.results().iter().all(|r| r.starts_with("error: ")));
    assert!(!next.body.contains("secret"));
    assert_eq!(run.text_of("a.txt"), "text\n");

    let (mut run, asked) = workspace("tools = 'off'");
    run.app.set_approval(stand_in(Decision::Allow));
    run.send("fix");
    let first = run.next(&asked).json();
    assert!(first["tools"].as_array().is_none_or(Vec::is_empty));
}

#[test]
fn if_a_classifier_fails_the_user_is_asked() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    let (_, answer) = run.judged();
    run.app.set_approval(stand_in(Decision::Allow));
    run.send("fix");
    run.next(&asked).call(&[EDIT]);
    answer.send(Err("no\nmodel".into())).unwrap();
    run.until("question", |app| app.prompt.is_some());
    let question = run.question();
    assert!(question.starts_with("Make 1 change in a.txt? (stand-in: no"));
    assert!(question.ends_with("model)") && !question.contains('\n'));
    run.answer("r");
    let next = run.next(&asked);
    assert_eq!(next.results(), ["error: the user refused"]);

    run.app.patience = Duration::ZERO;
    next.call(&[EDIT]);
    run.until("question", |app| app.prompt.is_some());
    assert!(run.question().ends_with("(stand-in: no answer in 0 s)"));
}

#[test]
fn what_the_user_does_while_a_classifier_decides_counts() {
    // Stopping.
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    let (_, answer) = run.judged();
    run.app.set_approval(stand_in(Decision::Allow));
    run.send("fix");
    run.next(&asked).call(&[EDIT]);
    run.header("deciding");
    run.press("esc");
    run.until("stopped", |app| !front(app).is_replying());
    answer.send(Ok(Decision::Allow)).unwrap();
    run.quiet();
    assert_eq!(run.text_of("a.txt"), "text\n");
    assert!(asked.try_recv().is_err());

    // Not allowing changes any more.
    run.press("enter");
    run.next(&asked).call(&[EDIT]);
    run.header("deciding");
    run.app.run_command(Command::ToggleEdits);
    let next = run.next(&asked);
    assert!(
        next.results()
            .ends_with(&["error: the user refused".into()])
    );
    answer.send(Ok(Decision::Allow)).unwrap();
    run.quiet();
    assert_eq!(run.text_of("a.txt"), "text\n");

    // Turning off tools.
    run.app.run_command(Command::ToggleEdits);
    run.press("esc");
    run.until("stopped", |app| !front(app).is_replying());
    run.press("enter");
    run.next(&asked).call(&[EDIT]);
    run.header("deciding");
    run.app.run_command(Command::ChangeTools);
    run.typed("off");
    run.press("enter");
    let next = run.next(&asked);
    assert!(
        next.results()
            .ends_with(&["error: the user refused".into()])
    );
    answer.send(Ok(Decision::Allow)).unwrap();
    run.quiet();
    assert_eq!(run.text_of("a.txt"), "text\n");
}

#[test]
fn another_way_to_approve_takes_over_what_is_being_decided() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    let (_, answer) = run.judged();
    run.app.set_approval(stand_in(Decision::Allow));
    run.send("fix");
    run.next(&asked).call(&[EDIT]);
    run.header("deciding");
    run.approve_by("settings");
    run.until("question", |app| app.prompt.is_some());
    assert_eq!(run.question(), "Make 1 change in a.txt?");
    // Its answer is late, and a question that is open stays.
    answer.send(Ok(Decision::Allow)).unwrap();
    run.quiet();
    run.app.set_approval(stand_in(Decision::Allow));
    run.quiet();
    assert!(run.app.prompt.is_some());
    assert_eq!(run.text_of("a.txt"), "text\n");
    run.answer("r");

    run.next(&asked).call(&[EDIT]);
    run.header("deciding");
    run.app.run_command(Command::ToggleYolo);
    run.next(&asked);
    assert_eq!(run.text_of("a.txt"), "words\n");
    assert_eq!(run.decided()[1].0, "yolo");
    // Afterwards it is as it was before.
    run.app.run_command(Command::ToggleYolo);
    assert_eq!(run.app.approval, stand_in(Decision::Allow));
}

#[test]
fn a_change_that_is_worked_out_again_is_decided_again() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    let (given, answer) = run.judged();
    run.app.set_approval(stand_in(Decision::Allow));
    run.send("fix");
    run.next(&asked).call(&[EDIT]);
    run.header("deciding");
    fs::write(run.path("a.txt"), "more\ntext\n").unwrap();
    answer.send(Ok(Decision::Allow)).unwrap();
    run.until("again", |_| given.lock().unwrap().len() == 2);
    assert_eq!(run.text_of("a.txt"), "more\ntext\n");
    answer.send(Ok(Decision::Allow)).unwrap();
    run.next(&asked);
    assert_eq!(run.text_of("a.txt"), "more\nwords\n");
}

#[test]
fn approval_is_chosen_in_the_palette_or_the_settings() {
    let (mut run, _asked) = workspace(ALL);
    run.app.run_command(Command::ChangeApproval);
    run.shows("in use: what is set for tools and edits");
    run.press("esc");
    run.approve_by("refuse");
    assert_eq!(run.app.approval, stand_in(Decision::Refuse));

    let settings = run.text_of("config/llm.toml");
    let settings = format!("approval = 'classifier'\n{settings}\n[classifier]\nstand-in = 'allow'");
    fs::write(run.path("config/llm.toml"), settings).unwrap();
    run.press("f4");
    run.until("settings", |app| app.approval == stand_in(Decision::Allow));
    // For all dialogs, also those from before.
    let mut dialogs = run.app.documents.iter().filter_map(|d| d.dialog.as_ref());
    assert!(dialogs.all(|dialog| dialog.mark().as_deref() == Some(" STAND-IN: ALLOW ")));
}
