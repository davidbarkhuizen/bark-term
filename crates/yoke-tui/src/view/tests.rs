use super::*;
use yoke_core::{Motion, Rope, Selection};

fn draw(buffer: &Buffer, view: &mut View) -> (Vec<String>, Option<(u16, u16)>, Screen) {
    let area = Rect::new(0, 0, 24, 3);
    let mut screen = Screen::empty(area);
    view.follow(buffer, area, true);
    let cursor = view.draw(
        &mut screen,
        buffer,
        &Highlights::default(),
        &[],
        &Theme::TERMINAL,
    );
    let row = |y| (0..area.width).map(|x| screen[(x, y)].symbol()).collect();
    ((0..area.height).map(row).collect(), cursor, screen)
}

fn buffer(text: &str) -> Buffer {
    Buffer::new(Rope::from_str(text))
}

#[test]
fn shows_controls_tabs_and_wide_characters() {
    let buffer = buffer("a\x1b[31mb\tc\u{85}\n日本 👩‍👩‍👧x\r\n");
    let (rows, ..) = draw(&buffer, &mut View::default());
    assert_eq!(rows[0].trim_end(), " 1 a␛[31mb c·");
    assert!(rows[1].starts_with(" 2 日 本  👩‍👩‍👧 x"), "{:?}", rows[1]);
    assert_eq!(printable("a\n\x1b]0;x\u{9b}é"), "a␊␛]0;x·é");
}

#[test]
fn cursor_stays_visible_and_clicks_find_it() {
    let long = "日本\tabc e\u{301}👩‍👩‍👧".repeat(3_000);
    let mut buffer = buffer(&format!("{long}\nshort\n\n{long}\n"));
    for wrap in [false, true] {
        let mut view = View {
            wrap,
            ..View::default()
        };
        buffer.move_all(Motion::FileStart, false);
        let mut check = |buffer: &mut Buffer, what: &str| {
            let (_, cursor, _) = draw(buffer, &mut view);
            let at = cursor.unwrap_or_else(|| panic!("{what}, wrap {wrap}"));
            assert!(at.0 >= 3, "{what} {at:?}");
            assert_eq!(view.position(buffer, at.0, at.1), buffer.primary().head);
            view.vertical(buffer, buffer.primary().head, 1, 7)
        };
        for motion in [
            Motion::LineEnd,
            Motion::Left,
            Motion::LineStart,
            Motion::Right,
            Motion::FileEnd,
            Motion::WordLeft,
            Motion::WordLeft,
        ] {
            buffer.move_all(motion, false);
            check(&mut buffer, &format!("{motion:?}"));
        }
        buffer.move_all(Motion::FileStart, false);
        for step in 0..200 {
            let next = check(&mut buffer, &format!("down {step}"));
            buffer.set_selections(vec![Selection::at(next)]);
        }
    }
}

#[test]
fn rows_cover_a_wrapped_text_once_in_both_directions() {
    let long = "some words, 日本 e\u{301} and👩‍👩‍👧more".repeat(700);
    let buffer = buffer(&format!("\n{long}\n{}\n\nend", "x".repeat(9_000)));
    let mut view = View {
        wrap: true,
        ..View::default()
    };
    view.follow(&buffer, Rect::new(0, 0, 24, 3), true);
    let mut rows = vec![view.top_row(&buffer)];
    while let Some(next) = view.next(&buffer, rows[rows.len() - 1]) {
        rows.push(next);
    }
    for pair in rows.windows(2) {
        let joined = pair[0].end == pair[1].start;
        assert!(joined || pair[1].line == pair[0].line + 1, "{pair:?}");
    }
    let last = rows[rows.len() - 1];
    assert_eq!(last.end, buffer.rope().len_chars());
    for (i, row) in rows.iter().enumerate().step_by(31) {
        assert_eq!(view.row_at(&buffer, row.start), *row);
        assert_eq!(view.back(&buffer, last, rows.len() - 1 - i), *row);
    }
    assert_eq!(view.back(&buffer, last, 1_000_000), rows[0]);
}

#[test]
fn words_wrap_whole() {
    let buffer = buffer("some words that wrap here\nnext");
    let mut view = View {
        wrap: true,
        ..View::default()
    };
    let (rows, ..) = draw(&buffer, &mut view);
    let rows: Vec<_> = rows.iter().map(|r| r.trim_end()).collect();
    assert_eq!(rows, [" 1 some words that", "   wrap here", " 2 next"]);
    // Up and down move by rows, and keep the column.
    assert_eq!(view.vertical(&buffer, 2, 1, 2), 18);
    assert_eq!(view.vertical(&buffer, 18, 1, 2), 28);
    assert_eq!(view.vertical(&buffer, 28, -2, 2), 2);
}

#[test]
fn columns_are_kept_past_tabs_and_wide_characters() {
    let buffer = buffer("\tab\n日本語\n12345678");
    let view = View::default();
    assert_eq!(view.column(&buffer, 2), 5);
    // Column 5 is in the middle of a wide character.
    assert_eq!(view.vertical(&buffer, 2, 1, 5), 6);
    assert_eq!(view.vertical(&buffer, 2, 2, 5), 13);
    assert_eq!(view.vertical(&buffer, 2, 9, 5), 13);
}

#[test]
fn cursors_and_selected_line_ends_are_marked() {
    let mut buffer = buffer("ab\ncd");
    let selection = Selection { anchor: 1, head: 4 };
    buffer.set_selections(vec![Selection::at(0), selection]);
    let (_, cursor, screen) = draw(&buffer, &mut View::default());
    assert_eq!(cursor, Some((4, 1)));
    let reversed = |x, y| screen[(x, y)].modifier.contains(Modifier::REVERSED);
    assert!(reversed(3, 0) && !reversed(4, 0));
    let selected = Theme::TERMINAL.selection.bg.unwrap();
    let cells = [(4, 0), (5, 0), (6, 0), (3, 1), (4, 1)];
    let found = cells.map(|at| screen[at].bg == selected);
    assert_eq!(found, [true, true, false, true, false]);
}

#[test]
fn copied_text_has_no_control_characters() {
    for (text, expected) in [
        ("a\tb\r\nc\rd\n\r\n", "a\tb\nc\nd\n\n"),
        ("\u{1b}[201~|\u{7}|\0|\u{7f}|\u{9b}", "␛[201~|␇|␀|␡|·"),
        ("\u{202a}\u{202e}|\u{2066}\u{2069}", "··|··"),
        // The joiners in emoji and the marks for one place stay.
        (
            "👩\u{200d}👧 \u{200b}\u{200e}\u{200f} e\u{301} שלום",
            "👩\u{200d}👧 \u{200b}\u{200e}\u{200f} e\u{301} שלום",
        ),
    ] {
        assert_eq!(copyable(text), expected);
    }
}

#[test]
fn a_message_is_beside_its_mark() {
    let buffer = buffer("one two three four five six");
    let mut view = View {
        wrap: true,
        ..View::message()
    };
    // It needs a second row only because of the mark.
    let (rows, cursor, _) = draw(&buffer, &mut view);
    assert_eq!(cursor, Some((2, 0)));
    assert!(rows[0].starts_with("> one two"), "{rows:?}");
    assert!(rows[1].starts_with("  "), "{rows:?}");
    // A click on the mark goes to the first character.
    assert_eq!(view.position(&buffer, 0, 0), 0);
    assert_eq!(view.position(&buffer, 2, 0), 0);
    assert_eq!(view.position(&buffer, 3, 0), 1);

    let text = self::buffer("123456789");
    // The scroll bar has the last column, and a full row leaves no place for
    // the cursor.
    for (width, rows, left) in [(12, 1, 0), (13, 1, 2), (11, 1, 0), (10, 2, 0)] {
        assert_eq!(view.rows_needed(&text, width, 9), rows, "{width}");
        assert_eq!(view.gutter(&text, width), left, "{width}");
    }
    assert_eq!(view.rows_needed(&self::buffer("1234567890"), 13, 9), 2);
}
