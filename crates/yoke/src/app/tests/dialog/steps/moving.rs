//! Files that a model moves, also to the trash.

use std::io;
use std::path::Path;
use std::sync::Arc;

use super::*;

const NOT_MADE: &str = "error: not made, as another change in this step failed";
const B: (&str, &str) = ("read_file", r#"{"path":"b.txt"}"#);
const DELETE_A: (&str, &str) = ("delete_file", r#"{"path":"a.txt"}"#);
const DELETE_B: (&str, &str) = ("delete_file", r#"{"path":"b.txt"}"#);
const MOVE_A: (&str, &str) = ("move_file", r#"{"from":"a.txt","to":"new/c.txt"}"#);

impl Run {
    /// A trash in the folder of the test. It refuses this file.
    fn with_trash(&mut self, refused: &'static str) {
        let trash = self.path("state/trash");
        fs::create_dir_all(&trash).unwrap();
        self.app.trash = Arc::new(move |path: &Path| {
            let name = path.file_name().unwrap();
            if name == refused {
                return Err(io::Error::other(format!("no trash for {}", path.display())));
            }
            fs::rename(path, trash.join(name))
        });
    }

    fn trashed(&self, name: &str) -> bool {
        self.path("state/trash").join(name).exists()
    }
}

/// The model has read `a.txt` and `b.txt`, and is asked to go on.
fn read(more: &str, refused: &'static str) -> (Run, Receiver<Asked>, Asked) {
    let (mut run, asked) = workspace(more);
    run.with_trash(refused);
    fs::write(run.path("b.txt"), "b\n").unwrap();
    run.send("go");
    run.next(&asked).call(&[READ, B]);
    let next = run.next(&asked);
    (run, asked, next)
}

const ASK: &str = "tools = 'on'\nedits = 'ask'";

#[test]
fn files_are_merged_in_one_step() {
    let (mut run, asked, next) = read(ASK, "");
    run.open_tab("b.txt");
    run.back();
    let merged = whole("merged.txt", "text\nb\n");
    let calls = [("create_file", &*merged), DELETE_A, DELETE_B];
    next.call(&calls);
    run.asks("Create 1 file, and move 2 files to the trash?");
    run.shows("▾ delete_file b.txt, 1 line");
    run.shows("- b");
    run.quiet();
    assert!(run.path("a.txt").exists() && run.path("b.txt").exists());
    run.answer("r");
    let next = run.next(&asked);
    assert!(run.path("a.txt").exists() && !run.path("merged.txt").exists());

    next.call(&calls);
    run.asks("Create 1 file, and move 2 files to the trash?");
    run.answer("c");
    let next = run.next(&asked);
    let results = next.results();
    let made = [
        "created merged.txt",
        "moved a.txt to the trash",
        "moved b.txt to the trash",
    ];
    assert_eq!(results[results.len() - 3..], made);
    assert!(run.trashed("a.txt") && run.trashed("b.txt"));
    assert!(!run.path("a.txt").exists() && !run.path("b.txt").exists());
    // The tab of the old file is gone, and the new one is in front.
    let paths: Vec<_> = run
        .app
        .documents
        .iter()
        .filter_map(|d| d.path.clone())
        .collect();
    assert_eq!(paths, [run.path("merged.txt")]);
    assert!(run.is_in_front("merged.txt"));
    run.back();
    run.ends(next, "done");
    // The model still knows it when the dialog is opened again.
    run.reopen();
    run.shows("▸ delete_file a.txt");
}

#[test]
fn a_file_is_added_to_another_and_goes_to_the_trash() {
    let (mut run, asked) = workspace(ASK);
    run.with_trash("");
    for name in ["b", "c"] {
        fs::write(run.path(&format!("{name}.txt")), format!("{name}\n")).unwrap();
    }
    run.send("go");
    let add = |from| format!(r#"{{"from":"{from}","to":"a.txt"}}"#);
    let (b, c) = (add("b.txt"), add("c.txt"));
    let calls = [
        ("append_file_contents", &*b),
        ("append_file_contents", &*c),
        DELETE_B,
    ];
    run.next(&asked).call(&calls);
    run.asks("Make 2 changes in a.txt, and move 1 file to the trash?");
    run.shows("+ c");
    // It is not what the user has seen any more, so all is worked out again.
    fs::write(run.path("b.txt"), "later\n").unwrap();
    run.answer("c");
    run.shows("  later");
    run.asks("Make 2 changes in a.txt, and move 1 file to the trash?");
    run.answer("c");
    let results = run.next(&asked).results();
    assert_eq!(results[2], "moved b.txt to the trash");
    assert_eq!(run.file("a.txt"), "text\nlater\nc\n");
    assert!(run.trashed("b.txt") && run.path("c.txt").exists());
}

#[test]
fn a_step_can_have_nothing_but_a_move() {
    let (mut run, asked, next) = read(ASK, "");
    run.open_tab("a.txt");
    run.back();
    next.call(&[MOVE_A]);
    run.asks("Move a.txt to new/c.txt?");
    run.shows("with the new folder new/");
    run.answer("c");
    let next = run.next(&asked);
    assert_eq!(next.results()[2], "moved a.txt to new/c.txt");
    assert_eq!(run.file("new/c.txt"), "text\n");
    assert!(!run.path("a.txt").exists() && run.app.current == 0);
    assert!(!run.tab("new/c.txt").modified());

    next.call(&[DELETE_B]);
    run.asks("Move b.txt to the trash?");
    run.answer("c");
    assert_eq!(run.next(&asked).results()[3], "moved b.txt to the trash");
    assert!(run.trashed("b.txt"));
}

#[test]
fn what_went_away_comes_back_if_a_later_file_fails() {
    use std::os::unix::fs::PermissionsExt;
    let (mut run, asked, next) = read(ASK, "b.txt");
    let rights = fs::Permissions::from_mode(0o640);
    fs::set_permissions(run.path("a.txt"), rights).unwrap();
    fs::write(run.path("d.txt"), "d\n").unwrap();
    let new = whole("sub/new.txt", "x\n");
    let away = ("move_file", r#"{"from":"d.txt","to":"deep/d.txt"}"#);
    next.call(&[("create_file", &new), away, DELETE_A, DELETE_B]);
    run.asks("Create 1 file, and move 1 file, and move 2 files to the trash?");
    run.answer("c");
    let results = run.next(&asked).results();
    // Without the folders of the user.
    let failed = "error: b.txt could not be moved to the trash";
    assert_eq!(results[2..], [NOT_MADE, NOT_MADE, NOT_MADE, failed]);
    assert_eq!(
        [run.file("a.txt"), run.file("b.txt"), run.file("d.txt")],
        ["text\n", "b\n", "d\n"]
    );
    let mode = fs::metadata(run.path("a.txt"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o640);
    assert!(!run.path("sub").exists() && !run.path("deep").exists());
    assert!(run.app.notice.contains("NOT saved"), "{}", run.app.notice);
}

#[test]
fn nothing_goes_away_that_has_changed_since_the_question() {
    let (mut run, asked, next) = read(ASK, "");
    run.open_tab("a.txt");
    run.back();
    let changed = "error: the file has changed meanwhile. Read it again";
    // On disk, beside its tab, which has not noticed.
    next.call(&[DELETE_A]);
    run.asks("Move a.txt to the trash?");
    let print = run.tab("a.txt").print;
    fs::write(run.path("a.txt"), "other\n").unwrap();
    run.tab("a.txt").print = print;
    run.answer("c");
    let next = run.next(&asked);
    assert_eq!(next.results()[2], changed);
    assert_eq!(run.file("a.txt"), "other\n");

    // Something is at the new place.
    next.call(&[MOVE_A]);
    run.asks("Move a.txt to new/c.txt?");
    fs::create_dir(run.path("new")).unwrap();
    fs::write(run.path("new/c.txt"), "theirs\n").unwrap();
    run.answer("c");
    let next = run.next(&asked);
    assert_eq!(
        next.results()[3],
        "error: there is something at new/c.txt now"
    );
    assert_eq!(run.file("new/c.txt"), "theirs\n");

    // The user has typed in the tab.
    next.call(&[("move_file", r#"{"from":"a.txt","to":"d.txt"}"#)]);
    run.asks("Move a.txt to d.txt?");
    run.tab("a.txt").buffer.insert("my ");
    run.answer("c");
    let next = run.next(&asked);
    assert_eq!(next.results()[4], "error: a.txt cannot be moved");
    assert!(run.path("a.txt").exists() && run.tab("a.txt").modified());
}

#[test]
fn nothing_is_deleted_beside_text_that_is_not_saved() {
    let (mut run, asked, next) = read(ASK, "");
    run.open_tab("a.txt");
    run.back();
    next.call(&[("edit_file", &edit("a.txt", "text", "text\nb")), DELETE_B]);
    run.asks("Make 1 change in a.txt, and move 1 file to the trash?");
    // The change would now stay in the tab.
    run.tab("a.txt").buffer.insert("my ");
    run.answer("c");
    let next = run.next(&asked);
    assert!(
        next.results()[2..]
            .iter()
            .all(|result| result.starts_with("error: "))
    );
    assert!(run.path("b.txt").exists() && !run.trashed("b.txt"));
}

#[test]
fn text_typed_while_a_file_goes_away_is_kept() {
    let (mut run, asked, next) = read(ASK, "");
    run.open_tab("a.txt");
    run.back();
    next.call(&[DELETE_A]);
    run.asks("Move a.txt to the trash?");
    run.answer("c");
    run.tab("a.txt").buffer.insert("my ");
    run.next(&asked);
    assert!(run.trashed("a.txt") && run.tab("a.txt").modified());
}

#[test]
fn tabs_are_right_if_the_dialog_was_closed_meanwhile() {
    let (mut run, _asked, next) = read(ASK, "");
    run.open_tab("a.txt");
    run.open_tab("b.txt");
    run.back();
    next.call(&[MOVE_A, DELETE_B]);
    run.asks("Move 1 file, and move 1 file to the trash?");
    run.answer("c");
    let id = run.app.documents[0].id;
    run.app.close_document(id);
    let place = run.path("new/c.txt");
    run.until("moved", |app| {
        let paths: Vec<_> = app.documents.iter().map(|d| d.path.clone()).collect();
        paths == [Some(place.clone())]
    });
}

#[test]
fn without_the_thread_for_files_nothing_is_said_to_be_moved() {
    let (mut run, asked, next) = read(ASK, "");
    next.call(&[MOVE_A]);
    run.asks("Move a.txt to new/c.txt?");
    let (gone, _) = std::sync::mpsc::channel();
    run.app.disk = gone;
    run.answer("c");
    assert_eq!(
        run.next(&asked).results()[2],
        "error: it could not be moved"
    );
}

#[test]
fn in_yolo_mode_files_go_without_a_question() {
    let (mut run, asked) = workspace("tools = 'off'");
    run.with_trash("");
    // Too large to be read, but not to be moved.
    let large = fs::File::create(run.path("large")).unwrap();
    large.set_len(200_000_000).unwrap();
    run.app.run_command(Command::ToggleYolo);
    run.send("go");
    run.next(&asked).call(&[READ]);
    let large = ("move_file", r#"{"from":"large","to":"new/large"}"#);
    run.next(&asked).call(&[DELETE_A, large]);
    let next = run.next(&asked);
    let done = ["moved a.txt to the trash", "moved large to new/large"];
    assert_eq!(next.results()[1..], done);
    assert!(run.app.prompt.is_none() && run.trashed("a.txt") && run.path("new/large").exists());
    run.shows("▸ delete_file a.txt, 1 line [yolo]");

    // Unsaved text of the user goes nowhere.
    fs::write(run.path("b.txt"), "b\n").unwrap();
    run.open_tab("b.txt");
    run.back();
    run.tab("b.txt").buffer.insert("my ");
    next.call(&[("move_file", r#"{"from":"b.txt","to":"c.txt"}"#)]);
    assert_eq!(
        run.next(&asked).results()[3],
        "error: b.txt cannot be moved"
    );
    assert!(run.path("b.txt").exists());
}
