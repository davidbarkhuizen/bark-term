//! New files, and new texts for files, that a model proposes.

use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;
use crate::document::Document;

const NOT_MADE: &str = "error: not made, as another change in this step failed";

fn whole(path: &str, text: &str) -> String {
    json!({ "path": path, "text": text }).to_string()
}

fn edit(path: &str, old: &str, new: &str) -> String {
    json!({ "path": path, "old_text": old, "new_text": new }).to_string()
}

impl Run {
    #[track_caller]
    fn asks(&mut self, question: &str) {
        self.until("question", |app| app.prompt.is_some());
        assert_eq!(self.question(), question);
    }

    fn there(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.path(name)).ok()
    }

    fn document(&mut self, name: &str) -> &mut Document {
        let path = self.path(name);
        let mut all = self.app.documents.iter_mut();
        all.find(|d| d.path.as_ref() == Some(&path)).expect(name)
    }

    fn is_in_front(&self, name: &str) -> bool {
        self.app.documents[self.app.current].path.as_ref() == Some(&self.path(name))
    }

    /// The dialog is the first tab.
    fn go_to_dialog(&mut self) {
        self.app.show(0);
        self.app.focus = Focus::Editor;
        self.quiet();
    }
}

#[test]
fn a_new_file_is_written_once_the_user_agrees() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    run.send("go");
    let text = "one\n\ttwo ";
    let calls = [
        ("create_file", &*whole("new/deep/b.txt", text)),
        ("edit_file", &edit("new/deep/b.txt", "one", "1")),
    ];
    run.next(&asked).call(&calls[..1]);
    run.asks("Create new/deep/b.txt?");
    run.shows("▾ create_file new/deep/b.txt, 2 lines");
    let screen = run.screen_of(40);
    let at = screen
        .iter()
        .position(|row| row.contains("▾ create_file"))
        .unwrap();
    let wanted = [
        "new/deep/b.txt (new)",
        "with the new folder new/",
        "+ one",
        "+ →two·",
    ];
    assert_eq!(screen[at + 1..=at + 4], wanted);
    run.quiet();
    assert!(!run.path("new").exists() && run.app.documents.len() == 1);

    // Refusing leaves nothing.
    run.answer("r");
    let second = run.next(&asked);
    assert_eq!(second.results(), ["error: the user refused"]);
    assert!(!run.path("new").exists());

    // With a change to it, it is still one new file.
    second.call(&calls);
    run.asks("Create new/deep/b.txt?");
    run.answer("c");
    let third = run.next(&asked);
    let made = "changed new/deep/b.txt at line 1, and saved it";
    assert_eq!(third.results()[1..], ["created new/deep/b.txt", made]);
    assert_eq!(run.there("new/deep/b.txt").unwrap(), "1\n\ttwo ");
    assert!(run.is_in_front("new/deep/b.txt"));
    let tab = run.app.document();
    assert!(!tab.modified() && tab.buffer.selections()[0] == yoke_core::Selection::at(0));
    // Undo is about the text, not the file.
    assert!(!tab.buffer.undo());
    run.go_to_dialog();

    // Several, one of them empty. The first is in front.
    third.call(&[
        ("create_file", &whole("c", "")),
        ("create_file", &whole("d", "d\n")),
        ("edit_file", &edit("a.txt", "text", "words")),
    ]);
    run.asks("Make 1 change in a.txt, and create 2 files?");
    run.shows("▾ edit_file a.txt, line 1");
    assert!(run.screen_of(90).iter().any(|row| row.contains("(empty)")));
    run.answer("c");
    let mut fourth = run.next(&asked);
    assert!(run.is_in_front("c") && run.app.documents.len() == 5);
    assert_eq!(
        (run.there("c"), run.there("d")),
        (Some("".into()), Some("d\n".into()))
    );
    assert_eq!(run.there("a.txt").unwrap(), "words\n");
    run.go_to_dialog();
    fourth.reply("done");
    fourth.end();
    run.until("reply", |app| !front(app).is_replying());

    // The next question has it, and so has the file of the dialog.
    run.send("next");
    assert_eq!(run.next(&asked).results()[1], "created new/deep/b.txt");
    let kept = run.kept();
    assert_eq!(kept[3]["calls"][0]["by"], "user");
}

#[test]
fn a_new_file_never_replaces_what_came_meanwhile() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    run.send("go");
    let taken = "error: there is a file now. Read it first";
    let create = whole("sub/b.txt", "mine\n");
    let change = edit("a.txt", "text", "words");
    let calls = [("create_file", &*create), ("edit_file", &change)];
    let question = "Make 1 change in a.txt, and create 1 file?";
    let mut next = run.next(&asked);
    let mut number = 0;
    let mut check = |run: &mut Run, next: Asked, meanwhile: &dyn Fn(&mut Run)| {
        next.call(&calls);
        run.asks(question);
        meanwhile(run);
        let id = run.app.documents[0].id;
        run.app.answer_about_changes(id, true);
        run.app.prompt = None;
        let next = run.next(&asked);
        assert_eq!(next.results()[number..], [taken, NOT_MADE]);
        number += 2;
        assert_eq!(run.there("a.txt").unwrap(), "text\n");
        next
    };
    // Another program creates it.
    next = check(&mut run, next, &|run| {
        fs::create_dir(run.path("sub")).unwrap();
        fs::write(run.path("sub/b.txt"), "theirs\n").unwrap();
    });
    assert_eq!(run.there("sub/b.txt").unwrap(), "theirs\n");
    fs::remove_dir_all(run.path("sub")).unwrap();

    // The user has a tab for it.
    next = check(&mut run, next, &|run| {
        run.app.prompt = None;
        run.app.open(run.path("sub/b.txt"), false);
        run.until("opened", |app| app.wait.is_none());
    });
    assert!(!run.path("sub").exists());
    let place = run.path("sub/b.txt");
    run.app
        .documents
        .retain(|d| d.path.as_ref() != Some(&place));
    run.go_to_dialog();

    // A folder on the way leads out of the workspace.
    let outside = tempfile::tempdir().unwrap();
    next.call(&calls);
    run.asks(question);
    symlink(outside.path(), run.path("sub")).unwrap();
    run.answer("c");
    let next = run.next(&asked);
    let wrong = "error: sub/b.txt cannot be created";
    assert_eq!(next.results()[4..], [wrong, NOT_MADE]);
    run.shows("sub/b.txt: it is outside the workspace");
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    fs::remove_file(run.path("sub")).unwrap();

    // If it leads elsewhere in the workspace, the user sees that first.
    fs::create_dir(run.path("other")).unwrap();
    next.call(&calls);
    run.asks(question);
    symlink("other", run.path("sub")).unwrap();
    run.answer("c");
    run.until("again", |app| app.prompt.is_some());
    assert!(run.app.notice.contains("look at the changes again"));
    run.shows("▾ edit_file a.txt, line 1");
    run.quiet();
    assert!(
        run.screen_of(90)
            .iter()
            .any(|row| row.contains("other/b.txt (new)"))
    );
    run.answer("c");
    run.next(&asked);
    assert_eq!(run.there("other/b.txt").unwrap(), "mine\n");
}

#[test]
fn nothing_of_a_step_is_left_if_a_file_cannot_be_written() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    run.send("go");
    fs::write(run.path("b.txt"), "b\n").unwrap();
    let first = run.next(&asked);
    // The last one is in a folder that is a file by then.
    first.call(&[
        ("edit_file", &edit("a.txt", "text", "words")),
        ("create_file", &whole("one/two/c", "c")),
        ("create_file", &whole("one/x", "x")),
        ("create_file", &whole("one/x/y", "y")),
    ]);
    run.asks("Make 1 change in a.txt, and create 3 files?");
    run.answer("c");
    let second = run.next(&asked);
    let results = second.results();
    assert_eq!(results[..3], [NOT_MADE; 3]);
    let wrong = "error: one/x/y could not be written: ";
    assert!(results[3].starts_with(wrong) && !results[3].contains(run.place.to_str().unwrap()));
    assert!(!run.path("one").exists());
    assert_eq!(run.there("a.txt").unwrap(), "text\n");
    let tab = run.document("a.txt");
    assert!(!tab.modified() && tab.buffer.rope() == "text\n");
    assert!(run.app.notice.starts_with("NOT saved: "));
    assert_eq!(run.app.current, 0);

    // No permission, which is noticed before the user is asked, or after.
    if rustix::process::geteuid().is_root() {
        return;
    }
    fs::create_dir(run.path("fixed")).unwrap();
    second.call(&[("create_file", &whole("fixed/a", "a"))]);
    run.asks("Create fixed/a?");
    let mode = |mode| fs::set_permissions(run.path("fixed"), fs::Permissions::from_mode(mode));
    mode(0o555).unwrap();
    let id = run.app.document().id;
    run.app.answer_about_changes(id, true);
    run.app.prompt = None;
    let third = run.next(&asked);
    let error = "error: fixed/a could not be written: permission denied";
    assert_eq!(third.results()[4], error);
}

#[test]
fn a_file_is_replaced_after_it_was_read() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    run.send("go");
    let replace = whole("a.txt", "new\nwords\n");
    let calls = [("replace_file", &*replace)];
    run.next(&asked).call(&calls);
    let second = run.next(&asked);
    assert_eq!(second.results(), ["error: read all of a.txt first"]);
    second.call(&[READ]);
    run.next(&asked).call(&calls);
    run.asks("Replace a.txt?");
    run.shows("▾ replace_file a.txt, 2 lines");
    let screen = run.screen_of(40);
    let at = screen
        .iter()
        .position(|row| row.contains("▾ replace_file"))
        .unwrap();
    assert_eq!(
        screen[at + 1..at + 5],
        ["a.txt:1", "- text", "+ new", "+ words"]
    );
    assert_eq!(run.there("a.txt").unwrap(), "text\n");
    run.answer("c");
    let next = run.next(&asked);
    assert_eq!(
        next.results()[2],
        "replaced the text of a.txt, and saved it"
    );
    assert_eq!(run.there("a.txt").unwrap(), "new\nwords\n");
    assert_eq!(run.app.current, 0);
    let tab = run.document("a.txt");
    assert!(!tab.modified() && tab.buffer.undo() && tab.modified());
    assert_eq!(tab.buffer.rope().to_string(), "text\n");
    assert!(!tab.buffer.undo() && tab.buffer.redo() && !tab.modified());

    // The model knows what it wrote. Unsaved text of the user is not that.
    let again = whole("a.txt", "third\n");
    next.call(&[
        ("replace_file", &again),
        ("edit_file", &edit("a.txt", "third", "3")),
    ]);
    run.asks("Replace a.txt?");
    run.document("a.txt").buffer.insert("my ");
    run.answer("c");
    let next = run.next(&asked);
    let error = "error: the file has changed meanwhile. Read it again";
    assert_eq!(next.results()[3..], [error, error]);

    // If the model has read that, the user is told that it goes.
    next.call(&[READ]);
    run.next(&asked).call(&[("replace_file", &again)]);
    run.asks("Replace a.txt? a.txt has unsaved text of yours, which is replaced too.");
    run.answer("c");
    let next = run.next(&asked);
    assert_eq!(
        next.results()[6],
        "replaced the text of a.txt, and saved it"
    );
    assert_eq!(run.there("a.txt").unwrap(), "third\n");

    // If a step fails after that, the file gets back what it had.
    next.call(&[
        ("replace_file", &whole("a.txt", "fourth\n")),
        ("create_file", &whole("x", "x")),
        ("create_file", &whole("x/y", "y")),
    ]);
    run.asks("Replace 1 file, and create 2 files?");
    run.answer("c");
    let next = run.next(&asked);
    assert_eq!(next.results()[7], NOT_MADE);
    assert_eq!(run.there("a.txt").unwrap(), "third\n");
    assert!(!run.path("x").exists());
}

#[test]
fn unsaved_text_of_the_user_is_not_saved_with_a_change() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    run.app.open(run.path("a.txt"), false);
    run.until("opened", |app| app.wait.is_none());
    run.document("a.txt").buffer.insert("my ");
    run.go_to_dialog();
    run.send("go");
    run.next(&asked).call(&[
        ("edit_file", &edit("a.txt", "text", "words")),
        ("create_file", &whole("b", "b")),
    ]);
    run.asks(
        "Make 1 change in a.txt, and create 1 file? a.txt has unsaved text of yours, so it is \
         changed but not saved.",
    );
    run.answer("c");
    let results = run.next(&asked).results();
    assert!(results[0].ends_with("It is not saved yet, and the user may still change it"));
    assert_eq!(results[1], "created b");
    assert_eq!(run.there("a.txt").unwrap(), "text\n");
    assert_eq!(
        run.document("a.txt").buffer.rope().to_string(),
        "my words\n"
    );
    assert_eq!(run.there("b").unwrap(), "b");
}

#[test]
fn in_yolo_mode_files_are_created_and_replaced_without_a_question() {
    let (mut run, asked) = workspace("tools = 'off'");
    fs::write(run.path(".gitignore"), "*.env\n").unwrap();
    run.app.run_command(Command::ToggleYolo);
    run.send("go");
    run.next(&asked).call(&[READ]);
    let second = run.next(&asked);
    second.call(&[
        ("create_file", &whole("new/b", "b\n")),
        ("replace_file", &whole("a.txt", "words\n")),
    ]);
    let third = run.next(&asked);
    assert_eq!(third.results()[1], "created new/b");
    assert_eq!(run.there("new/b").unwrap(), "b\n");
    assert_eq!(run.there("a.txt").unwrap(), "words\n");
    // The user may be typing, so it stays behind.
    assert!(run.app.prompt.is_none() && run.app.current == 0 && run.app.documents.len() == 3);
    run.shows("▸ create_file new/b, 1 line [yolo]");

    let paths = [
        "x.env",
        ".gitignore",
        "sub/.gitignore",
        ".git/hooks/x",
        "../x",
    ];
    let calls = paths.map(|path| whole(path, "x"));
    let calls: Vec<_> = calls.iter().map(|call| ("create_file", &**call)).collect();
    third.call(&calls);
    let fourth = run.next(&asked);
    assert!(
        fourth.results()[3..]
            .iter()
            .all(|r| r.starts_with("error: "))
    );
    assert!(
        paths
            .iter()
            .all(|path| *path == ".gitignore" || !run.path(path).exists())
    );

    // Unsaved text of the user is replaced in the tab only.
    run.document("a.txt").buffer.insert("my ");
    fourth.call(&[READ]);
    run.next(&asked)
        .call(&[("replace_file", &whole("a.txt", "x\n"))]);
    let last = run.next(&asked).results().pop().unwrap();
    assert!(last.starts_with("replaced the text of a.txt, in the editor. It is not saved yet"));
    assert_eq!(run.there("a.txt").unwrap(), "words\n");
}

#[test]
fn a_file_created_while_the_user_stops_stays_known() {
    let (mut run, asked) = workspace("tools = 'on'\nedits = 'ask'");
    run.send("go");
    run.next(&asked).call(&[("create_file", &whole("b", "b"))]);
    run.asks("Create b?");
    run.answer("c");
    let next = run.next(&asked);
    run.go_to_dialog();
    run.press("esc");
    next.closed();
    run.shows("[stopped: its changes were made");
    assert_eq!(run.there("b").unwrap(), "b");
    run.press("enter");
    assert_eq!(run.next(&asked).results(), ["created b"]);
}

#[test]
fn saving_creates_the_folders_of_a_new_file_in_the_workspace() {
    let (mut run, _asked) = workspace("tools = 'off'");
    run.app.open(run.path("one/two/b.txt"), false);
    run.until("opened", |app| app.wait.is_none());
    run.typed("b");
    run.save();
    assert!(run.there("one/two/b.txt").unwrap().starts_with('b'));

    let outside = tempfile::tempdir().unwrap();
    run.app.open(outside.path().join("one/b.txt"), false);
    run.until("opened", |app| app.wait.is_none());
    run.typed("b");
    run.press("ctrl+s");
    run.until("save", |app| app.notice.starts_with("NOT saved"));
    assert!(!outside.path().join("one").exists());

    // A folder on the way has become a link.
    run.app.open(run.path("three/four/b.txt"), false);
    run.until("opened", |app| app.wait.is_none());
    run.typed("b");
    symlink(outside.path(), run.path("three")).unwrap();
    run.press("ctrl+s");
    run.until("save", |app| app.notice.contains("leads elsewhere now"));
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}
