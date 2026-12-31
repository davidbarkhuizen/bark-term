//! Lays out the messages of a dialog, on a thread of its own.

use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use ratatui::style::{Modifier, Style};
use yoke_syntax::Kind;
use yoke_syntax::markdown::{Span, parse_lines};

use crate::preview::{Look, Row, Sheet, drawn, has_room, wrap};
use crate::{MARK, Theme, printable};

/// How a part of a dialog is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    /// Who wrote what follows. Comes after an empty row.
    Name,
    /// What the user wrote: exactly as it is, beside a mark.
    Question,
    /// Exactly as it is.
    Plain,
    /// The same, but less important.
    Dim,
    /// The same, as a link to the address that `fold` gives this number.
    Fold(usize),
    /// Lines that a change takes away.
    Removed,
    Added,
    /// The name of a file and a line of it, with a colon between them. A link
    /// to that.
    File,
    Markdown,
}

const FOLD: &str = "fold:";

fn fold(number: usize) -> String {
    format!("{FOLD}{number}")
}

/// The number of a `Show::Fold`, if the address is of one.
pub fn folded(address: &str) -> Option<usize> {
    address.strip_prefix(FOLD)?.parse().ok()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub show: Show,
    pub text: Arc<str>,
}

pub struct DialogRequest {
    pub version: u64,
    pub width: u16,
    /// How wide a tab looks.
    pub tab: usize,
    pub theme: Theme,
    pub parts: Vec<Part>,
}

/// Starts a thread that lays out the latest request. It ends when the sender
/// is dropped.
pub fn start_dialog(respond: impl Fn(Sheet) + Send + 'static) -> Sender<DialogRequest> {
    let (sender, requests) = channel::<DialogRequest>();
    thread::spawn(move || {
        let mut look = None;
        // Each part by itself, so that only the last is laid out while it grows.
        let mut done: Vec<(Part, Sheet)> = Vec::new();
        while let Ok(first) = requests.recv() {
            let request = requests.try_iter().last().unwrap_or(first);
            let wanted = (request.width, request.tab, request.theme);
            if look != Some(wanted) {
                look = Some(wanted);
                done.clear();
            }
            done.truncate(request.parts.len());
            for (i, part) in request.parts.iter().enumerate() {
                if done.get(i).is_none_or(|(before, _)| before != part) {
                    done.truncate(i);
                    done.push((part.clone(), lay_out(part, &request)));
                }
            }
            respond(joined(&done, &request));
        }
    });
    sender
}

fn lay_out(part: &Part, request: &DialogRequest) -> Sheet {
    let theme = &request.theme;
    match part.show {
        Show::Markdown => {
            let look = Look {
                tab: request.tab,
                theme,
            };
            Sheet::new(&parse_lines(&part.text), 0, request.width, look)
        }
        Show::Name => {
            let mut sheet = plain(
                &printable(&part.text),
                theme.text.add_modifier(Modifier::BOLD),
                request,
            );
            for row in &mut sheet.rows {
                row.line += 1;
            }
            sheet.rows.insert(0, Row::default());
            sheet
        }
        Show::Question => question(&part.text, request),
        Show::Plain => plain(&part.text, theme.text, request),
        Show::Dim => plain(&part.text, theme.dim, request),
        Show::Fold(number) => linked(&part.text, theme.dim, fold(number), request),
        Show::Removed => plain(&part.text, theme.text.patch(theme.removed), request),
        Show::Added => plain(&part.text, theme.text.patch(theme.added), request),
        Show::File => {
            let (name, line) = part.text.rsplit_once(':').unwrap_or((&part.text, "1"));
            let style = theme.text.patch(theme.kind(Kind::Link));
            linked(&part.text, style, file(name, line), request)
        }
    }
}

/// The mark is before the first row, and the others begin below its text.
fn question(text: &str, request: &DialogRequest) -> Sheet {
    let theme = &request.theme;
    let width = request.width.into();
    if !has_room(width, MARK.len()) {
        return plain(text, theme.text, request);
    }
    let mut sheet = plain_within(text, theme.text, width - MARK.len(), request);
    for (i, row) in sheet.rows.iter_mut().enumerate() {
        let mark = if i == 0 { MARK } else { "  " };
        row.pieces.insert(0, drawn(mark, theme.dim));
    }
    sheet
}

/// The address of a line in a file of the workspace.
fn file(name: &str, line: &str) -> String {
    let mut address = String::from("./");
    for byte in name.bytes() {
        match byte {
            b'%' | b'#' | b'?' => address += &format!("%{byte:02x}"),
            // The rest of a character that was not ASCII comes one by one.
            byte if byte.is_ascii() => address.push(byte.into()),
            byte => address += &format!("%{byte:02x}"),
        }
    }
    format!("{address}#L{line}")
}

fn linked(text: &str, style: Style, address: String, request: &DialogRequest) -> Sheet {
    let mut sheet = plain(text, style, request);
    let pieces = sheet.rows.iter_mut().flat_map(|row| &mut row.pieces);
    pieces.for_each(|piece| piece.link = Some(0));
    sheet.links.push(address);
    sheet
}

fn plain(text: &str, style: Style, request: &DialogRequest) -> Sheet {
    plain_within(text, style, request.width.into(), request)
}

fn plain_within(text: &str, style: Style, width: usize, request: &DialogRequest) -> Sheet {
    let mut sheet = Sheet::default();
    let tab = " ".repeat(request.tab);
    for (line, text) in text.lines().enumerate() {
        let span = Span {
            text: text.into(),
            look: Default::default(),
        };
        let mut rows = wrap(&vec![span], width, style, &request.theme, &tab);
        if rows.is_empty() {
            rows.push(Vec::new());
        }
        let rows = rows.into_iter().map(|pieces| Row { line, pieces });
        sheet.rows.extend(rows);
    }
    sheet
}

fn joined(parts: &[(Part, Sheet)], request: &DialogRequest) -> Sheet {
    let mut all = Sheet {
        version: request.version,
        width: request.width,
        ..Sheet::default()
    };
    // The lines are counted through all parts, so that a row can be found again
    // in another width.
    let mut lines = 0;
    for (_, sheet) in parts {
        let links = all.links.len();
        all.links.extend_from_slice(&sheet.links);
        all.rows.extend(sheet.rows.iter().cloned().map(|mut row| {
            row.line += lines;
            for piece in &mut row.pieces {
                piece.link = piece.link.map(|link| link + links);
            }
            row
        }));
        lines = all.rows.last().map_or(0, |row| row.line + 1);
    }
    // The first name needs no empty row before it.
    if !all.rows.is_empty() {
        all.rows.remove(0);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn tabs_look_like_spaces_and_are_copied_as_tabs() {
        let source = "\tone\ttwo  \t three\n\t\n\n日\t\tfour\tfive";
        for width in 1..40 {
            let request = DialogRequest {
                version: 1,
                width,
                tab: 4,
                theme: Theme::TERMINAL,
                parts: Vec::new(),
            };
            let look = |text: &str| -> Vec<String> {
                let sheet = plain(text, request.theme.text, &request);
                let rows = sheet.rows.iter();
                let row = |row: &Row| row.pieces.iter().map(|p| &*p.text).collect::<String>();
                rows.map(|r| row(r).trim_end().to_owned()).collect()
            };
            assert_eq!(look(source), look(&source.replace('\t', "    ")), "{width}");
            if width < 7 {
                // The first word does not fit beside its indentation, which
                // is left out then, as spaces are.
                continue;
            }
            let sheet = plain(source, request.theme.text, &request);
            let copied = sheet.text(sheet.place(0, 0), sheet.end());
            assert_eq!(copied, source, "{width}");
        }
    }

    #[test]
    fn rows_are_found_again_in_another_width() {
        let part = |show, text: &str| Part {
            show,
            text: text.into(),
        };
        let long = "word ".repeat(30);
        let reply = format!("# {long}\n\n{long}\n{long}\n\n- a\n- {long}\n\n```\na\nb\n```");
        let parts = [
            part(Show::Name, "You"),
            part(Show::Plain, &format!("{long}\n\n{long}\nend")),
            part(Show::Name, "small"),
            part(Show::Fold(1), "a step"),
            part(Show::Markdown, &reply),
            part(Show::Name, "You"),
            part(Show::Plain, "last"),
        ];
        let sheet = |width| {
            let request = DialogRequest {
                version: 1,
                width,
                tab: 4,
                theme: Theme::TERMINAL,
                parts: parts.to_vec(),
            };
            let laid_out = |part: &Part| (part.clone(), lay_out(part, &request));
            joined(&parts.iter().map(laid_out).collect::<Vec<_>>(), &request)
        };
        let wide = sheet(400);
        let lines: Vec<_> = wide.rows.iter().map(|row| row.line).collect();
        assert!(lines.is_sorted(), "{lines:?}");
        for width in [12, 20, 33, 80] {
            let narrow = sheet(width);
            for (row, line) in lines.iter().enumerate() {
                let place = narrow.same_place(&wide, row);
                assert_eq!(narrow.rows[place].line, *line, "{width} {row}");
                assert_eq!(wide.rows[wide.same_place(&narrow, place)].line, *line);
            }
        }
    }

    #[test]
    fn a_question_is_beside_its_mark() {
        let look = |text: &str, width| -> (Vec<String>, String) {
            let request = DialogRequest {
                version: 1,
                width,
                tab: 4,
                theme: Theme::TERMINAL,
                parts: Vec::new(),
            };
            let part = Part {
                show: Show::Question,
                text: text.into(),
            };
            let sheet = lay_out(&part, &request);
            let row = |row: &Row| row.pieces.iter().map(|p| &*p.text).collect::<String>();
            let rows = sheet.rows.iter().map(row).collect();
            (rows, sheet.text(sheet.place(0, 0), sheet.end()))
        };
        let text = "\none two three\n\n\te\u{301}";
        for width in 1..40 {
            let (rows, copied) = look(text, width);
            // In a narrow window the text needs all the columns.
            assert_eq!(rows[0].starts_with("> "), width >= 12, "{width}");
            if width >= 12 {
                assert!(rows[1..].iter().all(|row| row.starts_with("  ")));
                assert_eq!(copied, text, "{width}");
            }
        }
        assert_eq!(look("one two three", 12).0, ["> one two", "  three"]);
    }

    #[test]
    fn parts_are_laid_out_by_themselves() {
        let (send, sheets) = channel();
        let worker = start_dialog(move |sheet| drop(send.send(sheet)));
        let part = |show, text: &str| Part {
            show,
            text: text.into(),
        };
        let mut parts = vec![
            part(Show::Name, "You"),
            part(Show::Plain, "# not a heading\n\n  a\tb"),
            part(Show::Name, "small"),
            part(Show::Markdown, "[one](x)\n\n```\nnever closed"),
            part(Show::Name, "You"),
            part(Show::Markdown, "[two](y) and more"),
        ];
        let mut version = 0;
        let mut lay_out = |parts: &[Part], width| {
            version += 1;
            let request = DialogRequest {
                version,
                width,
                tab: 4,
                theme: Theme::TERMINAL,
                parts: parts.to_vec(),
            };
            worker.send(request).unwrap();
            let sheet = sheets.recv_timeout(Duration::from_secs(10)).unwrap();
            assert_eq!((sheet.version, sheet.width), (version, width));
            sheet
        };
        let text = |sheet: &Sheet| -> Vec<String> {
            let row = |row: &Row| {
                row.pieces
                    .iter()
                    .map(|p| p.text.as_str())
                    .collect::<String>()
            };
            sheet
                .rows
                .iter()
                .map(|r| row(r).trim_end().to_owned())
                .collect()
        };
        let sheet = lay_out(&parts, 20);
        assert_eq!(
            text(&sheet),
            [
                "You",
                "# not a heading",
                "",
                "  a    b",
                "",
                "small",
                "one",
                "",
                "never closed",
                "",
                "You",
                "two and more"
            ]
        );
        assert_eq!(sheet.links, ["x", "y"]);
        assert_eq!(sheet.link_at(11, 0), Some(1));
        // The last part grows, and the others stay.
        parts[5] = part(Show::Markdown, "[two](y) and more, and more");
        let grown = lay_out(&parts, 20);
        assert_eq!(text(&grown)[..11], text(&sheet)[..11]);
        assert_eq!(text(&grown)[11..], ["two and more, and", "more"]);
        assert_eq!(
            text(&lay_out(&parts[..2], 10)),
            ["You", "# not a", "heading", "", "  a    b"]
        );
        assert_eq!(lay_out(&[], 10).height(), 0);
        // Models often write one item per line without making a list.
        let reply = "one\n**two**\nthree\n\n- a\n  b";
        let sheet = lay_out(&[part(Show::Name, "x"), part(Show::Markdown, reply)], 20);
        let rows = text(&sheet);
        assert_eq!(rows[1..5], ["one", "two", "three", ""], "{rows:?}");
        assert!(rows[5].ends_with(" a") && rows[6] == "  b", "{rows:?}");
    }
}
