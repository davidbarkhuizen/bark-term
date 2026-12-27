use super::*;
use glyphed_project::Details;
use glyphed_tui::ratatui::Terminal;
use glyphed_tui::ratatui::backend::TestBackend;
use std::fs;
use std::os::unix::fs::PermissionsExt;

struct Run {
    app: App,
    messages: Receiver<Message>,
    folder: tempfile::TempDir,
}

fn start(files: &[(&str, &str)], open: &[&str]) -> Run {
    let folder = tempfile::tempdir().unwrap();
    for (name, text) in files {
        fs::write(folder.path().join(name), text).unwrap();
    }
    start_in(folder, open)
}

fn start_in(folder: tempfile::TempDir, open: &[&str]) -> Run {
    let path = |name: &str| folder.path().join(name);
    let (sender, messages) = channel();
    let setup = Setup {
        paths: open.iter().map(|name| path(name)).collect(),
        files: Files {
            settings: Some(path("config/settings.toml")),
            keys: Some(path("config/keys.toml")),
        },
        settings_text: None,
        keys_text: None,
        store: Store::at(&path("state")),
    };
    let app = App::new(setup, Clipboard::internal(), sender);
    let mut run = Run {
        app,
        messages,
        folder,
    };
    run.until("start", |app| app.wait.is_none());
    run
}

impl Run {
    /// Handles messages until something is so.
    #[track_caller]
    fn until(&mut self, what: &str, done: impl Fn(&App) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !done(&self.app) {
            assert!(Instant::now() < end, "{what}: notice {:?}", self.app.notice);
            let message = self.messages.recv_timeout(Duration::from_millis(5));
            if let Ok(message) = message {
                self.app.handle(message);
            }
            self.app.tick(Instant::now());
        }
    }

    fn event(&mut self, event: Event) {
        self.app.handle(Message::Input(Input::Event(event)));
    }

    fn press(&mut self, key: &str) {
        self.event(Event::Key(Key::parse(key).unwrap().event()));
    }

    fn typed(&mut self, text: &str) {
        for c in text.chars() {
            self.event(Event::Key(KeyEvent::new(
                KeyCode::Char(c),
                KeyModifiers::NONE,
            )));
        }
    }

    /// Answers a question that appears by itself.
    fn answer(&mut self, key: &str) {
        self.app.asked_at = None;
        self.typed(key);
    }

    fn text(&mut self) -> String {
        self.app.document().buffer.rope().to_string()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().canonicalize().unwrap().join(name)
    }

    fn file(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    fn copies(&self) -> usize {
        fs::read_dir(self.path("state")).unwrap().count()
    }

    fn screen(&mut self) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(70, 12)).unwrap();
        terminal.draw(|frame| self.app.draw(frame)).unwrap();
        let screen = terminal.backend().buffer();
        let row = |y| (0..70).map(|x| screen[(x, y)].symbol()).collect::<String>();
        (0..12).map(|y| row(y).trim_end().to_owned()).collect()
    }

    #[track_caller]
    fn save(&mut self) {
        self.press("ctrl+s");
        self.until("save", |app| app.notice.starts_with("saved"));
    }

    fn question(&self) -> &str {
        match &self.app.prompt {
            Some(Prompt::Choice { question, .. }) => question,
            _ => "",
        }
    }
}

fn asks(app: &App) -> bool {
    matches!(app.prompt, Some(Prompt::Choice { .. }))
}

#[test]
fn opens_edits_and_saves() {
    let mut run = start(
        &[("a.txt", "one\n"), ("b.txt", "two\n")],
        &["a.txt", "b.txt"],
    );
    run.until("both", |app| app.documents.len() == 2);
    assert_eq!(run.text(), "two\n");
    run.typed("x");
    let screen = run.screen();
    assert!(screen[0].starts_with(" a.txt  b.txt*"), "{screen:?}");
    assert_eq!(screen[1], " 1 xtwo");
    assert!(screen[11].starts_with(" b.txt *  1:2"), "{screen:?}");
    run.save();
    assert_eq!(
        (run.file("a.txt"), run.file("b.txt")),
        ("one\n".into(), "xtwo\n".into())
    );
    assert!(!run.app.document().modified());
    // Undoing past the save makes it modified; redoing makes it saved again.
    run.press("ctrl+z");
    assert!(run.app.document().modified());
    run.press("ctrl+y");
    assert!(!run.app.document().modified());
    run.press("alt+left");
    assert_eq!(run.text(), "one\n");
    run.press("ctrl+q");
    assert!(run.app.quit);
}

#[test]
fn a_new_file_is_created_on_save() {
    let mut run = start(&[], &["new.txt"]);
    assert_eq!(run.app.notice, "new file");
    run.typed("hi");
    run.save();
    assert_eq!(run.file("new.txt"), "hi");
}

#[test]
fn an_untitled_buffer_asks_where_and_confirms_replacing() {
    let mut run = start(&[("old.txt", "old"), ("open.txt", "open")], &["open.txt"]);
    run.press("ctrl+n");
    run.typed("mine");
    // Another tab's file is refused.
    for name in ["open.txt", "old.txt"] {
        run.press("ctrl+s");
        let path = run.path(name).display().to_string();
        let Some(Prompt::SaveAs(_, field)) = &mut run.app.prompt else {
            panic!("did not ask");
        };
        field.field.set(&path);
        run.press("enter");
        if name == "open.txt" {
            run.until("refusal", |app| app.notice.contains("open in another tab"));
        }
    }
    run.until("question", asks);
    assert!(run.question().contains("already exists"));
    assert_eq!(run.file("old.txt"), "old");
    // An answer that arrives at once was meant as text.
    run.typed("o");
    assert!(asks(&run.app));
    run.answer("o");
    run.until("save", |app| app.notice.starts_with("saved"));
    assert_eq!(
        (run.file("old.txt"), run.file("open.txt")),
        ("mine".into(), "open".into())
    );
    assert_eq!(run.app.document().name(), "old.txt");
}

#[test]
fn paths_complete_with_tab() {
    let mut run = start(&[("abc-1.txt", "one"), ("abc-2.txt", "two")], &[]);
    run.press("ctrl+o");
    let start = run.path("ab").display().to_string();
    let Some(Prompt::Open(path)) = &mut run.app.prompt else {
        panic!("did not ask");
    };
    path.field.set(&start);
    run.event(Event::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));
    run.until(
        "completion",
        |app| matches!(&app.prompt, Some(Prompt::Open(p)) if p.names.len() == 2),
    );
    let screen = run.screen();
    assert_eq!((&*screen[9], &*screen[10]), (" abc-1.txt", " abc-2.txt"));
    run.typed("2.txt");
    run.press("enter");
    run.until("open", |app| app.documents[0].path.is_some());
    assert_eq!(run.text(), "two");
}

#[test]
fn closing_and_quitting_ask_about_each_modified_buffer() {
    let mut run = start(&[("a", "a"), ("b", "b"), ("c", "c")], &["a", "b", "c"]);
    run.until("all", |app| app.documents.len() == 3);
    for _ in 0..2 {
        run.typed("x");
        run.press("alt+left");
    }
    run.press("ctrl+q");
    assert!(run.question().starts_with("b has"), "{}", run.question());
    run.press("esc");
    assert!(!run.app.quit);
    // Discard one, then change your mind: nothing is lost.
    run.press("ctrl+q");
    run.typed("d");
    assert!(run.question().starts_with("c has"));
    run.press("esc");
    assert_eq!(run.app.documents.iter().filter(|d| d.modified()).count(), 2);
    run.press("ctrl+q");
    run.typed("a");
    run.until("quit", |app| app.quit);
    assert_eq!((run.file("b"), run.file("c")), ("xb".into(), "xc".into()));

    run.app.quit = false;
    run.typed("y");
    run.press("ctrl+w");
    run.typed("d");
    assert_eq!(run.app.documents.len(), 2);
    run.press("ctrl+w");
    run.press("ctrl+w");
    // Closing the last tab leaves an empty one.
    assert_eq!(run.app.documents.len(), 1);
    assert_eq!(run.app.document().name(), "untitled");
}

#[test]
fn changes_by_other_programs_are_noticed() {
    let mut run = start(&[("a", "one\n")], &["a"]);
    fs::write(run.path("a"), "two\n").unwrap();
    run.until("reload", |app| app.notice.contains("reloaded"));
    assert_eq!(run.text(), "two\n");
    assert!(!run.app.document().modified());
    run.press("ctrl+z");
    assert_eq!(run.text(), "one\n");

    // Now both have changed.
    fs::write(run.path("a"), "three\n").unwrap();
    run.until("conflict", |app| app.documents[0].conflict);
    assert_eq!(run.text(), "one\n");
    run.press("ctrl+s");
    run.until("question", asks);
    assert_eq!(run.file("a"), "three\n");
    run.answer("o");
    run.until("save", |app| app.notice.starts_with("saved"));
    assert_eq!(run.file("a"), "one\n");

    // Reloading instead can be undone.
    run.typed("mine ");
    fs::write(run.path("a"), "four\n").unwrap();
    run.press("ctrl+s");
    run.until("question", asks);
    run.answer("r");
    run.until("reload", |app| app.notice.contains("reloaded"));
    assert_eq!(run.text(), "four\n");
    run.press("ctrl+z");
    assert_eq!(run.text(), "mine one\n");
}

#[test]
fn a_deleted_file_keeps_its_buffer() {
    let mut run = start(&[("a", "text")], &["a"]);
    fs::remove_file(run.path("a")).unwrap();
    run.until("notice", |app| app.documents[0].gone);
    assert!(run.app.document().modified());
    assert_eq!(run.text(), "text");
    run.save();
    assert_eq!(run.file("a"), "text");
    assert!(!run.app.document().modified());
}

#[test]
fn a_failed_save_keeps_the_buffer_modified() {
    let mut run = start(&[("a", "text")], &["a"]);
    if fs::metadata("/proc/self").is_ok_and(|m| std::os::unix::fs::MetadataExt::uid(&m) == 0) {
        return;
    }
    fs::set_permissions(run.path("a"), fs::Permissions::from_mode(0o444)).unwrap();
    run.typed("x");
    run.press("ctrl+q");
    run.typed("s");
    run.until("failure", |app| app.notice.starts_with("NOT saved"));
    assert!(run.app.document().modified() && !run.app.quit);
    assert_eq!(run.file("a"), "text");
}

#[test]
fn bytes_that_are_not_text_are_protected() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a"), b"a\xffb\n").unwrap();
    fs::write(folder.path().join("b"), b"a\0b").unwrap();
    let mut run = start_in(folder, &["a"]);
    run.typed("x");
    run.event(Event::Paste("y".into()));
    run.press("ctrl+x");
    assert_eq!(run.text(), "a\u{fffd}b\n");
    run.press("ctrl+s");
    run.press("alt+s");
    assert!(run.app.prompt.is_none() && run.app.notice.starts_with("not saved"));
    run.app.run_command(Command::EditAnyway);
    run.typed("e");
    run.typed("x");
    run.save();
    assert_eq!(run.file("a"), "xa\u{fffd}b\n");

    let binary = run.path("b");
    run.app.open(binary, false);
    run.until("question", asks);
    run.answer("o");
    run.until("open", |app| app.documents.len() == 2);
    assert_eq!(run.text(), "a\0b");
}

#[test]
fn line_endings_are_kept_and_matched() {
    let mut run = start(&[("a", "one\r\ntwo\nthree\r\n")], &["a"]);
    run.press("enter");
    run.event(Event::Paste("p\rq\nr\r\n".into()));
    run.save();
    let expected = "\r\np\r\nq\r\nr\r\none\r\ntwo\nthree\r\n";
    assert_eq!(fs::read(run.path("a")).unwrap(), expected.as_bytes());
}

#[test]
fn unsaved_text_is_copied_and_the_copy_removed() {
    let mut run = start(&[("a", "text")], &["a"]);
    run.typed("x");
    let begun = Instant::now();
    run.until("copy", |app| app.documents[0].kept.is_some());
    assert!(begun.elapsed() < Duration::from_secs(2));
    run.app.finish_keeping();
    assert_eq!(run.copies(), 1);
    run.save();
    run.app.finish_keeping();
    assert_eq!(run.copies(), 0);
    // Undoing back to the saved text needs no copy.
    run.typed("y");
    run.app.keep_all();
    assert_eq!(run.copies(), 1);
    run.press("ctrl+z");
    run.app.keep_all();
    assert_eq!(run.copies(), 0);
}

#[test]
fn being_stopped_keeps_copies_but_quitting_does_not() {
    for stop in [true, false] {
        let mut run = start(&[("a", "text")], &["a"]);
        run.typed("x");
        if stop {
            run.app.handle(Message::Input(Input::Stop));
        } else {
            run.app.keep_all();
            run.press("ctrl+q");
            run.typed("d");
        }
        assert!(run.app.quit);
        let state = run.path("state");
        run.app.close();
        assert_eq!(fs::read_dir(state).unwrap().count(), usize::from(stop));
    }
}

/// Leaves a copy as if another editor had died.
fn abandon(run: &Run, path: Option<&str>, text: &str) {
    let store = Store::at(&run.path("state")).unwrap();
    let details = Details {
        path: path.map(|p| run.path(p)),
        contents: Contents::Text,
        bom: false,
        print: Fingerprint::Absent,
    };
    let file = store
        .keep_text("9", &details, &Rope::from_str(text))
        .unwrap();
    let name = file.file_name().unwrap().to_str().unwrap();
    // A process number that is never used.
    let mut parts: Vec<_> = name.split('_').collect();
    parts[1] = "4194305";
    fs::rename(&file, run.path("state").join(parts.join("_"))).unwrap();
}

#[test]
fn abandoned_copies_are_offered_when_their_file_opens() {
    let run = start(&[("a", "text")], &[]);
    abandon(&run, Some("a"), "better text");
    let mut run = start_in(run.folder, &["a"]);
    run.until("question", asks);
    assert_eq!(run.text(), "text");
    run.answer("r");
    run.until("restore", |app| app.notice.contains("restored"));
    assert_eq!(run.text(), "better text");
    assert!(run.app.notice.contains("has changed since"));
    assert!(run.app.document().modified());
    assert_eq!(run.file("a"), "text");
    // It is still there until the text is saved.
    run.app.finish_keeping();
    assert_eq!(run.copies(), 1);
    run.save();
    run.app.finish_keeping();
    assert_eq!((run.copies(), &*run.file("a")), (0, "better text"));
}

#[test]
fn untitled_copies_are_opened_from_the_list() {
    let run = start(&[], &[]);
    abandon(&run, None, "never saved");
    let mut run = start_in(run.folder, &[]);
    run.until("announcement", |app| app.notice.contains("1 recovery copy"));
    run.app.run_command(Command::Recover);
    run.press("enter");
    run.until("restore", |app| app.notice.contains("restored"));
    assert_eq!(run.text(), "never saved");
    assert!(run.app.document().modified());
    // Another editor that starts now is not offered it.
    let store = Store::at(&run.path("state")).unwrap();
    assert!(store.abandoned().is_empty());
}

#[test]
fn settings_and_keys_apply_when_saved() {
    let mut run = start(&[], &[]);
    run.app.run_command(Command::Settings);
    run.until("open", |app| app.documents[0].path.is_some());
    assert!(run.text().contains("theme = \"terminal\""));
    assert!(!run.app.document().modified());
    run.press("ctrl+a");
    run.event(Event::Paste("theme = 'dark'\nsoft-wrap = true\n".into()));
    run.save();
    assert_eq!(run.app.notice, "saved and applied");
    assert!(run.app.wrap && run.app.settings.theme == glyphed_tui::Theme::DARK);
    run.typed("!");
    run.press("ctrl+s");
    run.until("error", |app| app.notice.contains("not applied"));
    assert_eq!(run.app.settings.theme, glyphed_tui::Theme::DARK);

    run.app.run_command(Command::Keys);
    run.until("open", |app| app.documents.len() == 2);
    run.press("ctrl+a");
    run.event(Event::Paste("new = 'f5'\n".into()));
    run.save();
    run.press("f5");
    assert_eq!(run.app.documents.len(), 3);
}

#[test]
fn copy_and_paste_with_several_cursors() {
    let mut run = start(&[("a", "ab\ncd\n")], &["a"]);
    run.press("alt+down");
    run.press("shift+right");
    run.press("ctrl+x");
    run.press("end");
    run.press("ctrl+v");
    assert_eq!(run.text(), "ba\ndc\n");
    run.press("esc");
    assert_eq!(run.app.document().buffer.selections().len(), 1);
}

#[test]
fn the_palette_runs_commands() {
    let mut run = start(&[("a", "one\ntwo\nthree")], &["a"]);
    run.press("ctrl+p");
    run.typed("go to");
    let screen = run.screen();
    assert!(screen[10].starts_with(">Go to Line"), "{screen:?}");
    assert!(screen[10].ends_with("Ctrl+G"));
    run.press("enter");
    run.typed("3:2");
    run.press("enter");
    assert_eq!(run.app.document().buffer.primary().head, 9);
}

#[test]
fn the_mouse_places_the_cursor_selects_scrolls_and_changes_tabs() {
    let text = "line\n".repeat(50);
    let mut run = start(&[("a", &text), ("b", "b")], &["a", "b"]);
    run.until("both", |app| app.documents.len() == 2);
    run.screen();
    let mouse = |kind, column, row| {
        Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    };
    let left = MouseButton::Left;
    run.event(mouse(MouseEventKind::Down(left), 1, 0));
    assert_eq!(run.app.document().name(), "a");
    run.screen();
    run.event(mouse(MouseEventKind::ScrollDown, 5, 5));
    assert_eq!(run.screen()[1], "  4 line");
    run.event(mouse(MouseEventKind::Down(left), 6, 1));
    run.event(mouse(MouseEventKind::Drag(left), 5, 2));
    let selection = run.app.document().buffer.primary();
    assert_eq!((selection.anchor, selection.head), (17, 21));
}

#[test]
fn hostile_names_are_shown_safely() {
    let mut run = start(&[], &["a\x1b]0;x\x07"]);
    assert!(
        run.screen()[0].starts_with(" a␛]0;x␇"),
        "{:?}",
        run.screen()[0]
    );
}

#[test]
fn tiny_screens_do_not_fail() {
    let mut run = start(&[("a", "some text\n")], &["a"]);
    for key in ["ctrl+p", "ctrl+o", "ctrl+g"] {
        run.press(key);
        for (width, height) in [(0, 0), (1, 1), (3, 2), (5, 3), (200, 4)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| run.app.draw(frame)).unwrap();
        }
        run.press("esc");
    }
    run.app.run_command(Command::ToggleWrap);
    let mut terminal = Terminal::new(TestBackend::new(1, 1)).unwrap();
    terminal.draw(|frame| run.app.draw(frame)).unwrap();
}
