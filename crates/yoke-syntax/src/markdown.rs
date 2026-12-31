//! Markdown as a tree of blocks, with labels in place of what a terminal
//! cannot show.

mod apart;
mod html;

use std::iter::Peekable;
use std::ops::Range;

use pulldown_cmark::{
    Alignment, CodeBlockKind, Event, HeadingLevel, LinkType, OffsetIter, Options, Parser, Tag,
    TagEnd,
};

/// Blocks nested deeper than this are not shown, so that no text can use up
/// the stack.
const DEEPEST: usize = 32;

/// What GitHub and most other programs know.
const COMMON: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS);

const DIAGRAMS: [&str; 7] = [
    "mermaid", "plantuml", "puml", "dot", "graphviz", "d2", "ditaa",
];

pub use apart::{apart, quoted};
pub use html::{escaped, html};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub blocks: Vec<Block>,
    /// The addresses that links go to.
    pub links: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// Where it starts in the source, counting from 0.
    pub line: usize,
    pub kind: BlockKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Heading(u8, Text),
    Paragraph(Text),
    Quote(Vec<Block>),
    List {
        /// The first number, unless it has bullets.
        start: Option<u64>,
        items: Vec<Item>,
    },
    Code(String),
    Table {
        columns: Vec<Align>,
        /// The first row is the heading.
        rows: Vec<Vec<Text>>,
    },
    Rule,
    /// A label for something that cannot be shown.
    Placeholder(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Whether a task is done, if it is one.
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

pub type Text = Vec<Span>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// A line feed on its own is a line break.
    pub text: String,
    pub look: Look,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub struck: bool,
    pub code: bool,
    pub placeholder: bool,
    /// A number in `Page::links`.
    pub link: Option<usize>,
}

pub fn parse(source: &str) -> Page {
    parse_as(source, false)
}

/// The same, but single line breaks are kept, where Markdown has a space.
pub fn parse_lines(source: &str) -> Page {
    parse_as(source, true)
}

fn parse_as(source: &str, keep_lines: bool) -> Page {
    let options = COMMON
        | Options::ENABLE_MATH
        // Recognised so that they get a label.
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut builder = Builder {
        events: Parser::new_ext(source, options)
            .into_offset_iter()
            .peekable(),
        line_starts: std::iter::once(0)
            .chain(source.match_indices('\n').map(|(i, _)| i + 1))
            .collect(),
        links: Vec::new(),
        keep_lines,
    };
    let blocks = builder.blocks(0);
    Page {
        blocks,
        links: builder.links,
    }
}

struct Builder<'a> {
    events: Peekable<OffsetIter<'a>>,
    line_starts: Vec<usize>,
    links: Vec<String>,
    keep_lines: bool,
}

/// Text being collected, with the styles that are open.
#[derive(Default)]
struct Run {
    start: Option<usize>,
    text: Text,
    looks: Vec<Look>,
    /// Where the text of each open image starts, and its address.
    images: Vec<(usize, String)>,
}

impl Run {
    fn look(&self) -> Look {
        self.looks.last().copied().unwrap_or_default()
    }

    fn push(&mut self, text: &str, look: Look) {
        if text.is_empty() {
            return;
        }
        match self.text.last_mut() {
            Some(last) if last.look == look && text != "\n" && last.text != "\n" => {
                last.text.push_str(text);
            }
            _ => self.text.push(Span {
                text: text.to_owned(),
                look,
            }),
        }
    }

    fn placeholder(&mut self, label: &str) {
        let look = Look {
            placeholder: true,
            ..self.look()
        };
        self.push(label, look);
    }
}

impl<'a> Builder<'a> {
    fn line(&self, range: &Range<usize>) -> usize {
        self.line_starts
            .partition_point(|&start| start <= range.start)
            - 1
    }

    /// Reads blocks up to the end of what holds them.
    fn blocks(&mut self, depth: usize) -> Vec<Block> {
        let mut blocks = Vec::new();
        let mut run = Run::default();
        while let Some((event, range)) = self.events.next() {
            let Some(event) = self.inline(event, &range, &mut run) else {
                continue;
            };
            // Text directly in a list item has no paragraph of its own.
            self.finish(&mut run, &mut blocks);
            let line = self.line(&range);
            let kind = match event {
                Event::End(_) => return blocks,
                Event::Rule => BlockKind::Rule,
                Event::Start(tag) => self.block(tag, depth),
                _ => continue,
            };
            blocks.push(Block { line, kind });
        }
        self.finish(&mut run, &mut blocks);
        blocks
    }

    fn finish(&self, run: &mut Run, blocks: &mut Vec<Block>) {
        let run = std::mem::take(run);
        if !run.text.is_empty() {
            let start = run.start.unwrap_or(0);
            blocks.push(Block {
                line: self.line(&(start..start)),
                kind: BlockKind::Paragraph(run.text),
            });
        }
    }

    fn block(&mut self, tag: Tag<'a>, depth: usize) -> BlockKind {
        if depth >= DEEPEST {
            self.skip();
            return BlockKind::Placeholder("[unsupported: deep nesting]".into());
        }
        match tag {
            Tag::Paragraph => {
                let text = self.text();
                // A display formula stands in a paragraph of its own.
                match &text[..] {
                    [only] if only.look.placeholder && only.look.link.is_none() => {
                        BlockKind::Placeholder(only.text.clone())
                    }
                    _ => BlockKind::Paragraph(text),
                }
            }
            Tag::Heading { level, .. } => {
                let level = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                };
                BlockKind::Heading(level, self.text())
            }
            Tag::BlockQuote(_) => BlockKind::Quote(self.blocks(depth + 1)),
            Tag::CodeBlock(kind) => {
                let mut code = String::new();
                for (event, _) in self.events.by_ref() {
                    match event {
                        Event::Text(text) => code.push_str(&text),
                        Event::End(_) => break,
                        _ => {}
                    }
                }
                let language = match &kind {
                    CodeBlockKind::Fenced(info) => info.split([' ', ',', '{']).next(),
                    CodeBlockKind::Indented => None,
                };
                let language = language.unwrap_or("").to_lowercase();
                if DIAGRAMS.contains(&&*language) {
                    BlockKind::Placeholder(format!("[diagram: {language}]"))
                } else if language == "math" {
                    BlockKind::Placeholder("[math]".into())
                } else {
                    BlockKind::Code(code)
                }
            }
            Tag::List(start) => self.list(start, depth),
            Tag::Table(alignments) => self.table(&alignments),
            Tag::HtmlBlock => self.label("[html]"),
            Tag::FootnoteDefinition(_) => self.label("[unsupported: footnote]"),
            Tag::MetadataBlock(_) => self.label("[unsupported: metadata]"),
            _ => self.label("[unsupported: element]"),
        }
    }

    fn label(&mut self, label: &str) -> BlockKind {
        self.skip();
        BlockKind::Placeholder(label.into())
    }

    /// Passes over everything up to the end of the current block.
    fn skip(&mut self) {
        let mut open = 1;
        while open > 0
            && let Some((event, _)) = self.events.next()
        {
            match event {
                Event::Start(_) => open += 1,
                Event::End(_) => open -= 1,
                _ => {}
            }
        }
    }

    fn list(&mut self, start: Option<u64>, depth: usize) -> BlockKind {
        let mut items = Vec::new();
        while let Some((Event::Start(Tag::Item), _)) = self.events.next() {
            let mut task = None;
            if let Some((Event::TaskListMarker(done), _)) = self.events.peek() {
                task = Some(*done);
                self.events.next();
            }
            let mut blocks = self.blocks(depth + 1);
            // In a list with space between its items, the mark is in a paragraph.
            if task.is_none()
                && let Some(Block {
                    kind: BlockKind::Paragraph(text),
                    ..
                }) = blocks.first_mut()
                && let Some(first) = text.first()
                && first.look.placeholder
                && matches!(&*first.text, TASK_DONE | TASK_OPEN)
            {
                task = Some(first.text == TASK_DONE);
                text.remove(0);
            }
            items.push(Item { task, blocks });
        }
        BlockKind::List { start, items }
    }

    fn table(&mut self, alignments: &[Alignment]) -> BlockKind {
        let columns = alignments.iter().map(|alignment| match alignment {
            Alignment::Center => Align::Centre,
            Alignment::Right => Align::Right,
            Alignment::Left | Alignment::None => Align::Left,
        });
        let mut rows = Vec::new();
        while let Some((event, _)) = self.events.next() {
            match event {
                Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
                Event::Start(Tag::TableCell) => {
                    let text = self.text();
                    if let Some(row) = rows.last_mut() {
                        row.push(text);
                    }
                }
                Event::End(TagEnd::Table) => break,
                _ => {}
            }
        }
        BlockKind::Table {
            columns: columns.collect(),
            rows,
        }
    }

    /// Reads the text of a block, up to its end.
    fn text(&mut self) -> Text {
        let mut run = Run::default();
        while let Some((event, range)) = self.events.next() {
            if let Some(Event::End(_)) = self.inline(event, &range, &mut run) {
                break;
            }
        }
        run.text
    }

    /// Uses an event that is part of a line of text, or gives it back.
    fn inline(
        &mut self,
        event: Event<'a>,
        range: &Range<usize>,
        run: &mut Run,
    ) -> Option<Event<'a>> {
        let mut look = run.look();
        match event {
            Event::Text(text) => run.push(&text, look),
            Event::Code(code) => run.push(&code, Look { code: true, ..look }),
            // The tags are dropped. The text between them is separate.
            Event::InlineHtml(_) | Event::Html(_) => {}
            Event::InlineMath(_) | Event::DisplayMath(_) => run.placeholder("[math]"),
            Event::FootnoteReference(_) => run.placeholder("[unsupported: footnote]"),
            Event::SoftBreak if !self.keep_lines => run.push(" ", look),
            Event::SoftBreak | Event::HardBreak => run.push("\n", Look::default()),
            Event::TaskListMarker(done) => {
                // Kept apart from the text, for `list` to find.
                let look = Look {
                    placeholder: true,
                    ..look
                };
                run.push(if done { TASK_DONE } else { TASK_OPEN }, look);
            }
            Event::Start(Tag::Emphasis) => {
                look.italic = true;
                run.looks.push(look);
            }
            Event::Start(Tag::Strong) => {
                look.bold = true;
                run.looks.push(look);
            }
            Event::Start(Tag::Strikethrough) => {
                look.struck = true;
                run.looks.push(look);
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) => {
                look.link = Some(self.links.len());
                self.links.push(whole_address(link_type, &dest_url));
                run.looks.push(look);
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                run.images.push((run.text.len(), dest_url.into_string()));
                // Keeps its description from joining the text before it.
                look.code = !look.code;
                run.looks.push(look);
            }
            Event::End(
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link,
            ) => {
                run.looks.pop();
            }
            Event::End(TagEnd::Image) => {
                run.looks.pop();
                // An image inside another's description only adds its words.
                if let Some((start, path)) = run.images.pop()
                    && run.images.is_empty()
                {
                    let words = run.text.drain(start..).map(|span| span.text);
                    let words: String = words.collect();
                    let words = words.trim().replace('\n', " ");
                    let space = if words.is_empty() { "" } else { " " };
                    run.placeholder(&format!("[image: {words}{space}({path})]"));
                }
            }
            other => return Some(other),
        }
        run.start.get_or_insert(range.start);
        None
    }
}

const TASK_DONE: &str = "[x]";
const TASK_OPEN: &str = "[ ]";

/// Whether a link with this scheme may be followed. Others could make the
/// desktop run any program.
pub fn is_web(scheme: &str) -> bool {
    let known = ["http", "https", "mailto"];
    known.iter().any(|name| scheme.eq_ignore_ascii_case(name))
}

/// Where a link goes. An address for mail has no scheme of its own.
fn whole_address(kind: LinkType, address: &str) -> String {
    match kind {
        LinkType::Email => format!("mailto:{address}"),
        _ => address.to_owned(),
    }
}

#[cfg(test)]
mod tests;
