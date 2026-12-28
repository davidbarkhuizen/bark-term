//! Colours one line at a time, carrying a small state to the next line.

use std::ops::Range;

use crate::rules::{self, Rules};
use crate::{Kind, Language};

/// How deeply `${}` can nest in JavaScript templates before it is ignored.
const NEST: usize = 4;

/// Everything a line needs to know about the lines above it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    mode: Mode,
    /// The language inside a `<script>` or `<style>` element.
    embedded: Option<Embedded>,
    /// Open braces inside each `${}` of a JavaScript template.
    nest: [u8; NEST],
    depth: u8,
    /// The last thing was a value, so in JavaScript `/` means division.
    value: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Normal,
    Comment(u8),
    /// Inside a string: an index into the language's quotes.
    Quoted(u8),
    /// A Rust raw string, and its number of `#` marks.
    Raw(u8),
    Template,
    /// Shell text up to a line holding only the word with this hash.
    Heredoc {
        word: u32,
        tabs: bool,
    },
    /// YAML text indented by more than this.
    Block(u16),
    /// Inside an HTML tag, and perhaps inside a quoted attribute.
    Tag(Option<u8>),
    /// A fenced code block in Markdown.
    Fence {
        mark: u8,
        length: u8,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Embedded {
    Script,
    Style,
}

pub type Spans = Vec<(Range<usize>, Kind)>;

/// Scans one line, adds its spans, and returns the state for the next line.
pub fn line(language: Language, text: &[u8], state: State, spans: &mut Spans) -> State {
    let end = text.len()
        - text
            .iter()
            .rev()
            .take_while(|b| b"\r\n".contains(b))
            .count();
    let mut scan = Scanner {
        language,
        rules: rules(language),
        text: &text[..end],
        at: 0,
        state,
        spans,
    };
    match language {
        Language::Html => scan.html(),
        Language::Markdown => scan.markdown(),
        Language::Yaml => scan.yaml(),
        _ => scan.code(),
    }
    scan.state
}

fn rules(language: Language) -> &'static Rules {
    match language {
        Language::Bash => &rules::SHELL,
        Language::Css => &rules::CSS,
        Language::Html | Language::Markdown => &rules::OTHER,
        Language::JavaScript => &rules::JAVASCRIPT,
        Language::Json => &rules::JSON,
        Language::Python => &rules::PYTHON,
        Language::Rust => &rules::RUST,
        Language::Toml => &rules::TOML,
        Language::TypeScript => &rules::TYPESCRIPT,
        Language::Yaml => &rules::YAML,
    }
}

struct Scanner<'a> {
    language: Language,
    rules: &'static Rules,
    text: &'a [u8],
    at: usize,
    state: State,
    spans: &'a mut Spans,
}

impl Scanner<'_> {
    // ---- helpers ----

    fn rest(&self) -> &[u8] {
        &self.text[self.at..]
    }

    fn peek(&self, ahead: usize) -> u8 {
        self.text.get(self.at + ahead).copied().unwrap_or(0)
    }

    fn done(&self) -> bool {
        self.at >= self.text.len()
    }

    fn sees(&self, text: &str) -> bool {
        self.rest().starts_with(text.as_bytes())
    }

    fn add(&mut self, from: usize, to: usize, kind: Kind) {
        if from < to {
            self.spans.push((from..to, kind));
        }
    }

    /// Colours from `from` up to the current place.
    fn mark(&mut self, from: usize, kind: Kind) {
        self.add(from, self.at, kind);
    }

    fn mark_rest(&mut self, from: usize, kind: Kind) {
        self.at = self.text.len();
        self.mark(from, kind);
    }

    fn skip_while(&mut self, test: impl Fn(u8) -> bool) {
        self.at += self.rest().iter().take_while(|&&b| test(b)).count();
    }

    fn is_name(&self, b: u8) -> bool {
        b.is_ascii_alphanumeric() || b == b'_' || b >= 128 || self.rules.name_extra.contains(&b)
    }

    fn after_space(&self) -> bool {
        self.at == 0 || self.text[self.at - 1].is_ascii_whitespace()
    }

    fn next_solid(&self) -> u8 {
        let mut rest = self.rest().iter();
        rest.find(|b| !b.is_ascii_whitespace())
            .copied()
            .unwrap_or(0)
    }

    // ---- strings and comments that can span lines ----

    /// Finishes whatever the line above left open.
    fn resume(&mut self) {
        let from = self.at;
        match self.state.mode {
            Mode::Comment(depth) => self.comment(from, depth),
            Mode::Quoted(index) => self.quoted(from, index),
            Mode::Raw(marks) => self.raw(from, marks),
            Mode::Template => self.template(from),
            Mode::Heredoc { word, tabs } => {
                let line = self.rest();
                let line = if tabs { line.trim_prefix_tabs() } else { line };
                if hash(line) == word {
                    self.state.mode = Mode::Normal;
                }
                self.mark_rest(from, Kind::String);
            }
            _ => {}
        }
    }

    fn comment(&mut self, from: usize, mut depth: u8) {
        let Some((open, close)) = self.rules.block_comment else {
            return;
        };
        while !self.done() {
            if self.sees(close) {
                self.at += close.len();
                depth -= 1;
                if depth == 0 {
                    self.state.mode = Mode::Normal;
                    self.mark(from, Kind::Comment);
                    return;
                }
            } else if self.rules.nested_comments && self.sees(open) {
                self.at += open.len();
                depth = depth.saturating_add(1);
            } else {
                self.at += 1;
            }
        }
        self.state.mode = Mode::Comment(depth);
        self.mark(from, Kind::Comment);
    }

    fn quoted(&mut self, from: usize, index: u8) {
        let quote = &self.rules.quotes[usize::from(index)];
        self.state.value = true;
        while !self.done() {
            if quote.escape && self.peek(0) == b'\\' {
                self.at += 2;
            } else if self.sees(quote.close) {
                self.at += quote.close.len();
                self.state.mode = Mode::Normal;
                self.mark(from, Kind::String);
                return;
            } else {
                self.at += 1;
            }
        }
        // A backslash at the end of a line continues the string.
        let continued = quote.multiline || self.at > self.text.len();
        self.state.mode = if continued {
            Mode::Quoted(index)
        } else {
            Mode::Normal
        };
        self.mark_rest(from, Kind::String);
    }

    fn raw(&mut self, from: usize, marks: u8) {
        let marks_end = usize::from(marks);
        while !self.done() {
            self.at += 1;
            if self.text[self.at - 1] == b'"'
                && self.rest().len() >= marks_end
                && self.rest()[..marks_end].iter().all(|&b| b == b'#')
            {
                self.at += marks_end;
                self.state.mode = Mode::Normal;
                self.mark(from, Kind::String);
                return;
            }
        }
        self.state.mode = Mode::Raw(marks);
        self.mark(from, Kind::String);
    }

    fn template(&mut self, from: usize) {
        while !self.done() {
            match self.peek(0) {
                b'\\' => self.at += 2,
                b'`' => {
                    self.at += 1;
                    self.state.mode = Mode::Normal;
                    self.state.value = true;
                    self.mark(from, Kind::String);
                    return;
                }
                b'$' if self.peek(1) == b'{' && usize::from(self.state.depth) < NEST => {
                    self.at += 2;
                    self.state.nest[usize::from(self.state.depth)] = 0;
                    self.state.depth += 1;
                    self.state.mode = Mode::Normal;
                    self.state.value = false;
                    self.mark(from, Kind::String);
                    return;
                }
                _ => self.at += 1,
            }
        }
        self.state.mode = Mode::Template;
        self.mark_rest(from, Kind::String);
    }

    /// Starts a string if one opens here.
    fn try_quote(&mut self) -> bool {
        let quotes = self.rules.quotes;
        let Some(index) = quotes.iter().position(|q| self.sees(q.open)) else {
            return false;
        };
        let from = self.at;
        self.at += quotes[index].open.len();
        self.quoted(from, index as u8);
        true
    }

    // ---- most languages ----

    fn code(&mut self) {
        use Language::{Bash, Css, JavaScript, Json, Python, Rust, Toml, TypeScript};
        self.resume();
        let script = matches!(self.language, JavaScript | TypeScript);
        if self.language == Toml && self.state.mode == Mode::Normal && self.at == 0 {
            self.toml_start();
        }
        if self.at == 0 && self.sees("#!/") && self.state.mode == Mode::Normal {
            self.mark_rest(0, Kind::Comment);
        }
        // The word that ends shell text beginning on the next line.
        let mut heredoc = None;
        while !self.done() {
            let from = self.at;
            let b = self.peek(0);
            if b.is_ascii_whitespace() {
                self.at += 1;
                continue;
            }
            if self.rules.line_comment.is_some_and(|c| self.sees(c)) {
                self.mark_rest(from, Kind::Comment);
                return;
            }
            if let Some((open, _)) = self.rules.block_comment
                && self.sees(open)
            {
                self.at += open.len();
                self.comment(from, 1);
                continue;
            }
            let handled = match self.language {
                Rust => self.rust_literal(),
                JavaScript | TypeScript => self.script_literal(),
                Bash => self.shell_token(&mut heredoc),
                Css => self.css_token(),
                _ => false,
            };
            if handled {
                continue;
            }
            if self.try_quote() {
                if self.language == Json && self.next_solid() == b':' {
                    self.recolour(Kind::Property);
                }
                continue;
            }
            if b.is_ascii_digit() {
                self.number();
            } else if self.is_name(b) {
                self.name();
            } else {
                self.at += 1;
                self.state.value = matches!(b, b')' | b']');
                if self.language == Python && b == b'@' && self.text[..from].trim_ascii().is_empty()
                {
                    self.skip_while(|b| b.is_ascii_alphanumeric() || b"_.".contains(&b));
                    self.mark(from, Kind::Function);
                }
            }
        }
        debug_assert!(script || self.state.depth == 0);
        if let Some(mode) = heredoc
            && self.state.mode == Mode::Normal
        {
            self.state.mode = mode;
        }
    }

    fn recolour(&mut self, kind: Kind) {
        if let Some(last) = self.spans.last_mut() {
            last.1 = kind;
        }
    }

    fn number(&mut self) {
        let from = self.at;
        while !self.done() {
            let b = self.peek(0);
            let fraction = b == b'.' && self.peek(1).is_ascii_digit();
            let exponent = b"+-".contains(&b)
                && matches!(self.text[self.at - 1], b'e' | b'E')
                && !self.text[from..].starts_with(b"0x");
            let unit = b == b'%' && self.language == Language::Css;
            if !(b.is_ascii_alphanumeric() || b == b'_' || fraction || exponent || unit) {
                break;
            }
            self.at += 1;
        }
        self.state.value = true;
        self.mark(from, Kind::Constant);
    }

    fn name(&mut self) {
        let from = self.at;
        while !self.done() && self.is_name(self.peek(0)) {
            self.at += 1;
        }
        let word = std::str::from_utf8(&self.text[from..self.at]).unwrap_or("");
        let has = |list: &[&str]| list.binary_search(&word).is_ok();
        // `x.default` and `x.catch()` are ordinary names.
        let member = from > 0
            && self.text[from - 1] == b'.'
            && !(from > 1 && self.text[from - 2] == b'.')
            && self.language != Language::Rust;
        self.state.value = true;
        let prefix = match self.language {
            Language::Python => word.len() <= 2 && word.bytes().all(|b| b"rbfutRBFUT".contains(&b)),
            Language::Rust => matches!(word, "b" | "c"),
            _ => false,
        };
        let kind = if prefix && matches!(self.peek(0), b'"' | b'\'') {
            Kind::String
        } else if !member && has(self.rules.keywords) {
            self.state.value = matches!(word, "this" | "super" | "self");
            Kind::Keyword
        } else if !member && has(self.rules.constants) {
            Kind::Constant
        } else if match self.language {
            Language::Bash => self.sees("()"),
            Language::Rust => {
                self.peek(0) == b'('
                    || self.peek(0) == b'!' && self.peek(1) != b'='
                    || self.text[..from].ends_with(b"fn ")
            }
            _ => self.peek(0) == b'(',
        } {
            Kind::Function
        } else if has(self.rules.types)
            || self.rules.capital_types && word.starts_with(|c: char| c.is_ascii_uppercase())
        {
            Kind::Type
        } else {
            return;
        };
        self.mark(from, kind);
    }

    /// Raw strings, characters and lifetimes, which the rules cannot describe.
    fn rust_literal(&mut self) -> bool {
        let from = self.at;
        let raw = match self.peek(0) {
            b'r' => 1,
            b'b' | b'c' if self.peek(1) == b'r' => 2,
            _ => 0,
        };
        if raw > 0 {
            let marks = self.text[from + raw..]
                .iter()
                .take_while(|&&b| b == b'#')
                .count();
            if self.peek(raw + marks) == b'"' && marks <= 255 {
                self.at += raw + marks + 1;
                self.raw(from, marks as u8);
                return true;
            }
        }
        if self.peek(0) != b'\'' {
            return false;
        }
        let length = match self.peek(1) {
            // The escaped character may itself be a quote.
            b'\\' => {
                let rest = self.text.get(from + 3..).unwrap_or(b"");
                rest.iter().position(|&b| b == b'\'').map(|end| end + 4)
            }
            first => {
                let width = match first {
                    0..0x80 => 1,
                    0x80..0xe0 => 2,
                    0xe0..0xf0 => 3,
                    _ => 4,
                };
                (self.peek(1 + width) == b'\'').then_some(width + 2)
            }
        };
        if let Some(length) = length {
            self.at += length;
            self.mark(from, Kind::String);
        } else {
            self.at += 1;
            self.skip_while(|b| b.is_ascii_alphanumeric() || b == b'_');
            self.mark(from, Kind::Property);
        }
        true
    }

    /// Templates and regular expressions.
    fn script_literal(&mut self) -> bool {
        let from = self.at;
        let top = usize::from(self.state.depth).wrapping_sub(1);
        match self.peek(0) {
            b'`' => {
                self.at += 1;
                self.template(from);
                true
            }
            b'{' if top < NEST => {
                self.state.nest[top] = self.state.nest[top].saturating_add(1);
                false
            }
            b'}' if top < NEST => {
                if self.state.nest[top] > 0 {
                    self.state.nest[top] -= 1;
                    return false;
                }
                self.state.depth -= 1;
                self.at += 1;
                self.template(from);
                true
            }
            // `</` closes a JSX element.
            b'/' if !self.state.value && (from == 0 || self.text[from - 1] != b'<') => {
                let Some(length) = regex_length(self.rest()) else {
                    return false;
                };
                self.at += length;
                self.skip_while(|b| b.is_ascii_alphabetic());
                self.state.value = true;
                self.mark(from, Kind::String);
                true
            }
            _ => false,
        }
    }

    fn shell_token(&mut self, heredoc: &mut Option<Mode>) -> bool {
        let from = self.at;
        match self.peek(0) {
            b'#' if self.after_space() || b";|&()".contains(&self.text[from - 1]) => {
                self.mark_rest(from, Kind::Comment);
            }
            b'\\' => self.at = (self.at + 2).min(self.text.len()),
            b'$' => {
                match self.peek(1) {
                    b'{' => {
                        let end = self.rest().iter().position(|&b| b == b'}');
                        self.at += end.map_or(2, |end| end + 1);
                    }
                    b'\'' => {
                        // The rules have no escapes in single quotes; `$'` does.
                        self.at += 2;
                        while !self.done() && self.peek(0) != b'\'' {
                            self.at += if self.peek(0) == b'\\' { 2 } else { 1 };
                        }
                        self.at = (self.at + 1).min(self.text.len());
                        self.mark(from, Kind::String);
                        return true;
                    }
                    b if b.is_ascii_alphabetic() || b == b'_' => {
                        self.at += 1;
                        self.skip_while(|b| b.is_ascii_alphanumeric() || b == b'_');
                    }
                    b if b.is_ascii_digit() || b"#?!@*$-".contains(&b) => self.at += 2,
                    _ => {
                        self.at += 1;
                        return true;
                    }
                }
                self.mark(from, Kind::Property);
            }
            b'<' if self.sees("<<<") => self.at += 3,
            b'<' if self.sees("<<") => {
                self.at += 2;
                // Inside (( )) this shifts bits.
                let before = &self.text[..from];
                let count = |pair: &[u8]| before.windows(2).filter(|w| *w == pair).count();
                if count(b"((") > count(b"))") {
                    return true;
                }
                let tabs = self.peek(0) == b'-';
                self.at += usize::from(tabs);
                self.skip_while(|b| b == b' ');
                let word_from = self.at;
                let first = self.peek(0);
                if !(first.is_ascii_alphabetic() || b"_'\"\\".contains(&first)) {
                    return true;
                }
                if b"'\"".contains(&first) {
                    // A quoted word may contain spaces.
                    self.at += 1;
                    self.skip_while(|b| b != first);
                }
                self.skip_while(|b| !b.is_ascii_whitespace() && !b";|&<>()".contains(&b));
                let word = &self.text[word_from..self.at];
                let word: Vec<u8> = word
                    .iter()
                    .copied()
                    .filter(|b| !b"'\"\\".contains(b))
                    .collect();
                *heredoc = Some(Mode::Heredoc {
                    word: hash(&word),
                    tabs,
                });
                self.mark(word_from, Kind::String);
            }
            _ => return false,
        }
        true
    }

    fn css_token(&mut self) -> bool {
        let from = self.at;
        let b = self.peek(0);
        let next_is_name = self.is_name(self.peek(1));
        match b {
            b'@' | b'!' if next_is_name => {
                self.at += 1;
                self.skip_while(|b| b.is_ascii_alphanumeric() || b == b'-');
                self.mark(from, Kind::Keyword);
            }
            b'.' if next_is_name && !self.peek(1).is_ascii_digit() => {
                self.at += 1;
                self.skip_while(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
                self.mark(from, Kind::Type);
            }
            b'#' if next_is_name => {
                self.at += 1;
                self.skip_while(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
                let value = self.text[..from].contains(&b':');
                self.mark(from, if value { Kind::Constant } else { Kind::Type });
            }
            _ if b.is_ascii_alphabetic() || b == b'-' && next_is_name => {
                let before = self.text[..from].trim_ascii_end().last();
                while !self.done() && self.is_name(self.peek(0)) {
                    self.at += 1;
                }
                // `color: red` sets a property, but `a:hover {` does not.
                let starts = before.is_none_or(|b| b"{;/".contains(b));
                let ends = self.rest().iter().find(|b| b"{;}".contains(b));
                if starts && self.next_solid() == b':' && ends != Some(&b'{') {
                    self.mark(from, Kind::Property);
                } else if self.peek(0) == b'(' {
                    self.mark(from, Kind::Function);
                } else if !self.text[..from].contains(&b':') && ends == Some(&b'{') {
                    self.mark(from, Kind::Type);
                }
            }
            _ => return false,
        }
        true
    }

    /// Table headings and keys, which only appear at the start of a line.
    fn toml_start(&mut self) {
        self.skip_while(|b| b.is_ascii_whitespace());
        let from = self.at;
        let key = |b: u8| b.is_ascii_alphanumeric() || b"_-. \t\"'".contains(&b);
        if self.peek(0) == b'[' {
            let mut inner = self.rest().iter().skip_while(|&&b| b == b'[');
            let after = inner.find(|&&b| !key(b));
            if after == Some(&b']') && !matches!(self.peek(1), b'"' | b'\'' | b'0'..=b'9') {
                self.skip_while(|b| b != b']');
                self.skip_while(|b| b == b']');
                self.mark(from, Kind::Type);
            }
            return;
        }
        let length = self.rest().iter().take_while(|&&b| key(b)).count();
        // An odd quote means that the `=` is inside a string.
        let quotes = |mark: u8| {
            let key = &self.rest()[..length];
            key.iter().filter(|&&b| b == mark).count()
        };
        let whole = quotes(b'"') % 2 == 0 && quotes(b'\'') % 2 == 0;
        if length > 0 && whole && self.peek(length) == b'=' {
            let name = self.text[from..from + length].trim_ascii_end().len();
            self.at += name;
            self.mark(from, Kind::Property);
        }
    }

    // ---- YAML ----

    fn yaml(&mut self) {
        let indent = self.text.iter().take_while(|&&b| b == b' ').count();
        if let Mode::Block(parent) = self.state.mode {
            if indent > usize::from(parent) || indent == self.text.len() {
                self.mark_rest(indent, Kind::String);
                return;
            }
            self.state.mode = Mode::Normal;
        }
        self.resume();
        if self.done() {
            return;
        }
        if self.at == 0 {
            self.at = indent;
            if self.sees("---") || self.sees("...") {
                self.at += 3;
                self.mark(indent, Kind::Keyword);
            }
        }
        // Text blocks are indented by more than this column.
        let mut parent = indent;
        let mut start = true;
        // Inside [] or {}, where commas separate values.
        let mut flow = false;
        while !self.done() {
            let from = self.at;
            let b = self.peek(0);
            if b.is_ascii_whitespace() {
                self.at += 1;
                continue;
            }
            if b == b'#' && self.after_space() {
                self.mark_rest(from, Kind::Comment);
                return;
            }
            if start && b"-?".contains(&b) && matches!(self.peek(1), b' ' | 0) {
                parent = from;
                self.at += 1;
                self.mark(from, Kind::Keyword);
                continue;
            }
            if b"[]{},".contains(&b) {
                self.at += 1;
                start = b != b']' && b != b'}';
                flow |= b == b'[' || b == b'{';
                continue;
            }
            if b"|>".contains(&b) {
                let header = self.rest()[1..].iter();
                let length = header.take_while(|b| b"+-0123456789".contains(b)).count() + 1;
                let after = self.rest()[length..].trim_ascii_start();
                if after.is_empty() || after[0] == b'#' {
                    self.at += length;
                    self.mark(from, Kind::Keyword);
                    self.state.mode = Mode::Block(parent.min(usize::from(u16::MAX)) as u16);
                    parent = 0;
                    continue;
                }
            }
            if self.try_quote() {
                if start && self.next_solid() == b':' {
                    self.recolour(Kind::Property);
                    parent = from;
                    start = false;
                }
                continue;
            }
            if b"&*!".contains(&b) {
                self.skip_while(|b| !b.is_ascii_whitespace() && !b",]}".contains(&b));
                self.mark(from, Kind::Type);
                continue;
            }
            self.yaml_plain(&mut start, &mut parent, flow);
        }
    }

    /// Unquoted text: a key if a colon follows, otherwise a value.
    fn yaml_plain(&mut self, start: &mut bool, parent: &mut usize, flow: bool) {
        let from = self.at;
        while !self.done() {
            let b = self.peek(0);
            let colon = b == b':' && matches!(self.peek(1), b' ' | b'\t' | 0);
            let comment = b == b'#' && self.after_space();
            if colon || comment || flow && b",]}".contains(&b) {
                break;
            }
            self.at += 1;
        }
        let text = self.text[from..self.at].trim_ascii_end();
        let end = from + text.len();
        if self.peek(0) == b':' {
            if *start {
                self.add(from, end, Kind::Property);
                *parent = from;
            }
            *start = false;
            self.at += 1;
            return;
        }
        let word = std::str::from_utf8(text).unwrap_or("");
        let number = word.parse::<f64>().is_ok() && word.contains(|c: char| c.is_ascii_digit());
        if number || self.rules.constants.binary_search(&word).is_ok() {
            self.add(from, end, Kind::Constant);
        }
        if self.at == from {
            self.at += 1;
        }
    }

    // ---- HTML ----

    fn html(&mut self) {
        while !self.done() {
            let from = self.at;
            match (self.state.mode, self.state.embedded) {
                (Mode::Tag(quote), _) => self.html_tag(quote),
                (_, Some(embedded)) => self.html_embedded(embedded),
                (Mode::Comment(_), None) => {
                    let end = find(self.rest(), b"-->");
                    self.at = end.map_or(self.text.len(), |end| from + end + 3);
                    if end.is_some() {
                        self.state.mode = Mode::Normal;
                    }
                    self.mark(from, Kind::Comment);
                }
                _ => self.html_text(),
            }
        }
    }

    fn html_text(&mut self) {
        self.skip_while(|b| b != b'<' && b != b'&');
        let from = self.at;
        if self.done() {
            return;
        }
        if self.sees("<!--") {
            self.state.mode = Mode::Comment(1);
            return;
        }
        if self.peek(0) == b'&' {
            let name = |b: u8| b.is_ascii_alphanumeric() || b == b'#';
            let length = self.rest()[1..].iter().take_while(|&&b| name(b)).count();
            self.at += 1;
            if length > 0 && self.peek(length) == b';' {
                self.at += length + 1;
                self.mark(from, Kind::Constant);
            }
            return;
        }
        self.at += 1;
        let closing = self.peek(0) == b'/';
        if closing || self.peek(0) == b'!' {
            self.at += 1;
        }
        if !self.peek(0).is_ascii_alphabetic() {
            return;
        }
        let name_from = self.at;
        self.skip_while(|b| b.is_ascii_alphanumeric() || b"-:_".contains(&b));
        let name = self.text[name_from..self.at].to_ascii_lowercase();
        self.add(name_from, self.at, Kind::Type);
        self.state.mode = Mode::Tag(None);
        self.state.embedded = match &name[..] {
            b"script" if !closing => Some(Embedded::Script),
            b"style" if !closing => Some(Embedded::Style),
            _ => None,
        };
    }

    fn html_tag(&mut self, quote: Option<u8>) {
        let from = self.at;
        if let Some(quote) = quote {
            self.skip_while(|b| b != quote);
            if !self.done() {
                self.at += 1;
                self.state.mode = Mode::Tag(None);
            }
            self.mark(from, Kind::String);
            return;
        }
        match self.peek(0) {
            b'>' => {
                self.at += 1;
                self.state.mode = Mode::Normal;
            }
            quote @ (b'"' | b'\'') => {
                self.at += 1;
                self.html_tag(Some(quote));
                // Still open at the end of the line.
                let closed = self.at > from + 1 && self.text[self.at - 1] == quote;
                self.state.mode = Mode::Tag((!closed).then_some(quote));
                self.add(from, from + 1, Kind::String);
            }
            b'/' if self.peek(1) == b'>' => {
                self.at += 1;
                self.state.embedded = None;
            }
            b if b.is_ascii_whitespace() || b"=/".contains(&b) => self.at += 1,
            _ => {
                self.skip_while(|b| !b.is_ascii_whitespace() && !b"=>/\"'".contains(&b));
                self.mark(from, Kind::Property);
            }
        }
    }

    /// Scans JavaScript or CSS up to the closing tag.
    fn html_embedded(&mut self, embedded: Embedded) {
        let (language, close) = match embedded {
            Embedded::Script => (Language::JavaScript, &b"</script"[..]),
            Embedded::Style => (Language::Css, &b"</style"[..]),
        };
        let from = self.at;
        let end = find(self.rest(), close);
        let inner = &self.text[from..end.map_or(self.text.len(), |end| from + end)];
        let first = self.spans.len();
        let inside = line(language, inner, self.state, self.spans);
        for (span, _) in &mut self.spans[first..] {
            *span = span.start + from..span.end + from;
        }
        self.at = from + inner.len();
        self.state = if end.is_some() {
            State::default()
        } else {
            inside
        };
        if end.is_some() {
            self.html_text();
        }
    }

    // ---- Markdown ----

    fn markdown(&mut self) {
        let indent = self
            .text
            .iter()
            .take_while(|b| b.is_ascii_whitespace())
            .count();
        let run = |mark: u8| {
            self.text[indent..]
                .iter()
                .take_while(|&&b| b == mark)
                .count()
        };
        let ticks = run(b'`').max(run(b'~'));
        match self.state.mode {
            Mode::Fence { mark, length } => {
                let closes = run(mark) >= usize::from(length)
                    && self.text[indent + run(mark)..].trim_ascii().is_empty();
                if closes {
                    self.state.mode = Mode::Normal;
                }
                self.mark_rest(indent, Kind::String);
                return;
            }
            Mode::Comment(_) => self.markdown_comment(0),
            _ if ticks >= 3 => {
                let mark = self.text[indent];
                // Backticks later in the line make it a code span instead.
                if mark == b'~' || !self.text[indent + ticks..].contains(&b'`') {
                    self.state.mode = Mode::Fence {
                        mark,
                        length: ticks.min(255) as u8,
                    };
                    self.mark_rest(indent, Kind::String);
                    return;
                }
            }
            _ => self.markdown_start(indent),
        }
        self.markdown_inline();
    }

    fn markdown_comment(&mut self, from: usize) {
        let end = find(self.rest(), b"-->");
        self.state.mode = if end.is_some() {
            Mode::Normal
        } else {
            Mode::Comment(1)
        };
        self.at = end.map_or(self.text.len(), |end| self.at + end + 3);
        self.mark(from, Kind::Comment);
    }

    /// Headings, quotes, lists and rules.
    fn markdown_start(&mut self, indent: usize) {
        self.at = indent;
        // Every step reads the rest of the line, and nobody nests this deeply.
        for _ in 0..100 {
            let from = self.at;
            let line = self.rest().trim_ascii_end();
            let hashes = line.iter().take_while(|&&b| b == b'#').count();
            if (1..=6).contains(&hashes) && matches!(line.get(hashes), None | Some(b' ')) {
                self.mark_rest(from, Kind::Heading);
                return;
            }
            let Some(&first) = line.first() else { return };
            let marks = line.iter().filter(|&&b| b == first).count();
            if b"-*_".contains(&first)
                && marks >= 3
                && line.iter().all(|&b| b == first || b == b' ')
            {
                self.mark_rest(from, Kind::Keyword);
                return;
            }
            let digits = line.iter().take_while(|b| b.is_ascii_digit()).count();
            let after = |at: usize| matches!(line.get(at), None | Some(b' ' | b'\t'));
            let length = match first {
                b'>' => 1,
                b'-' | b'*' | b'+' if after(1) => 1,
                b'0'..=b'9'
                    if matches!(line.get(digits), Some(b'.' | b')')) && after(digits + 1) =>
                {
                    digits + 1
                }
                _ => return,
            };
            self.at += length;
            self.mark(from, Kind::Keyword);
            self.skip_while(|b| b.is_ascii_whitespace());
        }
    }

    fn markdown_inline(&mut self) {
        // Whether there may be a link in the rest of the line.
        let mut links = true;
        while !self.done() {
            let from = self.at;
            let b = self.peek(0);
            if b == b'[' && !links {
                self.skip_while(|b| b == b'[');
                continue;
            }
            // Neither is read as a run, and counting each time would be slow.
            let run = if matches!(b, b'[' | b'<' | b'\\') {
                1
            } else {
                self.rest().iter().take_while(|&&c| c == b).count()
            };
            match b {
                b'\\' => self.at = (self.at + 2).min(self.text.len()),
                b'`' => {
                    self.at += run;
                    if let Some(end) = closing_run(self.rest(), b'`', run) {
                        self.at += end + run;
                        self.mark(from, Kind::String);
                    }
                }
                b'<' if self.sees("<!--") => {
                    self.at += 4;
                    self.markdown_comment(from);
                }
                b'*' | b'_' => {
                    let word = |b: Option<&u8>| b.is_some_and(|b| b.is_ascii_alphanumeric());
                    let inside = b == b'_' && from > 0 && word(self.text.get(from - 1));
                    self.at += run;
                    let rest = self.rest();
                    if inside || run > 3 || rest.first().is_none_or(u8::is_ascii_whitespace) {
                        continue;
                    }
                    if let Some(end) = closing_run(rest, b, run)
                        && end > 0
                        && !rest[end - 1].is_ascii_whitespace()
                        && !(b == b'_' && word(rest.get(end + run)))
                    {
                        self.at += end + run;
                        let strong = run >= 2;
                        self.mark(from, if strong { Kind::Strong } else { Kind::Emphasis });
                    }
                }
                b'[' => {
                    self.at += 1;
                    let Some(end) = find(self.rest(), b"](") else {
                        links = false;
                        continue;
                    };
                    let Some(close) = self.rest()[end..].iter().position(|&b| b == b')') else {
                        links = false;
                        continue;
                    };
                    let target = from + 1 + end + 1;
                    self.at += end + close + 1;
                    self.add(from, target, Kind::Link);
                    self.mark(target, Kind::String);
                }
                _ => self.at += run,
            }
        }
    }
}

trait TrimTabs {
    fn trim_prefix_tabs(&self) -> &[u8];
}

impl TrimTabs for [u8] {
    fn trim_prefix_tabs(&self) -> &[u8] {
        &self[self.iter().take_while(|&&b| b == b'\t').count()..]
    }
}

/// Finds text, ignoring the case of letters.
fn find(text: &[u8], wanted: &[u8]) -> Option<usize> {
    text.windows(wanted.len())
        .position(|w| w.eq_ignore_ascii_case(wanted))
}

/// Finds exactly `length` marks in a row.
fn closing_run(text: &[u8], mark: u8, length: usize) -> Option<usize> {
    let mut at = 0;
    while at < text.len() {
        let run = text[at..].iter().take_while(|&&b| b == mark).count();
        if run == length {
            return Some(at);
        }
        at += run.max(1);
    }
    None
}

/// The length of a regular expression, if it closes on this line.
fn regex_length(text: &[u8]) -> Option<usize> {
    let mut at = 1;
    let mut class = false;
    while at < text.len() {
        match text[at] {
            b'\\' => at += 1,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return Some(at + 1),
            _ => {}
        }
        at += 1;
    }
    None
}

/// FNV-1a: enough to recognise the word that ends a block of shell text.
fn hash(text: &[u8]) -> u32 {
    text.iter().fold(0x811c_9dc5, |h, &b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

#[cfg(test)]
mod tests;
