//! Syntax highlighting on a background thread.

use std::ops::Range;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use glyphed_core::{ByteEdit, Rope};
use streaming_iterator::StreamingIterator;
use tree_sitter::{InputEdit, Node, Parser, Point, Query, QueryCursor, Tree};

/// What a piece of text is, for choosing its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Comment,
    Constant,
    Function,
    Heading,
    Keyword,
    Property,
    String,
    Type,
}

impl Kind {
    fn from_capture(name: &str) -> Option<Self> {
        Some(match name.split('.').next()? {
            "comment" => Self::Comment,
            "constant" | "number" | "boolean" | "escape" | "float" => Self::Constant,
            "function" | "constructor" => Self::Function,
            "text" => Self::Heading,
            "keyword" | "operator" | "include" | "conditional" | "repeat" => Self::Keyword,
            "property" | "attribute" | "label" => Self::Property,
            "string" => Self::String,
            "type" | "tag" => Self::Type,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Bash,
    Css,
    Html,
    JavaScript,
    Json,
    Markdown,
    Python,
    Rust,
    Toml,
    Tsx,
    TypeScript,
    Yaml,
}

impl Language {
    pub const ALL: [Self; 12] = [
        Self::Bash,
        Self::Css,
        Self::Html,
        Self::JavaScript,
        Self::Json,
        Self::Markdown,
        Self::Python,
        Self::Rust,
        Self::Toml,
        Self::Tsx,
        Self::TypeScript,
        Self::Yaml,
    ];

    pub fn from_path(path: &Path) -> Option<Self> {
        Some(match path.extension()?.to_str()? {
            "sh" | "bash" => Self::Bash,
            "css" => Self::Css,
            "html" | "htm" => Self::Html,
            "js" | "mjs" | "cjs" | "jsx" => Self::JavaScript,
            "json" => Self::Json,
            "md" | "markdown" => Self::Markdown,
            "py" => Self::Python,
            "rs" => Self::Rust,
            "toml" => Self::Toml,
            "tsx" => Self::Tsx,
            "ts" => Self::TypeScript,
            "yaml" | "yml" => Self::Yaml,
            _ => return None,
        })
    }

    fn load(self) -> (tree_sitter::Language, Query) {
        let (language, query) = match self {
            Self::Bash => (
                tree_sitter_bash::LANGUAGE.into(),
                tree_sitter_bash::HIGHLIGHT_QUERY.to_owned(),
            ),
            Self::Css => (
                tree_sitter_css::LANGUAGE.into(),
                tree_sitter_css::HIGHLIGHTS_QUERY.to_owned(),
            ),
            Self::Html => (
                tree_sitter_html::LANGUAGE.into(),
                tree_sitter_html::HIGHLIGHTS_QUERY.to_owned(),
            ),
            Self::JavaScript => (
                tree_sitter_javascript::LANGUAGE.into(),
                [
                    tree_sitter_javascript::HIGHLIGHT_QUERY,
                    tree_sitter_javascript::JSX_HIGHLIGHT_QUERY,
                ]
                .join("\n"),
            ),
            Self::Json => (
                tree_sitter_json::LANGUAGE.into(),
                tree_sitter_json::HIGHLIGHTS_QUERY.to_owned(),
            ),
            // Block structure only. Styles within a line need a second grammar.
            Self::Markdown => (
                tree_sitter_md::LANGUAGE.into(),
                tree_sitter_md::HIGHLIGHT_QUERY_BLOCK.to_owned(),
            ),
            Self::Python => (
                tree_sitter_python::LANGUAGE.into(),
                tree_sitter_python::HIGHLIGHTS_QUERY.to_owned(),
            ),
            Self::Rust => (
                tree_sitter_rust::LANGUAGE.into(),
                tree_sitter_rust::HIGHLIGHTS_QUERY.to_owned(),
            ),
            Self::Toml => (
                tree_sitter_toml_ng::LANGUAGE.into(),
                tree_sitter_toml_ng::HIGHLIGHTS_QUERY.to_owned(),
            ),
            // The TypeScript queries only add to the JavaScript ones.
            Self::Tsx | Self::TypeScript => {
                let language = if self == Self::Tsx {
                    tree_sitter_typescript::LANGUAGE_TSX
                } else {
                    tree_sitter_typescript::LANGUAGE_TYPESCRIPT
                };
                let query = [
                    tree_sitter_javascript::HIGHLIGHT_QUERY,
                    tree_sitter_typescript::HIGHLIGHTS_QUERY,
                ];
                (language.into(), query.join("\n"))
            }
            Self::Yaml => (
                tree_sitter_yaml::LANGUAGE.into(),
                tree_sitter_yaml::HIGHLIGHTS_QUERY.to_owned(),
            ),
        };
        let query = Query::new(&language, &query).expect("bundled queries match their grammars");
        (language, query)
    }
}

/// Asks for the highlighting of a byte range of one version of the text.
pub struct Request {
    pub version: u64,
    pub rope: Rope,
    /// Every change since the previous request.
    pub edits: Vec<ByteEdit>,
    pub range: Range<usize>,
}

pub struct Highlights {
    pub version: u64,
    /// Later spans take priority over earlier ones.
    pub spans: Vec<(Range<usize>, Kind)>,
}

impl Highlights {
    /// Keeps the colours roughly in place until new ones arrive.
    pub fn adjust(&mut self, edit: &ByteEdit) {
        let shift = |at: usize| {
            if at >= edit.old_end {
                at - edit.old_end + edit.new_end
            } else {
                at.min(edit.start)
            }
        };
        for (span, _) in &mut self.spans {
            *span = shift(span.start)..shift(span.end);
        }
    }
}

/// Starts the thread. It ends when the returned sender is dropped.
pub fn spawn(language: Language, respond: impl Fn(Highlights) + Send + 'static) -> Sender<Request> {
    let (sender, receiver) = channel();
    thread::spawn(move || Worker::new(language).run(&receiver, respond));
    sender
}

struct Worker {
    parser: Parser,
    query: Query,
    kinds: Vec<Option<Kind>>,
    tree: Option<Tree>,
}

impl Worker {
    fn new(language: Language) -> Self {
        let (language, query) = language.load();
        let mut parser = Parser::new();
        parser
            .set_language(&language)
            .expect("bundled grammars match the library");
        let names = query.capture_names().iter();
        let kinds = names.map(|name| Kind::from_capture(name)).collect();
        Self {
            parser,
            query,
            kinds,
            tree: None,
        }
    }

    fn run(&mut self, requests: &Receiver<Request>, respond: impl Fn(Highlights)) {
        while let Ok(first) = requests.recv() {
            // Skip to the newest request, but keep every change on the way.
            let mut latest = first;
            let mut changed = self.edit(&latest.edits);
            while let Ok(next) = requests.try_recv() {
                changed |= self.edit(&next.edits);
                latest = next;
            }
            if changed || self.tree.is_none() {
                self.parse(&latest.rope);
            }
            respond(Highlights {
                version: latest.version,
                spans: self.spans(&latest.rope, latest.range),
            });
        }
    }

    fn edit(&mut self, edits: &[ByteEdit]) -> bool {
        let point = |p: glyphed_core::Point| Point::new(p.row, p.column);
        if let Some(tree) = &mut self.tree {
            for e in edits {
                tree.edit(&InputEdit {
                    start_byte: e.start,
                    old_end_byte: e.old_end,
                    new_end_byte: e.new_end,
                    start_position: point(e.start_point),
                    old_end_position: point(e.old_end_point),
                    new_end_position: point(e.new_end_point),
                });
            }
        }
        !edits.is_empty()
    }

    fn parse(&mut self, rope: &Rope) {
        let mut read = |byte: usize, _: Point| {
            if byte >= rope.len_bytes() {
                return &[][..];
            }
            let (chunk, start, ..) = rope.chunk_at_byte(byte);
            &chunk.as_bytes()[byte - start..]
        };
        self.tree = self
            .parser
            .parse_with_options(&mut read, self.tree.as_ref(), None);
    }

    fn spans(&self, rope: &Rope, range: Range<usize>) -> Vec<(Range<usize>, Kind)> {
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        let mut cursor = QueryCursor::new();
        cursor.set_match_limit(1024);
        cursor.set_byte_range(range);
        let text = |node: Node| {
            let bytes = node.start_byte()..node.end_byte().min(rope.len_bytes());
            rope.byte_slice(bytes).chunks().map(str::as_bytes)
        };
        let mut captures = cursor.captures(&self.query, tree.root_node(), text);
        let mut spans = Vec::new();
        while let Some((found, index)) = captures.next() {
            let capture = found.captures()[*index];
            if let Some(kind) = self.kinds[capture.index as usize] {
                spans.push((capture.node.byte_range(), kind));
            }
        }
        spans
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glyphed_core::Buffer;

    fn highlight(worker: &mut Worker, text: &str) -> Vec<(Range<usize>, Kind)> {
        let rope = Rope::from_str(text);
        worker.parse(&rope);
        worker.spans(&rope, 0..text.len())
    }

    #[test]
    fn every_language_highlights_something() {
        for language in Language::ALL {
            let text = match language {
                Language::Bash => "# note\nif true; then echo \"x\"; fi",
                Language::Css => "/* note */ a { color: red; }",
                Language::Html => "<!-- note --><p class=\"x\">y</p>",
                Language::Json => "{\"a\": \"b\", \"c\": 1}",
                Language::Markdown => "# Heading\n\n- item\n\n```\ncode\n```\n",
                Language::Python => "# note\ndef f():\n    return \"x\"\n",
                Language::Rust => "// note\nfn f() -> u8 { 1 }",
                Language::Toml => "# note\n[a]\nb = \"c\"\n",
                Language::Yaml => "# note\na: \"b\"\n",
                Language::JavaScript | Language::Tsx | Language::TypeScript => {
                    "// note\nfunction f() { return \"x\"; }"
                }
            };
            let spans = highlight(&mut Worker::new(language), text);
            assert!(!spans.is_empty(), "{language:?}");
        }
    }

    #[test]
    fn edits_give_the_same_result_as_starting_again() {
        let mut worker = Worker::new(Language::Rust);
        let mut buffer = Buffer::new(Rope::from_str("fn a() { 1 }\nfn b() { \"é\" }\n"));
        worker.parse(buffer.rope());
        for text in ["x", "/", "* ", "\n", "\"", "*/", "fn"] {
            buffer.add_cursor(true);
            buffer.insert(text);
            worker.edit(&buffer.take_edits());
            worker.parse(buffer.rope());
            let rope = buffer.rope();
            let fresh = highlight(&mut Worker::new(Language::Rust), &rope.to_string());
            assert_eq!(worker.spans(rope, 0..rope.len_bytes()), fresh);
        }
    }
}
