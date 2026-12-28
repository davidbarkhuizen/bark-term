use bark_term_core::{Buffer, Rope, Selection};
use bark_term_syntax::Highlights;
use ratatui::buffer::Buffer as Screen;
use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

use crate::{Theme, View};

/// One line of text for the user to fill in.
pub struct Field {
    pub label: String,
    pub buffer: Buffer,
    view: View,
}

impl Field {
    pub fn new(label: &str, text: &str) -> Self {
        let mut field = Self {
            label: label.to_owned(),
            buffer: Buffer::new(Rope::new()),
            view: View::single_line(),
        };
        field.set(text);
        field
    }

    pub fn text(&self) -> String {
        self.buffer.rope().to_string()
    }

    pub fn set(&mut self, text: &str) {
        self.buffer.replace_all(&Rope::from_str(text));
        let end = self.buffer.rope().len_chars();
        self.buffer.set_selections(vec![Selection::at(end)]);
    }

    /// Adds typed or pasted text, as far as it fits on one line.
    pub fn insert(&mut self, text: &str) {
        // Terminals can paste a line end as a carriage return.
        self.buffer
            .insert(text.split(['\r', '\n']).next().unwrap_or(""));
    }

    /// Returns where the cursor goes.
    pub fn draw(&mut self, screen: &mut Screen, area: Rect, theme: &Theme) -> Option<(u16, u16)> {
        screen.set_style(area, theme.text);
        let label = format!(" {}: ", self.label);
        let taken = (label.width() as u16).min(area.width / 2);
        screen.set_stringn(area.x, area.y, label, taken.into(), theme.current_number);
        let rest = Rect {
            x: area.x + taken,
            width: area.width - taken,
            ..area
        };
        self.view.follow(&self.buffer, rest, true);
        self.view
            .draw(screen, &self.buffer, &Highlights::default(), &[], theme)
    }
}
