//! Selecting text in the rows of a page.

use ratatui::buffer::Buffer as Screen;
use ratatui::layout::Rect;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
use yoke_core::Motion;

use super::{Row, Sheet};
use crate::Theme;

/// A place between two characters. The later one is greater.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub row: usize,
    pub column: usize,
}

/// A character of a row.
struct Cell<'a> {
    column: usize,
    columns: usize,
    text: &'a str,
}

impl Row {
    /// What was written, without what is only drawn around it.
    fn cells(&self) -> impl Iterator<Item = Cell<'_>> {
        let mut end = 0;
        self.pieces.iter().flat_map(move |piece| {
            let mut column = end;
            let width = piece.text.width();
            end += width;
            // A tab is one character, however wide it is.
            let tab = piece.tab.then_some(Cell {
                column,
                columns: width,
                text: "\t",
            });
            let others = if piece.tab { "" } else { &piece.text };
            let others = others.graphemes(true).map(move |text| {
                let cell = Cell {
                    column,
                    columns: text.width(),
                    text,
                };
                column += cell.columns;
                cell
            });
            tab.into_iter().chain(others).filter(|_| !piece.drawn)
        })
    }

    fn start(&self) -> usize {
        self.cells().next().map_or(0, |cell| cell.column)
    }

    fn end(&self) -> usize {
        self.cells().last().map_or(0, |c| c.column + c.columns)
    }

    /// What was between this row and the next, if that goes on with the same
    /// line.
    pub(super) fn glue(&self) -> Option<&str> {
        let last = self.pieces.iter().rev().find(|piece| !piece.drawn);
        last?.glue.as_deref()
    }
}

impl Sheet {
    /// The place that is nearest, if there is no such row or column.
    pub fn place(&self, row: usize, column: usize) -> Place {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return Place::default();
        };
        if row > last {
            return self.end();
        }
        let cells = self.rows[row].cells();
        let under = cells
            .take_while(|cell| cell.column <= column)
            .find(|cell| column < cell.column + cell.columns);
        let ends = (self.rows[row].start(), self.rows[row].end());
        let column = under.map_or(column.clamp(ends.0, ends.1), |cell| cell.column);
        Place { row, column }
    }

    pub fn end(&self) -> Place {
        let row = self.rows.len().saturating_sub(1);
        let column = self.rows.last().map_or(0, Row::end);
        Place { row, column }
    }

    /// The text between two places. Lines that were only broken to fit are
    /// whole again.
    pub fn text(&self, from: Place, to: Place) -> String {
        let mut text = String::new();
        for (i, row) in self.rows.iter().enumerate().take(to.row + 1).skip(from.row) {
            for cell in row.cells() {
                let place = Place {
                    row: i,
                    column: cell.column,
                };
                if (from..to).contains(&place) {
                    text += cell.text;
                }
            }
            if i < to.row {
                text += row.glue().unwrap_or("\n");
            }
        }
        text
    }

    /// Whether some rows look the same in another sheet.
    pub fn same_rows(&self, other: &Self, from: usize, to: usize) -> bool {
        let text = |sheet: &Self| -> Option<Vec<String>> {
            let row = |row: &Row| row.pieces.iter().map(|p| p.text.as_str()).collect();
            Some(sheet.rows.get(from..=to)?.iter().map(row).collect())
        };
        text(self).is_some_and(|rows| text(other) == Some(rows))
    }

    pub fn step(&self, from: Place, motion: Motion) -> Place {
        let Some(row) = self.rows.get(from.row) else {
            return self.end();
        };
        match motion {
            Motion::Left => self.left(from).unwrap_or(from),
            Motion::Right => self.right(from).unwrap_or(from),
            Motion::WordLeft => self.word(from, Self::left, |sheet, _, to| sheet.is_word(to)),
            Motion::WordRight => self.word(from, Self::right, |sheet, at, _| sheet.is_word(at)),
            Motion::LineStart => Place {
                column: row.start(),
                ..from
            },
            Motion::LineEnd => Place {
                column: row.end(),
                ..from
            },
            Motion::FileStart => self.place(0, 0),
            Motion::FileEnd => self.end(),
        }
    }

    fn left(&self, from: Place) -> Option<Place> {
        let before = self.rows[from.row].cells();
        let before = before.take_while(|cell| cell.column < from.column).last();
        if let Some(cell) = before {
            let column = cell.column;
            return Some(Place { column, ..from });
        }
        let row = from.row.checked_sub(1)?;
        let column = self.rows[row].end();
        Some(Place { row, column })
    }

    fn right(&self, from: Place) -> Option<Place> {
        let cell = self.rows[from.row]
            .cells()
            .find(|cell| cell.column >= from.column);
        if let Some(cell) = cell {
            let column = cell.column + cell.columns;
            return Some(Place { column, ..from });
        }
        let row = from.row + 1;
        let column = self.rows.get(row)?.start();
        Some(Place { row, column })
    }

    /// Goes on to the next word, and to its other end.
    fn word(
        &self,
        from: Place,
        step: impl Fn(&Self, Place) -> Option<Place>,
        in_word: impl Fn(&Self, Place, Place) -> bool,
    ) -> Place {
        let (mut at, mut inside) = (from, false);
        while let Some(next) = step(self, at) {
            let word = in_word(self, at, next);
            if inside && !word {
                break;
            }
            inside = word;
            at = next;
        }
        at
    }

    /// Whether the character after a place belongs to a word.
    fn is_word(&self, at: Place) -> bool {
        let mut cells = self.rows[at.row].cells();
        let cell = cells.find(|cell| cell.column == at.column);
        cell.is_some_and(|c| {
            c.text
                .starts_with(|c: char| c.is_alphanumeric() || c == '_')
        })
    }

    /// Marks what is selected, on rows that are drawn already.
    pub fn draw_selection(
        &self,
        screen: &mut Screen,
        area: Rect,
        top: usize,
        (from, to): (Place, Place),
        theme: &Theme,
    ) {
        for (i, y) in (area.top()..area.bottom()).enumerate() {
            let number = top + i;
            let Some(row) = self.rows.get(number) else {
                return;
            };
            let mut mark = |column: usize, columns: usize| {
                let place = Place {
                    row: number,
                    column,
                };
                if (from..to).contains(&place) && column < area.width.into() {
                    let width = columns.min(usize::from(area.width) - column);
                    let cell = Rect::new(area.x + column as u16, y, width as u16, 1);
                    screen.set_style(cell, theme.selection);
                }
            };
            for cell in row.cells() {
                mark(cell.column, cell.columns);
            }
            // The end of the line is selected too.
            if number < to.row && row.glue().is_none() {
                mark(row.end(), 1);
            }
        }
    }
}
