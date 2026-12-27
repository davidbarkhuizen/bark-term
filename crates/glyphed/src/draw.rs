use std::ops::Range;

use glyphed_tui::ratatui::Frame;
use glyphed_tui::ratatui::buffer::Buffer as Screen;
use glyphed_tui::ratatui::layout::Rect;
use glyphed_tui::ratatui::style::Style;
use glyphed_tui::{Theme, printable};
use unicode_width::UnicodeWidthStr;

use crate::document::Document;
use crate::prompt::Prompt;

/// Rows of a list above the bottom line.
const LIST: u16 = 12;

/// Everything the screen shows.
pub struct Scene<'a> {
    pub documents: &'a mut [Document],
    pub current: usize,
    pub prompt: Option<&'a mut Prompt>,
    pub notice: &'a str,
    pub theme: &'a Theme,
}

/// The top line, for finding which tab was clicked.
#[derive(Default)]
pub struct Tabs {
    pub row: u16,
    pub places: Vec<(Range<u16>, usize)>,
}

pub fn draw(frame: &mut Frame, scene: Scene) -> Tabs {
    let area = frame.area();
    let theme = scene.theme;
    let line = |y| Rect {
        y,
        height: 1.min(area.height),
        ..area
    };
    let bottom = line(area.bottom().saturating_sub(1));
    let text = Rect {
        y: area.y + 1.min(area.height),
        height: area.height.saturating_sub(2),
        ..area
    };
    let document = &mut scene.documents[scene.current];
    document
        .view
        .follow(&document.buffer, text, document.follow);
    let screen = frame.buffer_mut();
    let mut cursor = document
        .view
        .draw(screen, &document.buffer, &document.colours, theme);
    let status = status(document, scene.notice);
    let tabs = draw_tabs(screen, line(area.y), scene.documents, scene.current, theme);
    match scene.prompt {
        None => fill(screen, bottom, &status, theme.bar),
        Some(prompt) => cursor = draw_prompt(screen, text, bottom, prompt, scene.notice, theme),
    }
    if let Some(at) = cursor {
        frame.set_cursor_position(at);
    }
    tabs
}

fn status(document: &Document, notice: &str) -> String {
    let rope = document.buffer.rope();
    let head = document.buffer.primary().head;
    let line = rope.char_to_line(head);
    let column = head - rope.line_to_char(line);
    let mut status = format!(
        " {}{}  {}:{}",
        document.name(),
        if document.modified() { " *" } else { "" },
        line + 1,
        column + 1
    );
    let cursors = document.buffer.selections().len();
    if cursors > 1 {
        status += &format!("  {cursors} cursors");
    }
    for (applies, text) in [
        (document.lossy, "read-only: not valid UTF-8"),
        (document.gone, "deleted on disk"),
        (document.conflict, "changed on disk"),
        (document.colours.long_line, "long line: no colours"),
    ] {
        if applies {
            status += &format!("  [{text}]");
        }
    }
    if !notice.is_empty() {
        status += &format!("  {notice}");
    }
    status
}

fn fill(screen: &mut Screen, area: Rect, text: &str, style: Style) {
    let width = usize::from(area.width);
    screen.set_style(area, style);
    let blank = " ".repeat(width);
    screen.set_stringn(area.x, area.y, blank, width, style);
    screen.set_stringn(area.x, area.y, text, width, style);
}

fn draw_tabs(
    screen: &mut Screen,
    area: Rect,
    documents: &[Document],
    current: usize,
    theme: &Theme,
) -> Tabs {
    fill(screen, area, "", theme.bar);
    let names: Vec<String> = documents.iter().map(Document::name).collect();
    let labels: Vec<String> = documents
        .iter()
        .zip(&names)
        .map(|(document, name)| {
            let mark = if document.modified() { "*" } else { "" };
            let shared = names.iter().filter(|n| *n == name).count() > 1;
            let folder = document.path.as_ref().and_then(|p| p.parent()?.file_name());
            match folder {
                Some(folder) if shared => {
                    let folder = printable(&folder.to_string_lossy());
                    format!(" {folder}/{name}{mark} ")
                }
                _ => format!(" {name}{mark} "),
            }
        })
        .collect();
    // Leave out tabs on the left until the current one fits.
    let width = usize::from(area.width);
    let mut first = 0;
    while first < current
        && labels[first..=current]
            .iter()
            .map(|l| l.width())
            .sum::<usize>()
            > width
    {
        first += 1;
    }
    let mut places = Vec::new();
    let mut x = area.x;
    for (index, label) in labels.iter().enumerate().skip(first) {
        let left = usize::from(area.right() - x);
        if left == 0 {
            break;
        }
        let style = if index == current {
            // Undo the bar's colours first.
            Style::reset().patch(theme.current_tab)
        } else {
            theme.bar
        };
        let (end, _) = screen.set_stringn(x, area.y, label, left, style);
        places.push((x..end, index));
        x = end;
    }
    Tabs {
        row: area.y,
        places,
    }
}

fn draw_prompt(
    screen: &mut Screen,
    text: Rect,
    bottom: Rect,
    prompt: &mut Prompt,
    notice: &str,
    theme: &Theme,
) -> Option<(u16, u16)> {
    let above = |rows: usize| {
        let height = text.height.min(LIST).min(rows as u16);
        Rect {
            y: text.bottom() - height,
            height,
            ..text
        }
    };
    let blank = |screen: &mut Screen, area: Rect| {
        for y in area.top()..area.bottom() {
            fill(
                screen,
                Rect {
                    y,
                    height: 1,
                    ..area
                },
                "",
                theme.bar,
            );
        }
    };
    let field = match prompt {
        Prompt::Choice { question, options } => {
            let options: Vec<_> = options
                .iter()
                .map(|(key, label, _)| format!("[{key}] {label}"))
                .collect();
            let options = format!("{}  [Esc] Cancel", options.join("  "));
            // Use two rows if they do not fit in one.
            let together = format!(" {question}  {options}");
            if together.width() > usize::from(bottom.width) && text.height > 0 {
                fill(screen, above(1), &format!(" {question}"), theme.bar);
                fill(screen, bottom, &format!(" {options}"), theme.bar);
            } else {
                fill(screen, bottom, &together, theme.bar);
            }
            return None;
        }
        Prompt::Line(field) => field,
        Prompt::Open(path) | Prompt::SaveAs(_, path) => {
            let area = above(path.names.len());
            blank(screen, area);
            let more = path.names.len().saturating_sub(area.height.into());
            for (name, y) in path.names.iter().zip(area.top()..area.bottom()) {
                let mut row = format!(" {}", printable(name));
                if more > 0 && y + 1 == area.bottom() {
                    row = format!(" and {} more", more + 1);
                }
                fill(
                    screen,
                    Rect {
                        y,
                        height: 1,
                        ..area
                    },
                    &row,
                    theme.bar,
                );
            }
            &mut path.field
        }
        Prompt::List(list) => {
            let items = list.matching();
            let chosen = list.chosen();
            let area = above(items.len().max(1));
            blank(screen, area);
            if items.is_empty() {
                fill(screen, area, " nothing matches", theme.bar);
            }
            let skip = (chosen + 1).saturating_sub(area.height.into());
            let rows = items.iter().enumerate().skip(skip);
            for ((index, item), y) in rows.zip(area.top()..area.bottom()) {
                let style = if index == chosen {
                    Style::reset().patch(theme.chosen)
                } else {
                    theme.bar
                };
                // The mark shows the choice without colours.
                let mark = if index == chosen { '>' } else { ' ' };
                let row = Rect {
                    y,
                    height: 1,
                    ..area
                };
                fill(screen, row, &format!("{mark}{}", item.title), style);
                let width = item.note.width() as u16 + 1;
                if width > 1 && width + item.title.width() as u16 + 3 < area.width {
                    screen.set_string(area.right() - width, y, &item.note, style);
                }
            }
            &mut list.field
        }
    };
    let cursor = field.draw(screen, bottom, theme);
    if !notice.is_empty() {
        // Messages go at the end, where they cover the least.
        let width = (notice.width() as u16 + 2).min(bottom.width / 2);
        let area = Rect {
            x: bottom.right() - width,
            width,
            ..bottom
        };
        fill(screen, area, &format!(" {notice}"), theme.bar);
    }
    cursor
}
