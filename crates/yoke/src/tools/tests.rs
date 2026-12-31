use super::*;
use std::fs;
use std::os::unix::fs::symlink;

struct Place {
    folder: tempfile::TempDir,
    open: Vec<(&'static str, &'static str)>,
}

impl Place {
    /// A Git repository with these files, in a folder with others.
    fn new(files: &[(&str, &[u8])]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir_all(folder.path().join("workspace/.git")).unwrap();
        let place = Self {
            folder,
            open: Vec::new(),
        };
        for (name, text) in files {
            let path = place.path(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        place
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join("workspace").join(name)
    }

    fn call(&self, name: &str, arguments: &str) -> Outcome {
        self.step(&[(name, arguments)]).remove(0)
    }

    fn step(&self, calls: &[(&str, &str)]) -> Vec<Outcome> {
        let open = self.open.iter().map(|(name, text)| {
            let path = self.folder.path().canonicalize().unwrap();
            let text = OpenText {
                text: Rope::from_str(text),
                id: 1,
                version: 1,
                lossy: false,
            };
            (path.join("workspace").join(name), text)
        });
        let private = [self.path("private")];
        let workspace = Workspace::new(&self.path(""), &private, open.collect()).unwrap();
        let call = |(name, arguments): &(&str, &str)| Call {
            id: "x".into(),
            name: (*name).into(),
            arguments: (*arguments).into(),
        };
        let calls: Vec<_> = calls.iter().map(call).collect();
        workspace
            .with_edits(vec![
                self.path("unsaved").canonicalize().unwrap_or_default(),
            ])
            .run(&calls, &AtomicBool::new(false))
    }

    #[track_caller]
    fn good(&self, name: &str, arguments: &str) -> String {
        let outcome = self.call(name, arguments);
        assert!(!outcome.failed, "{outcome:?}");
        outcome.result
    }

    #[track_caller]
    fn bad(&self, name: &str, arguments: &str) -> String {
        let outcome = self.call(name, arguments);
        assert!(outcome.failed, "{outcome:?}");
        outcome.result
    }
}

#[test]
fn files_are_listed_read_and_searched() {
    let mut place = Place::new(&[
        ("b.txt", b"one\ntwo\r\nTwo two\n"),
        ("src/deep/a.rs", b"fn two() {}"),
        ("empty", b""),
        (".hidden", b"x"),
    ]);
    assert_eq!(
        place.good("list_files", ""),
        ".hidden\nb.txt\nempty\nsrc/deep/a.rs\n"
    );
    assert_eq!(
        place.good("list_files", r#"{"folder":"./src/"}"#),
        "src/deep/a.rs\n"
    );
    let read = |arguments| place.good("read_file", arguments);
    assert_eq!(read(r#"{"path":"b.txt"}"#), "1: one\n2: two\n3: Two two\n");
    // Some models send numbers in odd ways, and null for nothing.
    let part = read(r#"{"path":"src/../b.txt","first_line":"2","line_count":1.0}"#);
    assert_eq!(part, "2: two\n[lines 2-2 of 3]\n");
    assert_eq!(
        read(r#"{"path":"empty","first_line":null}"#),
        "[the file is empty]\n"
    );
    let search = |arguments| place.good("search_files", arguments);
    assert_eq!(
        search(r#"{"pattern":"two"}"#),
        "b.txt:2: two\nb.txt:3: Two two\nsrc/deep/a.rs:1: fn two() {}\n"
    );
    assert_eq!(
        search(r#"{"pattern":"^T.o","regex":true,"match_case":"true"}"#),
        "b.txt:3: Two two\n"
    );
    assert_eq!(
        search(r#"{"pattern":"two","folder":"src"}"#),
        "src/deep/a.rs:1: fn two() {}\n"
    );
    assert_eq!(search(r#"{"pattern":"T.o"}"#), "[nothing found]\n");

    // Text that is not saved yet counts.
    place.open.push(("b.txt", "new two"));
    assert_eq!(
        place.good("read_file", r#"{"path":"b.txt"}"#),
        "1: new two\n"
    );
    assert_eq!(
        place.good("search_files", r#"{"pattern":"TWO"}"#),
        "b.txt:1: new two\nsrc/deep/a.rs:1: fn two() {}\n"
    );
}

#[test]
fn a_call_that_makes_no_sense_is_explained() {
    let place = Place::new(&[
        ("a", b"one\n"),
        ("zero", b"a\0b"),
        ("latin", b"caf\xe9\n"),
        ("folder/b", b""),
    ]);
    for (name, arguments, expected) in [
        (
            "grep",
            "{}",
            "no tool named grep; available: list_files, read_file, search_files, edit_file, \
             create_file, replace_file",
        ),
        ("read_file", "[1]", "the arguments must be a JSON object"),
        (
            "read_file",
            "{\"path",
            "the arguments must be a JSON object",
        ),
        ("read_file", "", "path is missing"),
        ("read_file", r#"{"path":1}"#, "path must be text, not 1"),
        (
            "read_file",
            r#"{"path":"a","line":1}"#,
            "read_file has no argument line",
        ),
        (
            "read_file",
            r#"{"path":"a","first_line":"abc"}"#,
            "first_line must be a whole number of at least 1, not \"abc\"",
        ),
        (
            "read_file",
            r#"{"path":"a","first_line":true}"#,
            "first_line must be a whole number of at least 1, not true",
        ),
        (
            "read_file",
            r#"{"path":"a","line_count":0}"#,
            "line_count must be a whole number of at least 1, not 0",
        ),
        (
            "read_file",
            r#"{"path":"a","first_line":2}"#,
            "a has only 1 lines",
        ),
        ("read_file", r#"{"path":"zero"}"#, "zero is a binary file"),
        (
            "read_file",
            r#"{"path":"folder"}"#,
            "folder is a folder: use list_files",
        ),
        (
            "list_files",
            r#"{"folder":"a"}"#,
            "a is a file, not a folder",
        ),
        (
            "search_files",
            r#"{"pattern":"x","regex":1}"#,
            "regex must be true or false, not 1",
        ),
        (
            "search_files",
            r#"{"pattern":"(","regex":true}"#,
            "unclosed group",
        ),
    ] {
        let expected = format!("error: {expected}");
        assert_eq!(place.bad(name, arguments), expected, "{name} {arguments}");
    }
    let latin = place.good("read_file", r#"{"path":"latin"}"#);
    assert_eq!(
        latin,
        "1: caf\u{fffd}\n[not valid UTF-8: some characters are replaced]"
    );
}

#[test]
fn nothing_private_is_reached() {
    let mut place = Place::new(&[
        (".gitignore", b"/.env\ntarget/\n"),
        (".env", b"secret"),
        ("target/out", b"secret"),
        ("sub/.gitignore", b"local\n"),
        ("sub/local", b"secret"),
        ("sub/seen", b"public"),
        (".git/config", b"secret"),
        ("private/deepseek.key", b"secret"),
        ("../outside", b"secret"),
    ]);
    symlink("../outside", place.path("link")).unwrap();
    symlink("..", place.path("up")).unwrap();
    symlink(".env", place.path("alias")).unwrap();
    symlink("sub/seen", place.path("fine")).unwrap();
    // Being open in a tab does not make a file less private, nor does being gone.
    place.open.push((".env", "secret"));
    place.open.push(("target/gone", "secret"));

    let listed = place.good("list_files", "{}");
    assert_eq!(listed, ".gitignore\nsub/.gitignore\nsub/seen\n");
    let found = place.good("search_files", r#"{"pattern":"secret"}"#);
    assert_eq!(found, "[nothing found]\n");
    // One rule for all three.
    for file in listed.lines() {
        place.good("read_file", &format!(r#"{{"path":"{file}"}}"#));
    }
    assert_eq!(place.good("read_file", r#"{"path":"fine"}"#), "1: public\n");

    let outside = place.folder.path().join("outside");
    let outside = outside.to_str().unwrap();
    for path in [
        ".env",
        "./sub/../.env",
        "alias",
        "target/out",
        "sub/local",
        ".git/config",
        "private/deepseek.key",
        "../outside",
        outside,
        "link",
        "up/outside",
        "target/gone",
        "/etc/passwd",
    ] {
        // The same as for a file that does not exist.
        assert_eq!(
            place.bad("read_file", &format!(r#"{{"path":"{path}"}}"#)),
            format!("error: there is no file {path} in the workspace")
        );
    }
    for folder in ["target", ".git", "private", "..", "up", "/", "nowhere"] {
        let expected = format!("error: there are no files in {folder} in the workspace");
        let folder = format!(r#""folder":"{folder}""#);
        assert_eq!(place.bad("list_files", &format!("{{{folder}}}")), expected);
        let search = format!(r#"{{"pattern":"secret",{folder}}}"#);
        assert_eq!(place.bad("search_files", &search), expected);
    }
    // Only the user gets the reason.
    let outcome = place.call("read_file", r#"{"path":"link"}"#);
    assert_eq!(outcome.why.as_deref(), Some("outside the workspace"));
}

#[test]
fn long_results_are_cut_and_say_how_to_go_on() {
    let long: String = (1..=5_000).map(|i| format!("line {i}\n")).collect();
    let wide = "é".repeat(50_000) + "\nnext\n";
    let mut place = Place::new(&[("long", long.as_bytes()), ("wide", wide.as_bytes())]);
    let first = place.good("read_file", r#"{"path":"long"}"#);
    assert!(first.chars().count() < LONGEST + 200);
    let (text, note) = first.trim_end().rsplit_once('\n').unwrap();
    let last = text.lines().count();
    assert_eq!(
        note,
        format!(
            "[lines 1-{last} of 5000. Call read_file again with first_line {} for more]",
            last + 1
        )
    );
    let second = format!(r#"{{"path":"long","first_line":{}}}"#, last + 1);
    let second = place.good("read_file", &second);
    assert!(second.starts_with(&format!("{0}: line {0}\n", last + 1)));
    let cut = place.good("read_file", r#"{"path":"wide"}"#);
    assert!(cut.starts_with("1: éé") && cut.chars().count() < LONGEST + 200);
    assert!(cut.ends_with(
        "[this line is cut off: it is too long]\n\
         [lines 1-1 of 2. Call read_file again with first_line 2 for more]\n"
    ));

    let found = place.good("search_files", r#"{"pattern":"line"}"#);
    assert_eq!(found.lines().count(), 101);
    assert!(found.ends_with(
        "long:100: line 100\n\
         [the first 100 of 5000 lines. Use a longer pattern, or a folder]\n"
    ));

    for i in 0..FILES {
        let folder = place.path("many/deep");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("{i}")), "").unwrap();
    }
    fs::create_dir(place.path("one")).unwrap();
    fs::write(place.path("one/x"), "").unwrap();
    assert_eq!(
        place.good("list_files", "{}"),
        "long\nmany/ (300 files)\none/ (1 file)\nwide\n\
         [303 files in all. Use a folder to see what is in it]"
    );
    let many = place.good("list_files", r#"{"folder":"many"}"#);
    assert_eq!(many.lines().count(), FILES);
    place.open.clear();
}

#[test]
fn calls_have_short_labels() {
    let label = |name: &str, arguments: &str| {
        label(&Call {
            id: String::new(),
            name: name.into(),
            arguments: arguments.into(),
        })
    };
    assert_eq!(label("list_files", ""), "list_files");
    assert_eq!(
        label("search_files", r#"{"pattern":"a b","folder":"src"}"#),
        "search_files \"a b\" src"
    );
    let read = |rest: &str| label("read_file", &format!(r#"{{"path":"a"{rest}}}"#));
    assert_eq!(read(""), "read_file a");
    assert_eq!(read(r#","first_line":5"#), "read_file a, from line 5");
    assert_eq!(read(r#","line_count":5"#), "read_file a, lines 1-5");
    assert_eq!(
        read(r#","first_line":"5","line_count":2"#),
        "read_file a, lines 5-6"
    );
    assert_eq!(label(&"é".repeat(99), "{bad").chars().count(), 61);
}

#[test]
fn the_model_is_told_the_real_limits() {
    let tools = Allowed::workspace(true).tools();
    let told = |name| {
        let tool = tools.iter().find(|tool| tool.name == name).unwrap();
        tool.description.clone()
    };
    assert!(told("read_file").contains(&format!("most {LONGEST} characters")));
    assert!(told(SEARCH).contains(&format!("most {LINES} lines")));
    assert!(may_go_on(STEPS - 1) && !may_go_on(STEPS));
}

#[test]
fn results_must_leave_room_in_the_context() {
    let outcome = Outcome {
        label: String::new(),
        result: "é".repeat(3_000),
        failed: false,
        why: None,
        tells: false,
        change: None,
        asks: None,
        by: None,
    };
    let used = |read| Usage { read, written: 100 };
    let outcomes = [outcome.clone(), outcome];
    assert!(fits(Some(10_000), used(5_900), &outcomes));
    assert!(!fits(Some(10_000), used(5_901), &outcomes));
    assert!(fits(None, used(1_000_000), &outcomes));
}

fn edit(path: &str, old: &str, new: &str) -> String {
    json!({ "path": path, "old_text": old, "new_text": new }).to_string()
}

#[test]
fn a_change_is_worked_out_but_not_made() {
    let text = "one\ntwo\n\tthree \nfour\nfive\nsix\n";
    // Old, new, the first line, what is shown, and all of it afterwards.
    let cases = [
        (
            "two",
            "2",
            2,
            "  one|- two|+ 2|  →three |  four",
            "one\n2\n\tthree \nfour\nfive\nsix\n",
        ),
        (
            "four\n",
            "",
            4,
            "  two|  →three |- four|  five|  six",
            "one\ntwo\n\tthree \nfive\nsix\n",
        ),
        (
            "four\n",
            "four\nnew\n",
            5,
            "  →three |  four|+ new|  five|  six",
            "one\ntwo\n\tthree \nfour\nnew\nfive\nsix\n",
        ),
        (
            "\tthree \n",
            "\tthree\n",
            3,
            "  one|  two|- →three·|+ →three|  four|  five",
            "one\ntwo\n\tthree\nfour\nfive\nsix\n",
        ),
        (
            "one",
            "0\none",
            1,
            "+ 0|  one|  two",
            "0\none\ntwo\n\tthree \nfour\nfive\nsix\n",
        ),
        (
            "six\n",
            "six\nseven\n",
            7,
            "  five|  six|+ seven",
            "one\ntwo\n\tthree \nfour\nfive\nsix\nseven\n",
        ),
        (
            "five\nsix",
            "5\nsix",
            5,
            "  →three |  four|- five|+ 5|  six",
            "one\ntwo\n\tthree \nfour\n5\nsix\n",
        ),
        (
            text,
            "x",
            1,
            "- one|- two|- →three·|- four|- five|- six|- |+ x",
            "x",
        ),
    ];
    for crlf in [false, true] {
        let ends = |text: &str| {
            if crlf {
                text.replace('\n', "\r\n")
            } else {
                text.to_owned()
            }
        };
        let place = Place::new(&[("a.txt", ends(text).as_bytes())]);
        for (old, new, line, shown, after) in &cases {
            let outcome = place.call("edit_file", &edit("a.txt", old, new));
            let change = outcome
                .change
                .as_ref()
                .unwrap_or_else(|| panic!("{outcome:?}"));
            assert_eq!(
                (change.line, change.name.as_str()),
                (*line, "a.txt"),
                "{old:?}"
            );
            let lines = change.shown.join("|").replace('\t', "→");
            assert_eq!(lines, *shown, "{old:?}");
            assert_eq!(change.text.to_string(), ends(after), "{old:?}");
            let place = format!("changed a.txt at line {line}, and saved it");
            assert!(outcome.result.starts_with(&place), "{outcome:?}");
            assert_eq!(outcome.label, format!("edit_file a.txt, line {line}"));
        }
        assert_eq!(fs::read_to_string(place.path("a.txt")).unwrap(), ends(text));
    }
    // Each line keeps its own end, and new ones get the usual one.
    let place = Place::new(&[("mixed", b"a\r\nb\nc\r\nd\xe6\x97\xa5")]);
    let after = |old, new| {
        let outcome = place.call("edit_file", &edit("mixed", old, new));
        outcome.change.unwrap().text.to_string()
    };
    assert_eq!(
        after("a\nb\nc", "a\nb\nx\ny\nc"),
        "a\r\nb\nx\r\ny\r\nc\r\nd日"
    );
    assert_eq!(after("b\r\nc", "b\nC"), "a\r\nb\nC\r\nd日");
    assert_eq!(after("日", "日\n"), "a\r\nb\nc\r\nd日\r\n");
}

#[test]
fn a_change_that_does_not_fit_is_explained() {
    let many = "x\n".repeat(12);
    let place = Place::new(&[("a.txt", b"aaa\nb\nb\n"), ("many", many.as_bytes())]);
    for (path, old, new, wanted) in [
        ("a.txt", "zz", "y", "old_text is not in a.txt. Read"),
        ("a.txt", "1: aaa", "y", "without the line numbers"),
        ("a.txt", "b ", "y", "old_text is not in a.txt"),
        ("a.txt", "b", "y", "in a.txt 2 times, at line 2, 3. Add"),
        ("a.txt", "aa", "y", "in a.txt 2 times, at line 1. Add"),
        (
            "many",
            "x",
            "y",
            "12 times, at line 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, ...",
        ),
        ("a.txt", "aaa\n", "aaa\r\n", "are the same"),
        ("a.txt", "", "y", "old_text is missing"),
        ("b.txt", "a", "y", "there is no file b.txt"),
        (".", "a", "y", ". is a folder"),
    ] {
        let error = place.bad("edit_file", &edit(path, old, new));
        assert!(
            error.starts_with("error: ") && error.contains(wanted),
            "{error}"
        );
    }
    let long = "x".repeat(16_001);
    let error = place.bad("edit_file", &edit("a.txt", "aaa", &long));
    assert!(error.contains("new_text is longer than 16000"), "{error}");
    let error = place.bad("edit_file", r#"{"path":"a.txt","old_text":"aaa"}"#);
    assert_eq!(error, "error: new_text is missing");
}

#[test]
fn changes_of_a_step_belong_together() {
    let mut place = Place::new(&[("a", b"one\n"), ("b", b"one\n")]);
    place.open = vec![("b", "tab\n")];
    let two = [
        edit("a", "one", "two"),
        edit("a", "two", "three"),
        edit("b", "tab", "x"),
    ];
    let read = r#"{"path":"a"}"#;
    let step = place.step(&[
        ("edit_file", &two[0]),
        ("read_file", read),
        ("edit_file", &two[1]),
        ("edit_file", &two[2]),
    ]);
    let text = |i: usize| step[i].change.as_ref().unwrap().text.to_string();
    assert_eq!([text(0), text(2), text(3)], ["two\n", "three\n", "x\n"]);
    // Reading is about what there is now.
    assert_eq!(step[1].result, "1: one\n");
    let wrong = edit("b", "one", "x");
    let step = place.step(&[
        ("edit_file", &two[0]),
        ("read_file", read),
        ("edit_file", &wrong),
    ]);
    assert!(
        step[0]
            .result
            .contains("another change in this step failed")
    );
    assert!(step[0].change.is_none() && step[0].failed && !step[1].failed);
    assert!(step[2].result.contains("not in b"));
}

#[test]
fn what_is_private_or_read_only_is_not_changed() {
    use std::os::unix::fs::PermissionsExt;
    let place = Place::new(&[
        (".gitignore", b"secret\n"),
        ("sub/.gitignore", b"secret\n"),
        ("secret", b"secret\n"),
        (".git/config", b"secret\n"),
        ("private/key", b"secret\n"),
        ("fixed", b"secret\n"),
        ("bytes", b"secret\xff\n"),
        ("binary", b"secret\0\n"),
        ("../outside", b"secret\n"),
    ]);
    symlink(place.path(".gitignore"), place.path("rules")).unwrap();
    symlink(place.path("../outside"), place.path("out")).unwrap();
    fs::set_permissions(place.path("fixed"), fs::Permissions::from_mode(0o444)).unwrap();
    let run = |path| place.call("edit_file", &edit(path, "secret", "x"));
    for path in ["secret", ".git/config", "private/key", "../outside", "out"] {
        let outcome = run(path);
        assert_eq!(
            outcome.result,
            format!("error: there is no file {path} in the workspace")
        );
        assert!(outcome.why.is_some());
    }
    for path in [".gitignore", "sub/.gitignore", "rules", "bytes"] {
        assert_eq!(run(path).result, format!("error: {path} cannot be changed"));
    }
    assert!(run("binary").result.contains("is a binary file"));
    // Everything is writable for root.
    if !rustix::process::geteuid().is_root() {
        assert_eq!(run("fixed").why.unwrap(), "it is read-only");
    }
}

#[test]
fn edits_are_only_offered_if_they_are_allowed() {
    let names = |edits| {
        Allowed::workspace(edits)
            .tools()
            .iter()
            .map(|tool| tool.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(false), ["list_files", "read_file", "search_files"]);
    assert_eq!(
        names(true)[3..],
        ["edit_file", "create_file", "replace_file"]
    );
    let place = Place::new(&[("a", b"a")]);
    let workspace = Workspace::new(&place.path(""), &[], HashMap::new()).unwrap();
    let call = Call {
        id: String::new(),
        name: "edit_file".into(),
        arguments: edit("a", "a", "b"),
    };
    let outcome = workspace.run(&[call], &AtomicBool::new(false)).remove(0);
    assert!(outcome.result.contains("no tool named edit_file"));
}

fn call(name: &str, arguments: &str) -> Call {
    Call {
        id: "x".into(),
        name: name.into(),
        arguments: arguments.into(),
    }
}

fn names(allowed: &Allowed) -> Vec<&'static str> {
    allowed.tools().iter().map(|tool| tool.name).collect()
}

/// Without a workspace.
fn step(allowed: &mut Allowed, calls: &[Call]) -> Vec<String> {
    let outcomes = run(None, allowed, calls, &AtomicBool::new(false));
    outcomes.into_iter().map(|o| o.result).collect()
}

const DAY: &str = r#"{"date":"2026-12-30"}"#;
const TIME: &str = r#"{"name":"time"}"#;

#[test]
fn a_box_on_offer_is_opened_by_the_model() {
    let mut allowed = Allowed::workspace(false);
    allowed.set(Toolbox::Time, State::Offer);
    let before = allowed.tools();
    let opener = before.last().unwrap();
    assert_eq!(before.len(), 4);
    assert_eq!(opener.name, "open_toolbox");
    let line = "\n- time: The current date and time, and sums with dates";
    assert!(opener.description.ends_with(line));
    assert_eq!(
        opener.parameters["properties"]["name"]["enum"],
        json!(["time"])
    );

    // The calls after it in the same step can use what it opened.
    let day = || call("get_day_of_week", DAY);
    let calls = [day(), call("open_toolbox", TIME), day()];
    let opened = "Opened time. New tools: get_current_date, get_current_time, \
                  get_current_datetime, add_to_date, time_span, get_day_of_week";
    let first = "error: open the toolbox time first";
    assert_eq!(step(&mut allowed, &calls), [first, opened, "Wednesday"]);
    let after = names(&allowed);
    assert_eq!(after.len(), 9);
    assert!(!after.contains(&"open_toolbox"));
    let again = step(&mut allowed, &[call("open_toolbox", TIME)]);
    assert!(again[0].starts_with("time is open already. Its tools: get_current_date"));
}

#[test]
fn a_box_that_is_off_is_not_given_away() {
    let mut allowed = Allowed::workspace(false);
    assert_eq!(names(&allowed), ["list_files", "read_file", "search_files"]);
    let results = step(
        &mut allowed,
        &[call("get_day_of_week", DAY), call("open_toolbox", TIME)],
    );
    let available = "available: list_files, read_file, search_files";
    assert_eq!(
        results[0],
        format!("error: no tool named get_day_of_week; {available}")
    );
    assert_eq!(
        results[1],
        format!("error: no tool named open_toolbox; {available}")
    );
    assert!(!Allowed::default().any());

    let mut allowed = Allowed::default();
    allowed.set(Toolbox::Time, State::Offer);
    let results = step(
        &mut allowed,
        &[
            call("open_toolbox", r#"{"name":"workspace"}"#),
            call("open_toolbox", "{}"),
        ],
    );
    assert_eq!(
        results,
        [
            "error: no toolbox named workspace; on offer: time",
            "error: name is missing"
        ]
    );
}

#[test]
fn an_opened_box_is_known_also_if_nothing_else_fits() {
    let mut allowed = Allowed::default();
    allowed.set(Toolbox::Time, State::Offer);
    let calls = [call("open_toolbox", TIME), call("get_day_of_week", DAY)];
    let outcomes = run(None, &mut allowed, &calls, &AtomicBool::new(false));
    let outcomes = refuse_found(&calls, outcomes, FULL);
    assert!(outcomes[0].result.starts_with("Opened time."));
    assert_eq!(outcomes[1].result, format!("error: {FULL}"));
    assert_eq!(allowed.state(Toolbox::Time), State::Open);
}

#[test]
fn calls_about_time_have_labels() {
    let label = |name, arguments| label(&call(name, arguments));
    assert_eq!(label("open_toolbox", TIME), "open_toolbox time");
    assert_eq!(
        label(
            "time_span",
            r#"{"from":"2026-12-30","to":"2027-02-28","unit":"hours"}"#
        ),
        "time_span 2026-12-30 to 2027-02-28 hours"
    );
    assert_eq!(
        label(
            "add_to_date",
            r#"{"date":"2026-12-30","months":1,"days":"-2"}"#
        ),
        "add_to_date 2026-12-30 +1 months -2 days"
    );
}

#[test]
fn errors_about_what_is_in_a_file_are_known() {
    let place = Place::new(&[("a", b"one\n"), ("binary", b"\0"), (".gitignore", b"")]);
    let read = |arguments| place.call("read_file", arguments);
    let edit = |path, old| place.call("edit_file", &edit(path, old, "x"));
    for outcome in [
        read(r#"{"path":"a","first_line":9}"#),
        read(r#"{"path":"binary"}"#),
        edit("a", "two"),
        edit("binary", "two"),
    ] {
        assert!(outcome.failed && outcome.tells, "{outcome:?}");
    }
    for outcome in [
        read(r#"{"path":"b"}"#),
        read(r#"{"path":"a","first_line":"x"}"#),
        edit("a", ""),
        edit("b", "one"),
    ] {
        assert!(outcome.failed && !outcome.tells, "{outcome:?}");
    }
}

#[test]
fn changes_to_one_file_are_one_replacement() {
    let place = Place::new(&[("a", "日one two three\r\nfour\r\n".as_bytes())]);
    let made = |edits: &[(&str, &str)]| {
        let calls: Vec<_> = edits.iter().map(|(old, new)| edit("a", old, new)).collect();
        let calls: Vec<_> = calls
            .iter()
            .map(|call| ("edit_file", call.as_str()))
            .collect();
        let changes = place.step(&calls).into_iter().map(|o| o.change.unwrap());
        let changes: Vec<_> = changes.collect();
        let text = changes.last().unwrap().text.to_string();
        let all = together(&changes.iter().collect::<Vec<_>>());
        if let Some(edits) = &all {
            let mut buffer = yoke_core::Buffer::new(Rope::from_str("日one two three\r\nfour\r\n"));
            buffer.replace(edits.clone());
            assert_eq!(buffer.rope().to_string(), text);
        }
        (text, all.map(|edits| edits.len()))
    };
    // Before, after and right beside each other.
    let (text, number) = made(&[
        ("two", "2222"),
        ("one", "x"),
        ("four\n", "a\nb\n"),
        (" three", ""),
    ]);
    assert_eq!((text.as_str(), number), ("日x 2222\r\na\r\nb\r\n", Some(4)));
    let (text, number) = made(&[("one", ""), ("日 two", "日2"), ("three", "3")]);
    assert_eq!((text.as_str(), number), ("日2 3\r\nfour\r\n", Some(3)));
    // One in the text of another.
    let (text, number) = made(&[("two", "a b c"), ("a b", "x")]);
    assert_eq!(
        (text.as_str(), number),
        ("日one x c three\r\nfour\r\n", None)
    );
}

#[test]
fn a_file_with_unsaved_text_from_earlier_is_not_changed() {
    let place = Place::new(&[("unsaved", b"a\n")]);
    let outcome = place.call("edit_file", &edit("unsaved", "a", "b"));
    assert_eq!(outcome.result, "error: unsaved cannot be changed");
    assert!(outcome.why.unwrap().contains("open it first"));
}

#[test]
fn nothing_that_a_model_or_user_reads_says_project() {
    let mut texts: Vec<String> = boxes::every()
        .iter()
        .map(|tool| format!("{} {} {}", tool.name, tool.description, tool.parameters))
        .collect();
    texts.extend(
        crate::command::COMMANDS
            .iter()
            .map(|c| format!("{} {}", c.name, c.title)),
    );
    texts.push(crate::llm::TEMPLATE.into());
    for text in texts {
        assert!(!text.to_lowercase().contains("project"), "{text}");
    }
}
