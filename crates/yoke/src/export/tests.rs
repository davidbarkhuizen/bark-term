use std::time::{Duration, UNIX_EPOCH};

use jiff::tz::Offset;
use yoke_llm::{Kind, Usage};
use yoke_syntax::markdown::{BlockKind, parse};

use super::*;
use crate::approval::By;
use crate::dialogs::{Attachment, Step};
use crate::llm::Tools;
use crate::tools::Boxes;

fn exchange(question: &str, reply: &str, end: Option<End>) -> Exchange {
    Exchange {
        question: question.into(),
        // Late in the evening of 30 December in UTC.
        asked: Some(UNIX_EPOCH + Duration::from_secs(1_798_673_400)),
        attached: Vec::new(),
        kind: Kind::Ollama,
        model: "small".into(),
        think: None,
        tools: Tools::Off,
        edits: false,
        yolo: false,
        boxes: Boxes::default(),
        system: String::new(),
        steps: Vec::new(),
        thinking: String::new(),
        reply: reply.into(),
        usage: None,
        end,
    }
}

fn call(name: &str, arguments: &str, result: &str, why: Option<&str>) -> (Call, Outcome) {
    let call = Call {
        id: "x".into(),
        name: name.into(),
        arguments: arguments.into(),
    };
    let why = why.map(str::to_owned);
    let outcome = Outcome::again(&call, result.into(), why.is_some(), why);
    (call, outcome)
}

fn step(thinking: &str, text: &str, calls: Vec<(Call, Outcome)>) -> Step {
    Step {
        thinking: thinking.into(),
        text: text.into(),
        calls,
        usage: Usage {
            read: 1_000,
            written: 10,
        },
        sent: true,
    }
}

/// One with everything in it.
fn dialog() -> Vec<Exchange> {
    let mut one = exchange(
        "Why does\nthis lock?",
        "The *second* one:\n\n```rust\nlock()\n```\n",
        Some(End::Whole),
    );
    one.system = "You are small.".into();
    one.attached.push(Attachment {
        name: "src/app.rs, lines 1-2".into(),
        text: "a\n```\nb".into(),
    });
    let mut edit = call(
        "edit_file",
        r#"{"path":"a.rs","old_text":"one\ntwo","new_text":"three"}"#,
        "changed a.rs",
        None,
    );
    edit.1.by = Some(By::Yolo);
    one.steps = vec![
        step(
            "where?",
            "I'll look.",
            vec![
                call("read_file", r#"{"path":"a.rs"}"#, "1: <b>\n", None),
                call(
                    "read_file",
                    r#"{"path":"b"}"#,
                    "error: no",
                    Some("outside the workspace"),
                ),
            ],
        ),
        step(
            "",
            "",
            vec![edit, call("edit_file", "{", "error: bad", Some("bad"))],
        ),
    ];
    one.thinking = "aha".into();
    one.usage = Some(Usage {
        read: 3_000,
        written: 20,
    });
    let mut two = exchange("And then?", "Then it wor", Some(End::Stopped));
    two.model = "big_one".into();
    two.system = "You are big.".into();
    let failed = "cannot reach Ollama at http://10.0.0.7:11434";
    vec![
        one,
        two,
        exchange("Go on", "a", Some(End::CutOff)),
        exchange("Go on", "", Some(End::Failed(failed.into()))),
        exchange("Go on", "", Some(End::Whole)),
    ]
}

fn zone() -> TimeZone {
    TimeZone::fixed(Offset::constant(2))
}

fn markdown(exchanges: &[Exchange], version: Version) -> String {
    Export::of(exchanges, version, &zone()).markdown()
}

const ENDS: &str = "
## You

> Go on

## small

a

*[cut off by a limit on its length]*

## You

> Go on

## small

*[failed: cannot reach Ollama at (address left out)]*

## You

> Go on

## small

*[the model gave no answer]*
";

#[test]
fn the_summary_is_the_conversation() {
    let expected = "# Why does this lock?

*31 December 2026*

## You

> Why does  \n> this lock?

*Attached: `src/app.rs, lines 1-2` (1 KB)*

## small

I'll look.

- `read_file a.rs (1 KB)`
- `read_file b: outside the workspace`
- `edit_file a.rs [yolo]`
- `edit_file: bad`

The *second* one:

```rust
lock()
```

## You

> And then?

## big\\_one

Then it wor

*[stopped]*
";
    let text = markdown(&dialog(), Version::Summary);
    assert_eq!(text, format!("{expected}{ENDS}"));
}

#[test]
fn the_detail_has_all_of_it() {
    let expected = "# Why does this lock?

*31 December 2026*

*System prompt*

```text
You are small.
```

## You

> Why does  \n> this lock?

*Attached: `src/app.rs, lines 1-2` (1 KB)*

````text
a
```
b
````

## small

*Thinking*

```text
where?
```

I'll look.

- `read_file a.rs (1 KB)`

```json
{\"path\":\"a.rs\"}
```

```text
1: <b>
```

- `read_file b: outside the workspace`

```json
{\"path\":\"b\"}
```

```text
error: no
```

- `edit_file a.rs [yolo]`

```diff
- one
- two
+ three
```

```text
changed a.rs
```

- `edit_file: bad`

```json
{
```

```text
error: bad
```

*Thinking*

```text
aha
```

The *second* one:

```rust
lock()
```

*3 requests, 5k tokens read, 40 written*

*System prompt*

```text
You are big.
```

## You

> And then?

## big\\_one

Then it wor

*[stopped]*
";
    let text = markdown(&dialog(), Version::Detail);
    assert_eq!(text, format!("{expected}{ENDS}"));
}

/// Everything that could be misunderstood, wherever it can come from.
const HOSTILE: &str =
    "```\n<pre>\n<!-- `a` \u{1b}[2J \u{202e}<script>alert(1)</script> [x](javascript:y)";

fn hostile() -> Vec<Exchange> {
    let line = HOSTILE.replace('\n', " ");
    let mut one = exchange(HOSTILE, HOSTILE, Some(End::Failed(line.clone())));
    one.model = line.clone();
    one.system = HOSTILE.into();
    one.thinking = HOSTILE.into();
    one.attached.push(Attachment {
        name: line.clone(),
        text: HOSTILE.into(),
    });
    let calls = vec![
        call(&line, HOSTILE, HOSTILE, None),
        call("read_file", HOSTILE, HOSTILE, Some(&line)),
    ];
    one.steps = vec![step(HOSTILE, HOSTILE, calls)];
    vec![one.clone(), one]
}

#[test]
fn no_message_changes_those_after_it() {
    for version in [Version::Summary, Version::Detail] {
        let text = markdown(&hostile(), version);
        assert!(!text.contains(['\u{1b}', '\u{202e}']), "{text}");
        let blocks = parse(&text).blocks;
        let count = |wanted: fn(&BlockKind) -> bool| {
            let blocks = blocks.iter().filter(|block| wanted(&block.kind));
            blocks.count()
        };
        assert_eq!(
            count(|kind| matches!(kind, BlockKind::Heading(2, _))),
            4,
            "{text}"
        );
        assert_eq!(
            count(|kind| matches!(kind, BlockKind::Quote(_))),
            2,
            "{text}"
        );
        let shown = format!("{blocks:?}");
        assert!(!shown.contains("[html]"), "{shown}");
    }
}

#[test]
fn a_reply_that_arrives_is_marked() {
    let mut one = exchange("a", "par", None);
    let text = markdown(std::slice::from_ref(&one), Version::Summary);
    assert!(
        text.ends_with("## small\n\npar\n\n*[still arriving]*\n"),
        "{text}"
    );
    one.reply.clear();
    one.thinking = "hm".into();
    let text = markdown(&[one], Version::Summary);
    assert!(text.ends_with("## small\n\n*[still arriving]*\n"), "{text}");
}

#[test]
fn names_come_from_the_first_question() {
    let long = "a".repeat(60);
    let cut = "a".repeat(50);
    for (question, expected) in [
        ("Why does this lock?", "why-does-this-lock"),
        ("  Größe,\n\n日本語/../x", "größe-日本語-x"),
        ("?!", "dialog"),
        (&long, &cut),
        (
            "one two three four five six seven eight nine ten eleven",
            "one-two-three-four-five-six-seven-eight-nine-ten",
        ),
    ] {
        let exchanges = [exchange(question, "", None)];
        let export = |version| Export::of(&exchanges, version, &zone());
        let name = export(Version::Summary).name("md");
        assert_eq!(name, format!("2026-12-31-{expected}.md"));
        let name = export(Version::Detail).name("md");
        assert_eq!(name, format!("2026-12-31-{expected}-detail.md"));
    }
    // The file did not say when.
    let mut one = exchange("a", "", None);
    one.asked = None;
    let export = Export::of(&[one], Version::Summary, &zone());
    assert_eq!(export.name("md"), "a.md");
    assert!(export.markdown().starts_with("# a\n\n## You"));
}

#[test]
fn text_in_a_line_is_exactly_as_it_is() {
    for (text, expected) in [
        ("a", "`a`"),
        ("a `b` c", "``a `b` c``"),
        ("``a", "``` ``a ```"),
        (" a", "`  a `"),
    ] {
        assert_eq!(code(text), expected);
        let blocks = parse(expected).blocks;
        let BlockKind::Paragraph(spans) = &blocks[0].kind else {
            panic!();
        };
        assert_eq!((spans.len(), spans[0].text.as_str()), (1, text));
    }
}
