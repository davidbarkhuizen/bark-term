use super::*;
use std::time::Duration;

fn sheet(source: &str, width: u16) -> Sheet {
    sheet_with_tab(source, width, 4)
}

fn sheet_with_tab(source: &str, width: u16, tab: usize) -> Sheet {
    let theme = &Theme::DARK;
    Sheet::new(&parse(source), 1, width, Look { tab, theme })
}

#[test]
fn tabs_are_as_wide_as_the_setting_says() {
    for (tab, wanted) in [(2, "a b"), (4, "a   b"), (8, "a       b")] {
        let sheet = sheet_with_tab("```\na\tb\n```\n", 40, tab);
        assert_eq!(lines(&sheet)[0].trim_end(), wanted);
    }
}

fn lines(sheet: &Sheet) -> Vec<String> {
    let text = |row: &Row| row.pieces.iter().map(|p| &*p.text).collect::<String>();
    sheet.rows.iter().map(text).collect()
}

fn style(sheet: &Sheet, text: &str) -> Style {
    let mut pieces = sheet.rows.iter().flat_map(|row| &row.pieces);
    let found = pieces.find(|piece| piece.text.contains(text));
    found.unwrap_or_else(|| panic!("no {text}")).style
}

/// Every supported element and every placeholder.
#[test]
fn the_page_looks_as_stored() {
    let sheet = sheet(include_str!("../../testdata/preview.md"), 44);
    let lines = lines(&sheet);
    assert!(lines.iter().all(|line| line.width() <= 44));
    let lines: Vec<_> = lines.iter().map(|line| line.trim_end()).collect();
    let shown = lines.join("\n") + "\n";
    let stored = include_str!("../../testdata/preview.txt");
    assert!(shown == stored, "{shown}");
}

#[test]
fn styles() {
    let sheet = sheet(include_str!("../../testdata/preview.md"), 60);
    let has = |text, modifier| style(&sheet, text).add_modifier.contains(modifier);
    assert!(has("Heading 1", Modifier::BOLD) && has("Heading 1", Modifier::UNDERLINED));
    assert!(has("bold", Modifier::BOLD));
    assert!(has("italic", Modifier::ITALIC));
    assert!(has("struck", Modifier::CROSSED_OUT));
    assert!(has("link", Modifier::UNDERLINED));
    for code in ["inline code", "fn main"] {
        assert_eq!(style(&sheet, code).bg, Theme::DARK.code.bg, "{code}");
    }
    for label in [
        "[image: A cat",
        "[diagram",
        "[math]",
        "[html]",
        "[unsupported",
    ] {
        assert_eq!(style(&sheet, label).fg, Theme::DARK.dim.fg, "{label}");
    }
    let headings: Vec<_> = (1..=6)
        .map(|n| style(&sheet, &format!("Heading {n}")))
        .collect();
    for (i, one) in headings.iter().enumerate() {
        assert!(!headings[..i].contains(one), "heading {}", i + 1);
    }
}

#[test]
fn nothing_is_lost_or_too_wide_when_narrow() {
    let source = include_str!("../../testdata/preview.md");
    let letters = |sheet: &Sheet| {
        let mut all: Vec<char> = lines(sheet).concat().chars().collect();
        all.retain(|c| c.is_alphanumeric());
        all.sort_unstable();
        all
    };
    let whole = letters(&sheet(source, 200));
    for width in 2..60 {
        let sheet = sheet(source, width);
        assert_eq!(letters(&sheet), whole, "width {width}");
        // A list's mark is kept even where there is no room to indent.
        if width >= 16 {
            for line in lines(&sheet) {
                assert!(line.width() <= width.into(), "{width}: {line}");
            }
        }
    }
    let deep = "> ".repeat(30) + "words in a deep quote";
    assert!(lines(&sheet(&deep, 20)).iter().all(|l| l.width() <= 20));
}

#[test]
fn control_characters_are_not_sent() {
    let source = "a\u{1b}[31m `b\u{1b}c`\n\n```\nd\u{7}\u{9b}\n```\n\n![e\u{1b}](f\u{1b})\n\n|\u{1b}|\n|-|\n";
    for line in lines(&sheet(source, 40)) {
        assert!(!line.contains(char::is_control), "{line:?}");
    }
}

#[test]
fn links_are_found_in_order() {
    let source = "[a](1) text [b](2)\n\n".to_owned() + &"x\n\n".repeat(20) + "[c **d**](3)";
    let sheet = sheet(&source, 40);
    assert_eq!((sheet.link_at(0, 0), sheet.link_at(0, 1)), (Some(0), None));
    assert_eq!((sheet.link_at(0, 7), sheet.link_at(99, 0)), (Some(1), None));
    let next = |chosen, back, top| sheet.next_link(chosen, back, top, 5);
    assert_eq!(next(None, false, 0), Some(0));
    assert_eq!(next(Some(0), false, 0), Some(1));
    assert_eq!(next(Some(1), false, 0), Some(2));
    assert_eq!(next(Some(0), true, 0), None);
    // One that has scrolled away does not count.
    assert_eq!(next(Some(0), false, 10), Some(2));
    assert_eq!(next(None, true, 10), Some(1));
    let row = sheet.row_of_link(2).unwrap();
    assert_eq!(next(Some(2), true, row), Some(1));
    assert_eq!(next(Some(2), false, row), None);
}

#[test]
fn rows_are_found_by_source_line() {
    let sheet = sheet("# a\n\nb\nc\nd\n\n```\ne\nf\n```\n", 40);
    // a, blank, "b c d", blank, e, f
    let rows: Vec<_> = (0..9).map(|line| sheet.row_of(line)).collect();
    assert_eq!(rows, [0, 0, 2, 2, 2, 2, 2, 4, 5]);
    assert_eq!(Sheet::default().row_of(5), 0);
}

#[test]
fn only_the_latest_request_matters() {
    let (done, sheets) = channel();
    let worker = start_preview(move |sheet| {
        let _ = done.send(sheet);
    });
    for version in 1..=200 {
        let request = PageRequest {
            version,
            rope: Rope::from_str(&format!("text {version}")),
            width: 40,
            tab: 4,
            theme: Theme::TERMINAL,
        };
        worker.send(request).unwrap();
    }
    loop {
        let sheet = sheets.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(lines(&sheet), [format!("text {}", sheet.version)]);
        if sheet.version == 200 {
            break;
        }
    }
}
