//! Selecting and copying in the messages of a dialog.

use super::*;

impl Run {
    /// What was copied last.
    fn copied(&mut self) -> String {
        self.app.clipboard.paste(None).join("|")
    }

    /// The same for all of a dialog, without the title and the date.
    fn said(&mut self) -> String {
        let copied = self.copied();
        assert!(copied.starts_with("# ask\n\n*"), "{copied}");
        copied[copied.find("## ").unwrap()..].to_owned()
    }

    fn marked(&mut self) -> bool {
        self.app.document().page().unwrap().selection().is_some()
    }
}

/// Five rows are on screen, from row 2 on. All of it is `You`, `ask`, an empty
/// row, `small` and the reply.
fn replied(reply: &str) -> (Run, Receiver<Asked>) {
    let (mut run, asked) = dialog();
    run.exchange(&asked, "ask", reply);
    let sent = reply.split("\\n").next().unwrap().to_owned();
    run.shows(&sent[..4]);
    (run, asked)
}

#[test]
fn the_mouse_selects_in_the_messages() {
    let long = "word ".repeat(20);
    let (mut run, _asked) = replied(&format!("{long}end"));
    run.mouse(LEFT, 0, 2);
    run.mouse(DRAG, 4, 6);
    run.mouse(UP, 4, 6);
    assert_eq!(run.app.focus, Focus::Preview);
    run.press("ctrl+c");
    // It is one line, though it takes two rows.
    assert_eq!(
        run.copied(),
        format!("ask\n\nsmall\n{}", "word ".repeat(14)) + "word"
    );
    // Backwards, and with the menu.
    run.mouse(LEFT, 3, 2);
    run.mouse(DRAG, 1, 2);
    run.mouse(UP, 1, 2);
    run.mouse(RIGHT, 2, 2);
    assert_eq!(run.menu(), ["Copy", "Copy All", "Export"]);
    run.pick("Copy");
    assert_eq!(run.copied(), "sk");
    assert!(run.marked());
    // Elsewhere, there is nothing to copy but all of it.
    run.mouse(RIGHT, 2, 4);
    assert_eq!(run.menu(), ["Copy All", "Export"]);
    assert!(!run.marked());
    run.pick("Copy All");
    assert_eq!(
        run.said(),
        format!("## You\n\n> ask\n\n## small\n\n{long}end\n")
    );

    // Whatever goes to the box is not about the messages.
    run.app.run_command(Command::SelectAll);
    assert!(run.marked());
    run.typed("x");
    assert!(!run.marked());
    assert_eq!(run.text(), "x");
    run.press("ctrl+a");
    run.press("ctrl+c");
    assert_eq!(run.copied(), "x");
}

#[test]
fn the_messages_have_no_mark() {
    let (mut run, asked) = replied("fine");
    run.typed(&("word ".repeat(20) + "end"));
    run.press("alt+enter");
    run.press("alt+enter");
    run.typed("日本");
    run.press("enter");
    let asks = next(&asked);
    let look = |run: &mut Run| {
        run.shows("日");
        let screen = run.screen_of(30);
        let rows: Vec<_> = screen.iter().map(|row| without_bar(row)).collect();
        let you = rows.iter().rposition(|row| *row == "You").unwrap();
        // Every row begins in the first column, also one that is wrapped.
        assert!(rows[you + 1].starts_with("word word"), "{screen:#?}");
        assert!(rows[you + 2].starts_with("word word"), "{screen:#?}");
        assert_eq!(rows[you + 3], "", "{screen:#?}");
        assert!(rows[you + 4].starts_with('日'), "{screen:#?}");
        // The only mark is in the box.
        let marks = rows.iter().filter(|row| row.starts_with('>'));
        assert_eq!(marks.collect::<Vec<_>>(), [&">"], "{screen:#?}");
    };
    look(&mut run);
    asks.end();
    run.header("7 tokens");
    look(&mut run);

    // One that is stopped comes back to the box, and has its mark only there.
    run.typed("two");
    run.press("enter");
    let _asks = next(&asked);
    run.press("esc");
    run.shows("[stopped");
    assert_eq!(run.text(), "two");
    let screen = run.screen_of(30);
    let rows: Vec<_> = screen.iter().map(|row| without_bar(row)).collect();
    let count = |text| rows.iter().filter(|row| **row == text).count();
    assert_eq!((count("two"), count("> two")), (1, 1), "{screen:#?}");
}

#[test]
fn the_mark_is_never_copied() {
    let long = "word ".repeat(20);
    let (mut run, asked) = replied("fine");
    let question = format!("{long}end\n\nmore");
    run.typed(&format!("{long}end"));
    run.press("alt+enter");
    run.press("alt+enter");
    run.typed("more");
    run.press("ctrl+a");
    run.press("ctrl+c");
    assert_eq!(run.copied(), question);
    run.press("enter");
    let asks = next(&asked);
    let body: serde_json::Value = serde_json::from_str(&asks.body).unwrap();
    assert_eq!(body["messages"][2]["content"], question);
    asks.end();
    run.header("7 tokens");
    run.shows("more");
    run.press("f9");
    run.press("ctrl+a");
    run.press("ctrl+c");
    let copied = run.copied();
    assert!(copied.starts_with("You\nask\n"), "{copied}");
    assert!(
        copied.contains(&question) && !copied.contains('>'),
        "{copied}"
    );
    run.finish_files();
    let folder = fs::read_dir(run.path("state/dialogs")).unwrap();
    for file in folder {
        let text = fs::read_to_string(file.unwrap().path()).unwrap();
        assert!(!text.contains("> "), "{text}");
    }
}

impl Run {
    /// The column, start and height of the handle beside the messages.
    fn bar(&mut self) -> Option<(u16, u16, u16)> {
        self.screen();
        self.handle()
    }
}

/// A reply that makes 24 rows with what is above it.
fn long_reply() -> (Run, Receiver<Asked>) {
    let lines: Vec<_> = (0..20).map(|i| format!("line {i}")).collect();
    let (mut run, asked) = replied(&lines.join("\\n"));
    run.shows("line 19");
    (run, asked)
}

impl Run {
    /// The first row of the messages, once they are laid out for a window of
    /// this width.
    fn first_row(&mut self, window: u16) -> String {
        self.wait("messages of this width", |run| {
            let screen = run.wide(window);
            let page = run.app.document().page().unwrap();
            if page.sheet.width == page.area.width {
                return Some(without_bar(&screen[2]).to_owned());
            }
            run.app.ask_for_dialog();
            None
        })
    }
}

#[test]
fn the_messages_keep_their_place_when_their_width_changes() {
    let words = "word ".repeat(30);
    let lines: Vec<_> = (0..40).map(|i| format!("start{i} {words}\\n")).collect();
    let (mut run, asked) = dialog();
    run.send("ask");
    let mut reply = next(&asked);
    reply.reply(&lines.join("\\n"));
    run.shows("start39");
    // The end stays in sight.
    for window in [40, 120, 70] {
        run.first_row(window);
        assert!(run.app.document().page().unwrap().is_at_end(), "{window}");
    }
    let page = run.app.document().page().unwrap();
    page.scroll(isize::MIN);
    run.app.document().dialog.as_mut().unwrap().scrolled();
    while !run.first_row(70).starts_with("start20") {
        run.app.document().page().unwrap().scroll(1);
    }
    let top = run.top_of_page();
    for window in [69, 50, 30, 45, 120, 200, 71, 70] {
        let first = run.first_row(window);
        assert!(first.starts_with("start20"), "{window}: {first}");
    }
    assert_eq!(run.top_of_page(), top);
    // Also in the middle of a line, and often.
    run.app.document().page().unwrap().scroll(1);
    for window in (40..90).chain((40..90).rev()).chain([70]) {
        run.first_row(window);
    }
    assert!(
        (top + 1..=top + 2).contains(&run.top_of_page()),
        "{top} {}",
        run.top_of_page()
    );
    // Also while the reply grows.
    let top = run.first_row(70);
    for window in [50, 90, 70] {
        reply.reply("more\\n\\n");
        run.first_row(window);
    }
    assert_eq!(run.first_row(70), top);
}

#[test]
fn the_messages_have_a_scroll_bar() {
    let (mut run, _asked) = long_reply();
    assert_eq!((run.top_of_page(), run.bar()), (19, Some((69, 6, 1))));
    assert!(run.screen()[6].ends_with('│'));
    // Taking it scrolls nothing. It selects nothing either, and the keys
    // still go to the box.
    run.mouse(LEFT, 69, 6);
    assert_eq!(run.top_of_page(), 19);
    run.mouse(DRAG, 5, 2);
    assert_eq!((run.top_of_page(), run.bar()), (0, Some((69, 2, 1))));
    run.mouse(DRAG, 5, 11);
    assert_eq!(run.top_of_page(), 19);
    run.mouse(UP, 5, 11);
    run.mouse(DRAG, 69, 2);
    assert_eq!(run.top_of_page(), 19);
    run.mouse(LEFT, 69, 4);
    run.mouse(UP, 69, 4);
    assert_eq!((run.top_of_page(), run.bar()), (10, Some((69, 4, 1))));
    assert!(!run.marked());
    assert_eq!(run.app.focus, Focus::Editor);
    // The box below has a bar of its own.
    for _ in 0..9 {
        run.press("alt+enter");
    }
    run.screen();
    let (box_bar, top) = (run.app.places.handle.unwrap(), run.top_of_page());
    assert!(box_bar.y > 6 && box_bar.x == 69);
    let line = run.app.document().view.top_line();
    run.mouse(LEFT, 69, box_bar.y);
    run.mouse(DRAG, 69, 1);
    assert!(run.app.document().view.top_line() < line);
    assert_eq!(run.top_of_page(), top);

    // Without a handle, the column is part of the messages.
    let (mut run, _asked) = replied("short");
    assert_eq!(run.bar(), None);
    assert_eq!(run.app.document().page().unwrap().area.width, 69);
    run.mouse(LEFT, 69, 3);
    run.mouse(UP, 69, 3);
    assert_eq!(run.app.focus, Focus::Preview);
}

#[test]
fn the_bar_and_a_selection_in_the_messages_stay_apart() {
    let (mut run, _asked) = long_reply();
    // A selection goes on over the bar.
    run.mouse(LEFT, 0, 3);
    run.mouse(DRAG, 69, 4);
    assert_eq!(run.top_of_page(), 19);
    run.press("ctrl+c");
    assert_eq!(run.copied(), "line 16\nline 17");
    // Its release was missed. The bar scrolls, and leaves it as it is.
    run.mouse(LEFT, 69, 6);
    run.mouse(DRAG, 3, 2);
    assert_eq!(run.top_of_page(), 0);
    run.mouse(UP, 3, 2);
    run.mouse(DRAG, 3, 5);
    assert_eq!(run.top_of_page(), 0);
    run.press("ctrl+c");
    assert_eq!(run.copied(), "line 16\nline 17");
}

#[test]
fn the_bar_leaves_and_finds_the_end_of_a_growing_reply() {
    let (mut run, asked) = dialog();
    run.send("ask");
    let mut reply = next(&asked);
    for i in 0..20 {
        reply.reply(&format!("row {i}\\n\\n"));
    }
    run.shows("row 19");
    let grow = |run: &mut Run, reply: &mut Asked, text: &str| {
        let before = run.height();
        reply.reply(&format!("{text}\\n\\n"));
        run.gets_higher(before);
        run.screen();
    };
    // Held at the end, that stays in sight.
    run.mouse(LEFT, 69, 6);
    let top = run.top_of_page();
    grow(&mut run, &mut reply, "row 20");
    assert_eq!(run.top_of_page(), top + 2);
    // Away from it, the messages stay where they are.
    run.mouse(DRAG, 69, 4);
    let top = run.top_of_page();
    grow(&mut run, &mut reply, "row 21");
    assert_eq!(run.top_of_page(), top);
    run.mouse(DRAG, 69, 7);
    run.mouse(UP, 69, 7);
    let top = run.top_of_page();
    grow(&mut run, &mut reply, "row 22");
    assert_eq!(run.top_of_page(), top + 2);
}

#[test]
fn a_link_opens_when_the_button_is_released() {
    let (mut run, _asked) = replied("open [a.txt](a.txt) now");
    run.open_workspace();
    run.press("f9");
    // Selecting may begin or end on it.
    run.mouse(LEFT, 6, 6);
    run.mouse(DRAG, 13, 6);
    run.mouse(UP, 13, 6);
    run.press("ctrl+c");
    assert_eq!(run.copied(), ".txt no");
    assert!(run.app.document().dialog.is_some());
    run.mouse(LEFT, 6, 6);
    assert!(run.app.to_open.is_empty() && run.app.wait.is_none());
    run.mouse(UP, 6, 6);
    run.until("a.txt", |app| app.documents[app.current].path.is_some());
}

#[test]
fn the_keyboard_selects_in_the_messages() {
    let lines: Vec<_> = (0..20).map(|i| format!("line {i}")).collect();
    let (mut run, _asked) = replied(&lines.join("\\n"));
    run.shows("line 19");
    run.press("f9");
    // The arrows scroll until there is a cursor.
    run.press("ctrl+home");
    run.press("down");
    assert_eq!(run.top_of_page(), 1);
    run.press("right");
    run.press("down");
    assert_eq!(run.top_of_page(), 1);
    let cursor = |run: &mut Run| {
        run.screen();
        run.app.document().page().unwrap().cursor()
    };
    assert_eq!(cursor(&mut run), Some((0, 3)));
    run.press("down");
    run.press("ctrl+right");
    run.press("shift+left");
    run.press("ctrl+c");
    assert_eq!(run.copied(), "l");
    run.press("shift+right");
    for _ in 0..7 {
        run.press("shift+down");
    }
    run.press("ctrl+c");
    let copied = run.copied();
    assert_eq!(copied.lines().last(), Some("line "), "{copied}");
    assert!(
        run.top_of_page() > 1,
        "the end of the selection is on screen"
    );
    // One Esc for the selection, and one to go back to the box.
    run.press("esc");
    assert!(!run.marked() && run.app.focus == Focus::Preview);
    run.press("ctrl+c");
    assert!(run.app.notice.contains("nothing is selected"));
    run.press("esc");
    assert_eq!(run.app.focus, Focus::Editor);

    // From the palette, which is the same for everybody.
    run.app.focus = Focus::Preview;
    let top = run.top_of_page();
    run.app.run_command(Command::SelectAll);
    assert_eq!(run.top_of_page(), top);
    run.app.run_command(Command::Copy);
    let copied = run.copied();
    let expected = format!("You\nask\n\nsmall\n{}", lines.join("\n"));
    assert_eq!(copied, expected);
}

#[test]
fn a_selection_stays_while_a_reply_grows() {
    let (mut run, asked) = dialog();
    run.send("ask");
    let mut reply = next(&asked);
    reply.reply("one\\n\\ntwo\\n\\n");
    let row = |screen: Vec<String>| {
        let one = screen.iter().position(|row| without_bar(row) == "one");
        one.unwrap() as u16
    };
    let first = row(run.shows("two"));
    run.mouse(LEFT, 0, first);
    reply.reply("three\\n\\n");
    run.shows("three");
    // Until something is selected, the end stays in sight.
    let at = row(run.screen());
    assert!(at < first);
    run.mouse(DRAG, 2, at);
    let top = run.top_of_page();
    for i in 0..9 {
        reply.reply(&format!("more {i}\\n\\n"));
    }
    run.until("more", |app| {
        let dialog = app.documents[0].dialog.as_ref().unwrap();
        dialog.exchanges()[0].reply.contains("more 8")
    });
    run.shows("three");
    assert_eq!(run.top_of_page(), top);
    run.press("ctrl+c");
    assert_eq!(run.copied(), "on");
    // Esc still stops the reply first.
    run.press("esc");
    reply.closed();
    run.ended();
    assert!(run.marked());
}

#[test]
fn an_empty_dialog_has_nothing_to_copy() {
    let (mut run, _asked) = dialog();
    run.mouse(RIGHT, 3, 4);
    assert!(run.app.prompt.is_none() && run.app.notice.contains("nothing to do"));
    run.app.run_command(Command::CopyDialog);
    assert!(run.app.notice.contains("nothing in this dialog"));
    run.press("ctrl+n");
    run.app.run_command(Command::CopyDialog);
    assert_eq!(run.app.notice, "only in an LLM dialog");
}

#[test]
fn copies_from_a_dialog_have_tabs_and_no_control_characters() {
    let sent = "Makefile:\\n\\n```\\nall:\\r\\n\\tcc\\n```\\n\\nesc \\u001b[201~ \\u202eabc";
    let (mut run, asked) = dialog();
    run.exchange(&asked, "ask", sent);
    run.shows("·abc");
    run.app.run_command(Command::CopyReply);
    let copied = "Makefile:\n\n```\nall:\n\tcc\n```\n\nesc ␛[201~ ·abc";
    assert_eq!(run.copied(), copied);
    run.app.run_command(Command::CopyDialog);
    assert_eq!(
        run.said(),
        format!("## You\n\n> ask\n\n## small\n\n{copied}\n")
    );
    run.press("f9");
    run.press("ctrl+a");
    run.press("ctrl+c");
    let selected = "You\nask\n\nsmall\nMakefile:\n\nall:\n\tcc\n\nesc ␛[201~ ·abc";
    assert_eq!(run.copied(), selected);
    // Nothing leaves yoke here, so it is exact.
    run.app.run_command(Command::OpenReply);
    let exact = "Makefile:\n\n```\nall:\r\n\tcc\n```\n\nesc \u{1b}[201~ \u{202e}abc";
    assert_eq!(run.text(), exact);
}
