//! Lays out a Markdown page in rows, on a thread of its own.

mod select;

use std::iter;
use std::ops::Range;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use ratatui::buffer::Buffer as Screen;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
use yoke_core::Rope;
use yoke_syntax::Kind;
use yoke_syntax::markdown::{Align, Block, BlockKind, Item, Page, Span, Text, parse};

pub use self::select::Place;
use crate::Theme;
use crate::view::{shown, shown_at};

/// Indentation stops when it would leave less room than this.
const NARROWEST: usize = 10;

/// How a tab looks in Markdown, except in code.
const TAB: &str = "␉";

pub struct PageRequest {
    pub version: u64,
    pub rope: Rope,
    pub width: u16,
    /// How wide a tab looks.
    pub tab: usize,
    pub theme: Theme,
}

/// A page laid out for one width.
#[derive(Debug, Default)]
pub struct Sheet {
    /// The version of the text that it shows.
    pub version: u64,
    pub width: u16,
    pub(crate) rows: Vec<Row>,
    /// The addresses that links go to.
    pub links: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Row {
    /// The line of the source that it comes from.
    pub line: usize,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub text: String,
    style: Style,
    pub link: Option<usize>,
    /// Not part of the text, such as the bar beside a quote.
    drawn: bool,
    /// The text is how one tab looks.
    tab: bool,
    /// At the end of a row that was only broken to fit: the spaces that were
    /// left out there.
    glue: Option<String>,
}

/// Starts a thread that lays out the latest request. It ends when the sender
/// is dropped.
pub fn start_preview(respond: impl Fn(Sheet) + Send + 'static) -> Sender<PageRequest> {
    let (sender, requests) = channel::<PageRequest>();
    thread::spawn(move || {
        let mut parsed: Option<(u64, Page)> = None;
        while let Ok(first) = requests.recv() {
            // Typing may have made several. Only the last one matters.
            let request = requests.try_iter().last().unwrap_or(first);
            if parsed.as_ref().is_none_or(|(v, _)| *v != request.version) {
                parsed = Some((request.version, parse(&request.rope.to_string())));
            }
            if let Some((version, page)) = &parsed {
                let look = Look {
                    tab: request.tab,
                    theme: &request.theme,
                };
                respond(Sheet::new(page, *version, request.width, look));
            }
        }
    });
    sender
}

/// What the settings say about how a page looks.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub tab: usize,
    pub theme: &'a Theme,
}

impl Sheet {
    pub fn new(page: &Page, version: u64, width: u16, look: Look) -> Self {
        Self {
            version,
            width,
            rows: blocks(&page.blocks, width.into(), true, look),
            links: page.links.clone(),
        }
    }

    pub fn height(&self) -> usize {
        self.rows.len()
    }

    /// The first row of the block that a line of the source is in.
    pub fn row_of(&self, line: usize) -> usize {
        let after = self.rows.partition_point(|row| row.line <= line);
        let Some(last) = after.checked_sub(1) else {
            return 0;
        };
        let start = self.rows[last].line;
        self.rows.partition_point(|row| row.line < start)
    }

    /// The rows of the block that a row is in.
    fn block(&self, row: usize) -> Option<Range<usize>> {
        let line = self.rows.get(row)?.line;
        let start = self.rows.partition_point(|row| row.line < line);
        Some(start..self.rows.partition_point(|row| row.line <= line))
    }

    /// The row that shows what a row of another sheet of the same text does,
    /// or what is near it.
    pub fn same_place(&self, other: &Self, row: usize) -> usize {
        let Some(old) = other.block(row) else {
            return row;
        };
        let start = self.row_of(other.rows[row].line);
        let rows = self.block(start).map_or(0, |block| block.len());
        // Rounded, so that many small changes do not add up to one side.
        start + ((row - old.start) * rows + old.len() / 2) / old.len()
    }

    /// The first row that shows a link.
    pub fn row_of_link(&self, link: usize) -> Option<usize> {
        let shows = |row: &Row| row.pieces.iter().any(|p| p.link == Some(link));
        self.rows.iter().position(shows)
    }

    /// The next link to choose, which starts in the rows on screen if none
    /// there is chosen.
    pub fn next_link(
        &self,
        chosen: Option<usize>,
        back: bool,
        top: usize,
        height: usize,
    ) -> Option<usize> {
        let end = (top + height).min(self.rows.len());
        let links = |rows: &[Row]| -> Vec<usize> {
            let pieces = rows.iter().flat_map(|row| &row.pieces);
            pieces.filter_map(|piece| piece.link).collect()
        };
        let all = |rows: &[Row]| -> Option<usize> {
            let links = links(rows);
            if back {
                links.last().copied()
            } else {
                links.first().copied()
            }
        };
        let visible = self.rows.get(top..end).unwrap_or_default();
        if let Some(chosen) = chosen.filter(|c| links(visible).contains(c)) {
            let mut every = links(&self.rows);
            every.dedup();
            let at = every.iter().position(|link| *link == chosen)?;
            let next = if back { at.checked_sub(1)? } else { at + 1 };
            return every.get(next).copied();
        }
        let rest = if back {
            &self.rows[..end]
        } else {
            self.rows.get(top..).unwrap_or_default()
        };
        all(rest)
    }

    pub fn link_at(&self, row: usize, column: usize) -> Option<usize> {
        let mut end = 0;
        let piece = self.rows.get(row)?.pieces.iter().find(|piece| {
            end += piece.text.width();
            column < end
        });
        piece?.link
    }

    pub fn draw(
        &self,
        screen: &mut Screen,
        area: Rect,
        top: usize,
        chosen: Option<usize>,
        theme: &Theme,
    ) {
        let blank = " ".repeat(area.width.into());
        let mut rows = self.rows.iter().skip(top);
        for y in area.top()..area.bottom() {
            screen.set_string(area.x, y, &blank, theme.text);
            let mut x = area.x;
            for piece in rows.next().iter().flat_map(|row| &row.pieces) {
                let style = if piece.link.is_some() && piece.link == chosen {
                    piece.style.patch(theme.chosen)
                } else {
                    piece.style
                };
                let left = usize::from(area.right() - x);
                (x, _) = screen.set_stringn(x, y, &piece.text, left, style);
            }
        }
    }
}

fn piece(text: impl Into<String>, style: Style) -> Piece {
    Piece {
        text: text.into(),
        style,
        link: None,
        drawn: false,
        tab: false,
        glue: None,
    }
}

pub(crate) fn drawn(text: impl Into<String>, style: Style) -> Piece {
    Piece {
        drawn: true,
        ..piece(text, style)
    }
}

fn blocks(all: &[Block], width: usize, spaced: bool, look: Look) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for (i, block) in all.iter().enumerate() {
        let list = matches!(block.kind, BlockKind::List { .. });
        if let Some(last) = rows.last()
            && i > 0
            && (spaced || !list)
        {
            let line = last.line;
            rows.push(Row {
                line,
                pieces: Vec::new(),
            });
        }
        rows.append(&mut block_rows(block, width, look));
    }
    rows
}

fn block_rows(block: &Block, width: usize, look: Look) -> Vec<Row> {
    let theme = look.theme;
    let line = block.line;
    let row = |pieces| Row { line, pieces };
    match &block.kind {
        BlockKind::Heading(level, text) => {
            let pieces = wrap(text, width, heading(*level, theme), theme, TAB);
            pieces.into_iter().map(row).collect()
        }
        BlockKind::Paragraph(text) => {
            let pieces = wrap(text, width, theme.text, theme, TAB);
            pieces.into_iter().map(row).collect()
        }
        BlockKind::Quote(inside) => {
            let bar = drawn("│ ", theme.dim);
            let mut rows = indented(width, 2, |width| blocks(inside, width, true, look));
            if has_room(width, 2) {
                for row in &mut rows {
                    row.pieces.insert(0, bar.clone());
                }
            }
            rows
        }
        BlockKind::List { start, items } => list(*start, items, line, width, look),
        BlockKind::Code(code) => code_rows(code, line, width, look),
        BlockKind::Table { columns, rows } => table(columns, rows, width, theme)
            .into_iter()
            .map(row)
            .collect(),
        BlockKind::Rule => vec![row(vec![piece("─".repeat(width), theme.dim)])],
        BlockKind::Placeholder(label) => {
            let text = vec![Span {
                text: label.clone(),
                look: Default::default(),
            }];
            let pieces = wrap(&text, width, theme.dim, theme, TAB);
            pieces.into_iter().map(row).collect()
        }
    }
}

/// Whether a margin leaves enough. If not, it must not be drawn either.
pub(crate) fn has_room(width: usize, margin: usize) -> bool {
    width >= NARROWEST + margin
}

/// Lays out in the width left after a margin, or in all of it if that is tiny.
fn indented(width: usize, margin: usize, rows: impl Fn(usize) -> Vec<Row>) -> Vec<Row> {
    if has_room(width, margin) {
        rows(width - margin)
    } else {
        rows(width)
    }
}

fn list(start: Option<u64>, items: &[Item], line: usize, width: usize, look: Look) -> Vec<Row> {
    let theme = look.theme;
    let mut all = Vec::new();
    // Numbers line up on the right.
    let last = start.map(|n| n.saturating_add(items.len().saturating_sub(1) as u64));
    let digits = last.map_or(0, |n| n.to_string().len());
    for (i, item) in items.iter().enumerate() {
        let mut mark = match (start, item.task) {
            (Some(n), _) => format!("{:>digits$}. ", n.saturating_add(i as u64)),
            (None, None) => "• ".into(),
            (None, Some(_)) => String::new(),
        };
        mark += match item.task {
            Some(true) => "[x] ",
            Some(false) => "[ ] ",
            None => "",
        };
        let margin = mark.width();
        let mut rows = indented(width, margin, |w| blocks(&item.blocks, w, false, look));
        if rows.is_empty() {
            let line = all.last().map_or(line, |row: &Row| row.line);
            rows.push(Row {
                line,
                pieces: Vec::new(),
            });
        }
        let fits = has_room(width, margin);
        let mut goes_on = false;
        for (i, row) in rows.iter_mut().enumerate() {
            let continues = std::mem::replace(&mut goes_on, row.glue().is_some());
            if i == 0 {
                row.pieces.insert(0, piece(mark.clone(), theme.text));
            } else if fits && !row.pieces.is_empty() {
                let mut margin = piece(" ".repeat(margin), theme.text);
                margin.drawn = continues;
                row.pieces.insert(0, margin);
            }
        }
        all.append(&mut rows);
    }
    all
}

fn code_rows(code: &str, line: usize, width: usize, look: Look) -> Vec<Row> {
    let mut rows = Vec::new();
    for (i, text) in code.lines().enumerate() {
        let style = look.theme.code;
        let mut row = Vec::new();
        let mut used = 0;
        let mut push = |row: &mut Vec<Cell>, used: &mut usize, goes_on: bool| {
            let mut pieces = join(std::mem::take(row));
            if let Some(last) = pieces.last_mut() {
                last.glue = goes_on.then(String::new);
            }
            let rest = iter::repeat_n(' ', width.saturating_sub(*used));
            pieces.push(drawn(rest.collect::<String>(), style));
            rows.push(Row {
                line: line + 1 + i,
                pieces,
            });
            *used = 0;
        };
        for grapheme in text.graphemes(true) {
            let text = shown_at(grapheme, used, look.tab);
            let columns = text.width();
            if used > 0 && used + columns > width {
                push(&mut row, &mut used, true);
            }
            used += columns;
            row.push(Cell {
                text,
                columns,
                style,
                link: None,
                tab: grapheme == "\t",
            });
        }
        push(&mut row, &mut used, false);
    }
    rows
}

fn heading(level: u8, theme: &Theme) -> Style {
    let colour = theme.text.patch(theme.kind(Kind::Heading));
    match level {
        1 => colour.add_modifier(Modifier::UNDERLINED),
        2 => colour,
        3 => colour.remove_modifier(Modifier::BOLD),
        4 => theme
            .text
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        5 => theme.text.add_modifier(Modifier::BOLD),
        _ => theme.text.add_modifier(Modifier::UNDERLINED),
    }
}

fn span_style(span: &Span, base: Style, theme: &Theme) -> Style {
    let look = span.look;
    let mut style = base;
    if look.italic {
        style = style.patch(theme.kind(Kind::Emphasis));
    }
    if look.bold {
        style = style.patch(theme.kind(Kind::Strong));
    }
    if look.struck {
        style = style.patch(theme.dim).add_modifier(Modifier::CROSSED_OUT);
    }
    if look.code {
        style = style.patch(theme.code);
    }
    if look.placeholder {
        style = style.patch(theme.dim);
    }
    if look.link.is_some() {
        style = style.patch(theme.kind(Kind::Link));
    }
    style
}

/// One character of a row that is being filled.
struct Cell {
    text: String,
    columns: usize,
    style: Style,
    link: Option<usize>,
    tab: bool,
}

impl Cell {
    /// Rows are broken here. It is left out there, unless it is a symbol.
    fn is_space(&self) -> bool {
        self.text.starts_with(' ')
    }

    /// What is copied.
    fn written(&self) -> &str {
        if self.tab { "\t" } else { &self.text }
    }
}

/// Breaks text into rows, between words where possible. The last argument is
/// how a tab looks.
pub(crate) fn wrap(
    text: &Text,
    width: usize,
    base: Style,
    theme: &Theme,
    tab: &str,
) -> Vec<Vec<Piece>> {
    let width = width.max(1);
    let mut rows: Vec<Vec<Piece>> = Vec::new();
    let mut row: Vec<Cell> = Vec::new();
    let mut used = 0;
    // Whether the row continues the one before.
    let mut continues = false;
    for span in text {
        let style = span_style(span, base, theme);
        if span.text == "\n" {
            rows.push(join(std::mem::take(&mut row)));
            (used, continues) = (0, false);
            continue;
        }
        for grapheme in span.text.graphemes(true) {
            let is_tab = grapheme == "\t";
            let text = if is_tab { tab.into() } else { shown(grapheme) };
            let cell = Cell {
                columns: text.width(),
                text,
                style,
                link: span.look.link,
                tab: is_tab,
            };
            let space = cell.is_space();
            if space && row.is_empty() && continues {
                glue(&mut rows, cell.written());
                continue;
            }
            if used + cell.columns > width && !row.is_empty() {
                continues = true;
                let word = row.iter().rposition(Cell::is_space);
                let rest = match word {
                    _ if space => Vec::new(),
                    Some(at) => row.split_off(at + 1),
                    None => Vec::new(),
                };
                let written = row.iter().rposition(|cell| !cell.is_space());
                let spaces = row.split_off(written.map_or(0, |at| at + 1));
                if !row.is_empty() {
                    rows.push(join(row));
                }
                glue(&mut rows, "");
                for space in &spaces {
                    glue(&mut rows, space.written());
                }
                row = rest;
                used = row.iter().map(|cell| cell.columns).sum();
                if space {
                    glue(&mut rows, cell.written());
                    continue;
                }
            }
            used += cell.columns;
            row.push(cell);
        }
    }
    if !row.is_empty() {
        rows.push(join(row));
    } else if continues && let Some(last) = rows.last_mut().and_then(|row| row.last_mut()) {
        // Only spaces were left.
        last.glue = None;
    }
    rows
}

/// Notes that the last row goes on in the next, after a space, a tab or
/// nothing.
fn glue(rows: &mut [Vec<Piece>], space: &str) {
    if let Some(last) = rows.last_mut().and_then(|row| row.last_mut()) {
        last.glue.get_or_insert_default().push_str(space);
    }
}

fn join(cells: Vec<Cell>) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    for cell in cells {
        match pieces.last_mut() {
            Some(last)
                if last.style == cell.style
                    && last.link == cell.link
                    && !(last.tab || cell.tab) =>
            {
                last.text += &cell.text;
            }
            _ => pieces.push(Piece {
                link: cell.link,
                tab: cell.tab,
                ..piece(cell.text, cell.style)
            }),
        }
    }
    pieces
}

fn columns_of(row: &[Piece]) -> usize {
    row.iter().map(|piece| piece.text.width()).sum()
}

fn table(columns: &[Align], rows: &[Vec<Text>], width: usize, theme: &Theme) -> Vec<Vec<Piece>> {
    let head = theme.text.add_modifier(Modifier::BOLD);
    let style = |row: usize| if row == 0 { head } else { theme.text };
    let count = columns.len();
    let room = width.saturating_sub(3 * count + 1);
    if room < 3 * count {
        // Too many columns to stand beside each other.
        let mut all = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            if i > 0 {
                all.push(vec![piece("─".repeat(width), theme.dim)]);
            }
            for cell in row {
                all.append(&mut wrap(cell, width, style(i), theme, TAB));
            }
        }
        return all;
    }

    let mut widths = vec![1; count];
    for (i, row) in rows.iter().enumerate() {
        for (cell, widest) in row.iter().zip(&mut widths) {
            let lines = wrap(cell, usize::MAX, style(i), theme, TAB);
            let longest = lines.iter().map(|line| columns_of(line)).max();
            *widest = longest.unwrap_or(0).max(*widest);
        }
    }
    fit(&mut widths, room);

    let border = |left: &str, middle: &str, right: &str| {
        let lines: Vec<_> = widths.iter().map(|w| "─".repeat(w + 2)).collect();
        vec![piece(
            format!("{left}{}{right}", lines.join(middle)),
            theme.dim,
        )]
    };
    let laid_out: Vec<Vec<_>> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let cells = row.iter().zip(&widths);
            cells
                .map(|(c, w)| wrap(c, *w, style(i), theme, TAB))
                .collect()
        })
        .collect();
    let height = |row: &Vec<Vec<Vec<Piece>>>| row.iter().map(Vec::len).max().unwrap_or(0).max(1);
    // Lines between all rows, if it would not be clear where one ends.
    let separate = laid_out.iter().skip(1).any(|row| height(row) > 1);
    let mut all = vec![border("┌", "┬", "┐")];
    for (i, mut row) in laid_out.into_iter().enumerate() {
        if i == 1 || (i > 1 && separate) {
            all.push(border("├", "┼", "┤"));
        }
        for y in 0..height(&row) {
            let mut line = vec![piece("│", theme.dim)];
            for (column, width) in widths.iter().enumerate() {
                let cell = row.get_mut(column).and_then(|cell| cell.get_mut(y));
                let mut cell = cell.map(std::mem::take).unwrap_or_default();
                let space = width.saturating_sub(columns_of(&cell));
                let before = match columns[column] {
                    Align::Left => 0,
                    Align::Centre => space / 2,
                    Align::Right => space,
                };
                line.push(piece(" ".repeat(before + 1), theme.text));
                line.append(&mut cell);
                line.push(piece(" ".repeat(space - before + 1), theme.text));
                line.push(piece("│", theme.dim));
            }
            all.push(line);
        }
    }
    all.push(border("└", "┴", "┘"));
    all
}

/// Narrows the widest columns until all of them fit.
fn fit(widths: &mut [usize], room: usize) {
    if widths.iter().sum::<usize>() <= room {
        return;
    }
    let mut sorted = widths.to_vec();
    sorted.sort_unstable();
    let mut left = room;
    let mut most = 1;
    for (i, width) in sorted.iter().enumerate() {
        most = left / (sorted.len() - i);
        if *width > most {
            break;
        }
        left -= width;
    }
    for width in widths {
        *width = (*width).min(most.max(1));
    }
}

#[cfg(test)]
mod tests;
