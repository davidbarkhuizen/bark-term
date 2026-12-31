//! Yolo mode: nothing that a model does waits for the user.

use yoke_workspace::Fingerprint;

use super::*;
use crate::approval::Approval;
use crate::tools::external::tests::fake;

const WAIT: Duration = Duration::from_secs(10);
const SAVED: &str = "changed a.txt at line 1, and saved it";

fn edit(path: &str, old: &str, new: &str) -> String {
    json!({ "path": path, "old_text": old, "new_text": new }).to_string()
}

impl Run {
    pub(super) fn yolo(&mut self) {
        self.app.run_command(Command::ToggleYolo);
    }

    pub(super) fn on_disk(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    fn file_tab(&mut self, name: &str) -> &mut crate::document::Document {
        let path = self.path(name);
        let mut all = self.app.documents.iter_mut();
        all.find(|d| d.path.as_ref() == Some(&path)).expect(name)
    }

    fn open_behind_dialog(&mut self, name: &str) {
        self.app.open(self.path(name), false);
        self.until("opened", |app| app.wait.is_none());
        self.app.show(0);
        self.app.focus = Focus::Editor;
    }

    /// Who has allowed each call, in the file of the dialog.
    fn allowed_by(&self) -> Vec<Value> {
        let kept = self.kept();
        let steps = kept.iter().filter(|line| line["from"] == "step");
        let calls = steps.flat_map(|step| step["calls"].as_array().unwrap());
        calls.map(|call| call["by"].clone()).collect()
    }
}

#[test]
fn nothing_is_asked_in_yolo_mode() {
    let (address, put) = fake();
    let (mut run, asked) = in_workspace(dialog_set(&format!(
        "tools = 'off'\nedits = 'off'\n[toolboxes]\ntime = 'off'\nexternal-llm = 'off'\n\
         [external-llm]\naddress = '{address}'"
    )));
    assert!(!run.screen().iter().any(|row| row.contains("YOLO")));
    run.yolo();
    assert!(run.app.notice.contains("nothing is asked"));
    run.header("(tools: on, edits)");
    assert!(run.screen().iter().any(|row| row.starts_with(" YOLO ")));

    // What is off in the settings can be used too.
    run.send("fix");
    let first = run.next(&asked);
    let names = names(&first);
    assert!(names.contains(&"edit_file".into()) && names.contains(&"open_toolbox".into()));
    let question = json!({ "question": "which?" }).to_string();
    first.call(&[
        ("open_toolbox", r#"{"name":"external-llm"}"#),
        READ,
        ("query_external_llm", &question),
        ("edit_file", &edit("a.txt", "text", "words")),
    ]);
    run.header("asking brave.ai");
    let put = put.recv_timeout(WAIT).unwrap();
    assert_eq!(put.query, "which?");
    put.answer("7");
    let mut second = run.next(&asked);
    let results = second.results();
    assert_eq!((&*results[1], &*results[3]), ("1: text\n", SAVED));
    assert!(results[2].ends_with("7"));
    assert_eq!(run.on_disk("a.txt"), "words\n");
    assert!(run.app.prompt.is_none() && run.app.current == 0);
    let by = [Value::Null, "yolo".into(), "yolo".into(), "yolo".into()];
    assert_eq!(run.allowed_by(), by);
    run.shows("▸ edit_file a.txt, line 1 [yolo]");
    second.reply("done");
    second.end();
    run.until("reply", |app| !front(app).is_replying());

    // It is one step to undo, which then has to be saved.
    let tab = run.file_tab("a.txt");
    assert!(!tab.modified() && tab.buffer.undo() && tab.modified());
    assert!(!tab.buffer.undo());

    // Afterwards the settings apply again.
    run.yolo();
    assert!(!run.screen().iter().any(|row| row.contains("YOLO")));
    run.send("and now?");
    let third = run.next(&asked);
    assert!(third.json()["tools"].as_array().is_none_or(Vec::is_empty));
}

#[test]
fn yolo_mode_answers_what_waits_and_what_comes_after_it_is_asked_again() {
    let (address, put) = fake();
    let (mut run, asked) = in_workspace(dialog_set(&format!(
        "tools = 'ask'\nedits = 'ask'\n[toolboxes]\ntime = 'off'\nexternal-llm = 'open'\n\
         [external-llm]\naddress = '{address}'"
    )));
    run.send("fix");
    run.next(&asked).call(&[READ]);
    run.asks_to_send();
    run.yolo();
    assert!(run.app.prompt.is_none());
    let second = run.next(&asked);
    assert_eq!(second.results(), ["1: text\n"]);

    run.yolo();
    second.call(&[("query_external_llm", r#"{"question":"which?"}"#)]);
    run.until("question", |app| app.prompt.is_some());
    run.quiet();
    assert!(put.try_recv().is_err());
    // Also if the user has closed the question to look first.
    run.press("esc");
    run.yolo();
    put.recv_timeout(WAIT).unwrap().answer("7");
    let third = run.next(&asked);

    run.yolo();
    third.call(&[("edit_file", &edit("a.txt", "text", "words"))]);
    run.until("question", |app| app.prompt.is_some());
    assert_eq!(run.question(), "Make 1 change in a.txt?");
    assert_eq!(run.on_disk("a.txt"), "text\n");
    run.yolo();
    let fourth = run.next(&asked);
    assert_eq!(fourth.results()[2], SAVED);
    assert_eq!(run.on_disk("a.txt"), "words\n");

    // The file of the dialog says who has allowed it.
    run.yolo();
    fourth.call(&[READ, ("edit_file", &edit("a.txt", "words", "more"))]);
    run.asks_to_send();
    run.answer("s");
    run.until("question", |app| app.prompt.is_some());
    run.answer("c");
    let fifth = run.next(&asked);
    assert_eq!(fifth.results()[4], SAVED);
    assert_eq!(run.on_disk("a.txt"), "more\n");
    assert_eq!(run.allowed_by(), ["yolo", "yolo", "yolo", "user", "user"]);
}

#[test]
fn yolo_mode_does_not_reach_further() {
    let (mut run, asked) = workspace("tools = 'off'");
    fs::write(run.path(".gitignore"), "hidden.txt\n").unwrap();
    fs::write(run.path("hidden.txt"), "secret\n").unwrap();
    fs::write(run.path(".git/config"), "[core]\n").unwrap();
    run.yolo();
    run.send("look");
    let paths = ["hidden.txt", ".git/config", "../a.txt", "/etc/hostname"];
    let reads = paths.map(|path| json!({ "path": path }).to_string());
    let edits = [
        edit("hidden.txt", "secret", "x"),
        edit(".gitignore", "hidden.txt", ""),
        edit(".git/config", "core", "x"),
    ];
    let first = run.next(&asked);
    let reads: Vec<_> = reads.iter().map(|call| ("read_file", &**call)).collect();
    first.call(&reads);
    let second = run.next(&asked);
    assert!(second.results().iter().all(|r| r.starts_with("error: ")));
    let edits: Vec<_> = edits.iter().map(|call| ("edit_file", &**call)).collect();
    second.call(&edits);
    let third = run.next(&asked);
    assert!(third.results().iter().all(|r| r.starts_with("error: ")));
    assert!(!third.body.contains("secret\\n"));
    assert_eq!(run.on_disk(".gitignore"), "hidden.txt\n");
    assert_eq!(run.on_disk("hidden.txt"), "secret\n");
}

#[test]
fn unsaved_text_of_the_user_is_not_saved_in_yolo_mode() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    fs::write(run.path("b.txt"), "b\n").unwrap();
    run.open_behind_dialog("a.txt");
    run.file_tab("a.txt").buffer.insert("my ");
    run.yolo();
    run.send("fix");
    run.next(&asked).call(&[
        ("edit_file", &edit("a.txt", "text", "words")),
        ("edit_file", &edit("b.txt", "b", "B")),
    ]);
    let results = run.next(&asked).results();
    assert!(results[0].ends_with("It is not saved yet, and the user may still change it"));
    assert_eq!(results[1], "changed b.txt at line 1, and saved it");
    assert_eq!(run.on_disk("a.txt"), "text\n");
    assert_eq!(run.on_disk("b.txt"), "B\n");
    let tab = run.file_tab("a.txt");
    assert_eq!(tab.buffer.rope().to_string(), "my words\n");
    assert!(tab.modified());
}

#[test]
fn if_one_file_cannot_be_saved_nothing_of_the_step_is_made() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    fs::write(run.path("b.txt"), "b\n").unwrap();
    run.open_behind_dialog("a.txt");
    run.open_behind_dialog("b.txt");
    // As if another program had made the file just now.
    run.file_tab("b.txt").print = Fingerprint::Absent;
    run.yolo();
    run.send("fix");
    run.next(&asked).call(&[
        ("edit_file", &edit("a.txt", "text", "words")),
        ("edit_file", &edit("b.txt", "b", "B")),
    ]);
    let next = run.next(&asked);
    // Not where the user keeps it.
    let error = "error: b.txt could not be written: changed on disk";
    let other = "error: not made, as another change in this step failed";
    assert_eq!(next.results(), [other, error]);
    run.shows("could not be written");
    // The first one was saved already, and has its old text again.
    for (name, text) in [("a.txt", "text\n"), ("b.txt", "b\n")] {
        assert_eq!(run.on_disk(name), text);
        let tab = run.file_tab(name);
        assert_eq!(tab.buffer.rope().to_string(), text);
        assert!(!tab.modified() && tab.saving.is_none());
    }
    // It works again afterwards, as the tabs know their files.
    run.quiet();
    next.call(&[
        ("edit_file", &edit("a.txt", "text", "words")),
        ("edit_file", &edit("b.txt", "b", "B")),
    ]);
    let results = run.next(&asked).results();
    assert!(results[2..].iter().all(|r| r.ends_with("and saved it")));
    assert_eq!(
        (run.on_disk("a.txt"), run.on_disk("b.txt")),
        ("words\n".into(), "B\n".into())
    );
}

#[test]
fn the_settings_can_turn_on_yolo_mode() {
    let (mut run, _asked) = workspace("tools = 'off'");
    assert_eq!(run.app.approval, Approval::Settings);
    let settings = run.on_disk("config/llm.toml");
    fs::write(
        run.path("config/llm.toml"),
        format!("approval = 'yolo'\n{settings}"),
    )
    .unwrap();
    run.press("f4");
    run.header("(tools: on, edits)");
    // It is for all dialogs, also those from before.
    let mut dialogs = run.app.documents.iter().filter_map(|d| d.dialog.as_ref());
    assert!(dialogs.all(|dialog| dialog.is_yolo()));
    // The user can turn it off for this session.
    run.yolo();
    assert!(run.app.notice.contains("yolo mode is off"));
    run.press("f4");
    run.until("settings", |app| {
        !front(app).header(None).contains("reading")
    });
    assert_eq!(run.app.approval, Approval::Settings);
}

#[test]
fn a_dialog_from_yolo_mode_goes_on_with_the_settings() {
    let (mut run, asked) = workspace("tools = 'off'");
    run.yolo();
    run.send("look");
    let mut first = run.next(&asked);
    first.reply("done");
    first.end();
    run.until("reply", |app| !front(app).is_replying());
    assert_eq!(run.kept()[1]["yolo"], true);
    run.yolo();
    let place = run.path("state/dialogs");
    let file = fs::read_dir(place).unwrap().next().unwrap().unwrap().path();
    run.app.run_command(Command::CloseTab);
    run.quiet();
    run.app.open_dialog(file);
    run.until("dialog", |app| {
        let dialog = app.documents[app.current].dialog.as_ref();
        dialog.is_some_and(|d| !d.is_empty() && !d.header(None).contains("reading"))
    });
    let root = run.place.clone();
    assert!(!front(&run.app).header(Some(&root)).contains("tools"));
}

#[test]
fn stopping_while_a_change_is_saved_does_not_hide_it() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    run.yolo();
    run.send("fix");
    run.next(&asked)
        .call(&[("edit_file", &edit("a.txt", "text", "words"))]);
    run.until("saving", |app| front(app).is_running("saving"));
    run.press("esc");
    run.until("stopped", |app| !front(app).is_replying());
    run.shows("[stopped. 1 step is kept.");
    assert_eq!(run.on_disk("a.txt"), "words\n");
    let kept = run.kept();
    let step = kept.iter().find(|line| line["from"] == "step").unwrap();
    assert_eq!(step["calls"][0]["result"], SAVED);
    run.quiet();
    assert!(asked.try_recv().is_err());
}
