use std::ops::Range;

use glyphed_core::Buffer;
use glyphed_syntax::{Highlights, Kind};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const TAB: usize = 4;
/// Beyond this, a line is scrolled by characters without measuring it all.
const LONG_LINE: usize = 10_000;

/// Which part of the text is on screen.
#[derive(Default)]
pub struct View {
    pub top: usize,
    /// Characters skipped at the start of every line.
    pub left: usize,
    text: Rect,
}

impl View {
    pub fn height(&self) -> usize {
        self.text.height.max(1).into()
    }

    /// Lays the screen out, then scrolls so that the cursor is visible.
    pub fn follow(&mut self, buffer: &Buffer, area: Rect, follow: bool) {
        let digits = buffer.rope().len_lines().to_string().len() as u16;
        let gutter = (digits + 2).min(area.width);
        self.text = Rect {
            x: area.x + gutter,
            width: area.width - gutter,
            height: area.height.saturating_sub(1),
            ..area
        };
        if !follow {
            return;
        }
        let rope = buffer.rope();
        let head = buffer.primary().head;
        let line = rope.char_to_line(head);
        self.top = self.top.clamp(line.saturating_sub(self.height() - 1), line);
        let column = head - rope.line_to_char(line);
        if column < self.left {
            self.left = column;
        }
        let start = rope.line_to_char(line);
        // A character is at most two columns wide, except a tab.
        let width = usize::from(self.text.width).max(1);
        while self.left < column {
            let from = self.left.max(column.saturating_sub(width));
            let text = rope.slice(start + from..head).to_string();
            if from == self.left && columns(&text) < width {
                break;
            }
            self.left = (from + (column - from).div_ceil(4)).min(column);
        }
    }

    pub fn scroll(&mut self, buffer: &Buffer, lines: isize) {
        let last = buffer.rope().len_lines() - 1;
        self.top = self.top.saturating_add_signed(lines).min(last);
    }

    /// The bytes on screen, which are all that need colours.
    pub fn visible_bytes(&self, buffer: &Buffer) -> Range<usize> {
        let rope = buffer.rope();
        let first = self.top.min(rope.len_lines() - 1);
        let last = (first + self.height() - 1).min(rope.len_lines() - 1);
        if first == last || rope.line(first).len_chars() > LONG_LINE {
            let start = (rope.line_to_char(first) + self.left).min(rope.len_chars());
            let end = (start + 2 * usize::from(self.text.width)).min(rope.len_chars());
            let end = if first == last {
                end
            } else {
                end.max(rope.line_to_char(last))
            };
            return rope.char_to_byte(start)..rope.char_to_byte(end);
        }
        rope.line_to_byte(first)..rope.line_to_byte(last + 1)
    }

    /// The text position under a place on the screen.
    pub fn position(&self, buffer: &Buffer, x: u16, y: u16) -> usize {
        let rope = buffer.rope();
        let row = usize::from(y.saturating_sub(self.text.y)).min(self.height() - 1);
        let line = (self.top + row).min(rope.len_lines() - 1);
        let end = buffer.line_end(line);
        let start = (rope.line_to_char(line) + self.left).min(end);
        let limit = (start + 4 * usize::from(self.text.width)).min(end);
        let text = rope.slice(start..limit).to_string();
        let (mut column, mut position) = (0, start);
        let target = usize::from(x.saturating_sub(self.text.x));
        for g in text.graphemes(true) {
            column += shown(g, column).width();
            if column > target {
                break;
            }
            position += g.chars().count();
        }
        position
    }

    pub fn draw(&self, frame: &mut Frame, buffer: &Buffer, colours: &Highlights, status: &str) {
        let rope = buffer.rope();
        let area = frame.area();
        let screen = frame.buffer_mut();
        let current = rope.char_to_line(buffer.primary().head);
        let mut cursor = None;
        for row in 0..self.text.height {
            let line = self.top + usize::from(row);
            if line >= rope.len_lines() {
                break;
            }
            let y = self.text.y + row;
            let gutter = usize::from(self.text.x - area.x);
            let number = format!("{:>w$} ", line + 1, w = gutter.saturating_sub(1));
            let style = if line == current {
                Style::new().bold()
            } else {
                Style::new().dark_gray()
            };
            screen.set_stringn(area.x, y, number, gutter, style);
            if line == current {
                screen.set_style(self.text_row(y), Style::new().bg(Color::Indexed(236)));
            }

            let end = buffer.line_end(line);
            let start = (rope.line_to_char(line) + self.left).min(end);
            // Combining marks take no columns, so read more than fits.
            let limit = (start + 4 * usize::from(self.text.width) + 8).min(end);
            let text = rope.slice(start..limit).to_string();
            let mut styles = self.styles(colours, rope.char_to_byte(start), text.len());
            for (s, style) in self.selected(buffer, start, limit) {
                let from = rope.char_to_byte(s.start) - rope.char_to_byte(start);
                let to = rope.char_to_byte(s.end) - rope.char_to_byte(start);
                for cell in &mut styles[from..to] {
                    *cell = cell.patch(style);
                }
            }

            let width = usize::from(self.text.width);
            let (mut column, mut position) = (0, start);
            let mut stops = Vec::new();
            for (byte, g) in text.grapheme_indices(true) {
                if column >= width {
                    break;
                }
                stops.push((position, column));
                let symbol = shown(g, column);
                let x = self.text.x + column as u16;
                screen.set_stringn(x, y, &symbol, width - column, styles[byte]);
                column += symbol.width();
                position += g.chars().count();
            }
            if position == end && column < width {
                stops.push((position, column));
            }
            // Mark cursors last, so that text does not cover them.
            for s in buffer.selections() {
                let Ok(stop) = stops.binary_search_by_key(&s.head, |stop| stop.0) else {
                    continue;
                };
                let at = (self.text.x + stops[stop].1 as u16, y);
                if *s == buffer.primary() {
                    cursor = Some(at);
                } else if let Some(cell) = screen.cell_mut(at) {
                    cell.modifier.insert(Modifier::REVERSED);
                }
            }
        }
        let y = area.bottom().saturating_sub(1);
        let status = format!("{status:<w$}", w = usize::from(area.width));
        let style = Style::new().add_modifier(Modifier::REVERSED);
        screen.set_stringn(area.x, y, status, area.width.into(), style);
        if let Some(at) = cursor {
            frame.set_cursor_position(at);
        }
    }

    fn text_row(&self, y: u16) -> Rect {
        Rect {
            y,
            height: 1,
            ..self.text
        }
    }

    /// The style of each byte of a line's visible text.
    fn styles(&self, colours: &Highlights, start: usize, len: usize) -> Vec<Style> {
        let mut styles = vec![Style::new(); len];
        for (span, kind) in &colours.spans {
            let from = span.start.saturating_sub(start).min(len);
            let to = span.end.saturating_sub(start).min(len);
            if from < to {
                styles[from..to].fill(style(*kind));
            }
        }
        styles
    }

    fn selected(
        &self,
        buffer: &Buffer,
        start: usize,
        end: usize,
    ) -> impl Iterator<Item = (Range<usize>, Style)> {
        let clip = move |r: Range<usize>| r.start.clamp(start, end)..r.end.clamp(start, end);
        let selected = Style::new().bg(Color::Indexed(24));
        let ranges = buffer.selections().iter().map(move |s| clip(s.range()));
        ranges.filter(|r| !r.is_empty()).map(move |r| (r, selected))
    }
}

fn style(kind: Kind) -> Style {
    let style = Style::new();
    match kind {
        Kind::Comment => style.dark_gray().italic(),
        Kind::Constant => style.light_magenta(),
        Kind::Emphasis => style.italic(),
        Kind::Function => style.light_blue(),
        Kind::Heading => style.light_blue().bold(),
        Kind::Keyword => style.magenta(),
        Kind::Link => style.light_blue().underlined(),
        Kind::Property => style.cyan(),
        Kind::String => style.green(),
        Kind::Strong => style.bold(),
        Kind::Type => style.yellow(),
    }
}

/// How one character appears. Never contains a control character.
pub fn shown(grapheme: &str, column: usize) -> String {
    if grapheme == "\t" {
        return " ".repeat(TAB - column % TAB);
    }
    if grapheme.width() > 0 && !grapheme.contains(char::is_control) {
        return grapheme.to_owned();
    }
    grapheme
        .chars()
        .map(|c| match c {
            '\0'..='\x1f' => char::from_u32(0x2400 + c as u32).unwrap_or('·'),
            '\x7f' => '␡',
            // Other controls, and marks with nothing to attach to.
            _ => '·',
        })
        .collect()
}

fn columns(text: &str) -> usize {
    text.graphemes(true).fold(0, |c, g| c + shown(g, c).width())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glyphed_core::{Motion, Rope, Selection};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn draw(buffer: &Buffer, view: &mut View) -> Terminal<TestBackend> {
        let mut terminal = Terminal::new(TestBackend::new(24, 4)).unwrap();
        view.follow(buffer, Rect::new(0, 0, 24, 4), true);
        terminal
            .draw(|f| view.draw(f, buffer, &Highlights::default(), "status"))
            .unwrap();
        terminal
    }

    #[test]
    fn shows_controls_tabs_and_wide_characters() {
        let buffer = Buffer::new(Rope::from_str("a\x1b[31mb\tc\u{85}\n日本 👩‍👩‍👧x\r\n"));
        let terminal = draw(&buffer, &mut View::default());
        let rows: Vec<String> = text(&terminal);
        assert_eq!(rows[0].trim_end(), " 1 a␛[31mb c·");
        assert!(rows[1].starts_with(" 2 日 本  👩‍👩‍👧 x"), "{:?}", rows[1]);
        assert_eq!(rows[3].trim_end(), "status");
    }

    fn text(terminal: &Terminal<TestBackend>) -> Vec<String> {
        let buffer = terminal.backend().buffer();
        let row = |y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect()
        };
        (0..buffer.area.height).map(row).collect()
    }

    #[test]
    fn cursor_stays_visible_and_clicks_find_it() {
        let long = "日本\tabc".repeat(5_000);
        let mut buffer = Buffer::new(Rope::from_str(&format!("{long}\nshort\n{long}")));
        let mut view = View::default();
        for motion in [
            Motion::LineEnd,
            Motion::Left,
            Motion::LineStart,
            Motion::Right,
            Motion::Down(2),
            Motion::LineEnd,
            Motion::WordLeft,
            Motion::Up(1),
            Motion::FileEnd,
        ] {
            buffer.move_all(motion, false);
            let mut terminal = draw(&buffer, &mut view);
            let at = terminal.get_cursor_position().unwrap();
            assert!(at.x >= 3 && at.y < 3, "{motion:?} {at:?}");
            assert_eq!(view.position(&buffer, at.x, at.y), buffer.primary().head);
        }
    }

    #[test]
    fn other_cursors_are_marked() {
        let mut buffer = Buffer::new(Rope::from_str("ab\ncd"));
        buffer.set_selections(vec![Selection::at(1), Selection::at(4)]);
        let terminal = draw(&buffer, &mut View::default());
        let cell = &terminal.backend().buffer()[(4, 0)];
        assert!(cell.modifier.contains(Modifier::REVERSED));
    }
}
