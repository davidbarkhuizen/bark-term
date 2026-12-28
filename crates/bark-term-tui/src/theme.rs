use bark_term_syntax::Kind;
use ratatui::style::{Color, Modifier, Style};

/// The colours of everything on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    /// Ordinary text, and the background.
    pub text: Style,
    /// Line numbers, and other text that matters less.
    pub dim: Style,
    pub current_number: Style,
    pub current_line: Style,
    pub selection: Style,
    /// What a search found.
    pub found: Style,
    /// The status bar, and tabs that are not in front.
    pub bar: Style,
    pub current_tab: Style,
    /// The chosen row of a list.
    pub chosen: Style,
    /// Code in the Markdown preview.
    pub code: Style,
    kinds: Option<[u8; 11]>,
}

const fn on(fg: u8, bg: u8) -> Style {
    Style::new().fg(Color::Indexed(fg)).bg(Color::Indexed(bg))
}

const fn bg(colour: u8) -> Style {
    Style::new().bg(Color::Indexed(colour))
}

impl Theme {
    /// Uses only the 16 colours that the terminal's own settings choose.
    pub const TERMINAL: Self = Self {
        text: Style::new(),
        dim: Style::new().fg(Color::DarkGray),
        current_number: Style::new().add_modifier(Modifier::BOLD),
        // No colour is sure to suit both light and dark backgrounds.
        current_line: Style::new(),
        selection: Style::new().fg(Color::White).bg(Color::Blue),
        found: Style::new().fg(Color::Black).bg(Color::Yellow),
        bar: Style::new().add_modifier(Modifier::REVERSED),
        current_tab: Style::new().add_modifier(Modifier::BOLD),
        chosen: Style::new().add_modifier(Modifier::REVERSED),
        code: Style::new().fg(Color::White).bg(Color::DarkGray),
        kinds: None,
    };

    pub const DARK: Self = Self {
        text: on(252, 234),
        dim: on(243, 234),
        current_number: on(255, 234).add_modifier(Modifier::BOLD),
        current_line: bg(236),
        selection: bg(24),
        found: bg(58),
        bar: on(250, 238),
        current_tab: on(255, 234).add_modifier(Modifier::BOLD),
        chosen: on(255, 24),
        code: bg(237),
        kinds: Some([244, 180, 252, 117, 117, 176, 117, 152, 150, 252, 222]),
    };

    pub const LIGHT: Self = Self {
        text: on(235, 231),
        dim: on(244, 231),
        current_number: on(232, 231).add_modifier(Modifier::BOLD),
        current_line: bg(255),
        selection: bg(153),
        found: bg(229),
        bar: on(237, 252),
        current_tab: on(232, 231).add_modifier(Modifier::BOLD),
        chosen: on(232, 153),
        code: bg(254),
        kinds: Some([243, 130, 235, 25, 25, 90, 25, 24, 28, 235, 94]),
    };

    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "terminal" => Self::TERMINAL,
            "dark" => Self::DARK,
            "light" => Self::LIGHT,
            _ => return None,
        })
    }

    pub fn kind(&self, kind: Kind) -> Style {
        let (index, terminal) = match kind {
            Kind::Comment => (0, Color::DarkGray),
            Kind::Constant => (1, Color::LightMagenta),
            Kind::Emphasis => (2, Color::Reset),
            Kind::Function => (3, Color::LightBlue),
            Kind::Heading => (4, Color::LightBlue),
            Kind::Keyword => (5, Color::Magenta),
            Kind::Link => (6, Color::LightBlue),
            Kind::Property => (7, Color::Cyan),
            Kind::String => (8, Color::Green),
            Kind::Strong => (9, Color::Reset),
            Kind::Type => (10, Color::Yellow),
        };
        let colour = self.kinds.map_or(terminal, |k| Color::Indexed(k[index]));
        let style = Style::new().fg(colour);
        match kind {
            Kind::Comment | Kind::Emphasis => style.add_modifier(Modifier::ITALIC),
            Kind::Heading | Kind::Strong => style.add_modifier(Modifier::BOLD),
            Kind::Link => style.add_modifier(Modifier::UNDERLINED),
            _ => style,
        }
    }
}
