use ratatui::style::{Color, Modifier, Style};
use yoke_syntax::Kind;

/// The colours of everything on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    /// Ordinary text, and the background.
    pub text: Style,
    /// Line numbers, and other text that matters less.
    pub dim: Style,
    /// What a model thought.
    pub thinking: Style,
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
    /// Lines that a model wants to take away and to add.
    pub removed: Style,
    pub added: Style,
    /// What the user must not miss.
    pub warning: Style,
    /// The kinds of code, in the order of `Kind`.
    kinds: [Style; 11],
}

/// The themes that are part of the program.
pub const THEMES: [(&str, Theme); 3] = [
    ("terminal", Theme::TERMINAL),
    ("dark", Theme::DARK),
    ("light", Theme::LIGHT),
];

const fn on(fg: u8, bg: u8) -> Style {
    Style::new().fg(Color::Indexed(fg)).bg(Color::Indexed(bg))
}

const fn bg(colour: u8) -> Style {
    Style::new().bg(Color::Indexed(colour))
}

const fn palette(numbers: [u8; 11]) -> [Style; 11] {
    let mut colours = [Color::Reset; 11];
    let mut i = 0;
    while i < colours.len() {
        colours[i] = Color::Indexed(numbers[i]);
        i += 1;
    }
    kinds(colours)
}

const fn kinds(colours: [Color; 11]) -> [Style; 11] {
    let mut styles = [Style::new(); 11];
    let mut i = 0;
    while i < styles.len() {
        styles[i] = Style::new().fg(colours[i]);
        i += 1;
    }
    let marked = [
        (Kind::Comment, Modifier::ITALIC),
        (Kind::Emphasis, Modifier::ITALIC),
        (Kind::Heading, Modifier::BOLD),
        (Kind::Strong, Modifier::BOLD),
        (Kind::Link, Modifier::UNDERLINED),
    ];
    let mut i = 0;
    while i < marked.len() {
        let kind = marked[i].0 as usize;
        styles[kind] = styles[kind].add_modifier(marked[i].1);
        i += 1;
    }
    styles
}

impl Theme {
    /// Uses only the 16 colours that the terminal's own settings choose.
    pub const TERMINAL: Self = Self {
        text: Style::new(),
        dim: Style::new().fg(Color::DarkGray),
        thinking: Style::new().fg(Color::Yellow),
        current_number: Style::new().add_modifier(Modifier::BOLD),
        // No colour is sure to suit both light and dark backgrounds.
        current_line: Style::new(),
        selection: Style::new().fg(Color::White).bg(Color::Blue),
        found: Style::new().fg(Color::Black).bg(Color::Yellow),
        bar: Style::new().add_modifier(Modifier::REVERSED),
        current_tab: Style::new().add_modifier(Modifier::BOLD),
        chosen: Style::new().add_modifier(Modifier::REVERSED),
        code: Style::new().fg(Color::White).bg(Color::DarkGray),
        removed: Style::new().fg(Color::Red),
        added: Style::new().fg(Color::Green),
        warning: Style::new().fg(Color::Black).bg(Color::Yellow),
        kinds: kinds([
            Color::DarkGray,
            Color::LightMagenta,
            Color::Reset,
            Color::LightBlue,
            Color::LightBlue,
            Color::Magenta,
            Color::LightBlue,
            Color::Cyan,
            Color::Green,
            Color::Reset,
            Color::Yellow,
        ]),
    };

    pub const DARK: Self = Self {
        text: on(252, 234),
        dim: on(243, 234),
        thinking: on(172, 234),
        current_number: on(255, 234).add_modifier(Modifier::BOLD),
        current_line: bg(236),
        selection: bg(24),
        found: bg(58),
        bar: on(250, 238),
        current_tab: on(255, 234).add_modifier(Modifier::BOLD),
        chosen: on(255, 24),
        code: bg(237),
        removed: bg(52),
        added: bg(22),
        warning: on(16, 214),
        kinds: palette([244, 180, 252, 117, 117, 176, 117, 152, 150, 252, 222]),
    };

    pub const LIGHT: Self = Self {
        text: on(235, 231),
        dim: on(244, 231),
        thinking: on(130, 231),
        current_number: on(232, 231).add_modifier(Modifier::BOLD),
        current_line: bg(255),
        selection: bg(153),
        found: bg(229),
        bar: on(237, 252),
        current_tab: on(232, 231).add_modifier(Modifier::BOLD),
        chosen: on(232, 153),
        code: bg(254),
        removed: bg(224),
        added: bg(194),
        warning: on(16, 214),
        kinds: palette([243, 130, 235, 25, 25, 90, 25, 24, 28, 235, 94]),
    };

    pub fn named(name: &str) -> Option<Self> {
        let found = THEMES.iter().find(|(known, _)| *known == name);
        found.map(|(_, theme)| *theme)
    }

    pub fn kind(&self, kind: Kind) -> Style {
        self.kinds[kind as usize]
    }

    /// The parts of the screen, by the names that theme files use.
    pub fn screen(&mut self) -> [(&'static str, &mut Style); 14] {
        [
            ("text", &mut self.text),
            ("dim", &mut self.dim),
            ("thinking", &mut self.thinking),
            ("current-number", &mut self.current_number),
            ("current-line", &mut self.current_line),
            ("selection", &mut self.selection),
            ("found", &mut self.found),
            ("bar", &mut self.bar),
            ("current-tab", &mut self.current_tab),
            ("chosen", &mut self.chosen),
            ("code", &mut self.code),
            ("removed", &mut self.removed),
            ("added", &mut self.added),
            ("warning", &mut self.warning),
        ]
    }

    /// The kinds of code, by the names that theme files use.
    pub fn code(&mut self) -> [(&'static str, &mut Style); 11] {
        const NAMES: [(&str, Kind); 11] = [
            ("comment", Kind::Comment),
            ("constant", Kind::Constant),
            ("emphasis", Kind::Emphasis),
            ("function", Kind::Function),
            ("heading", Kind::Heading),
            ("keyword", Kind::Keyword),
            ("link", Kind::Link),
            ("property", Kind::Property),
            ("string", Kind::String),
            ("strong", Kind::Strong),
            ("type", Kind::Type),
        ];
        let mut styles = self.kinds.each_mut().map(Some);
        NAMES.map(|(name, kind)| {
            let style = styles[kind as usize].take();
            (name, style.expect("each kind has one name"))
        })
    }
}
