//! Syntax highlighting on a background thread.
//!
//! Text is scanned line by line. A small state is kept every few lines, so
//! any part of a file can be coloured without holding a tree of all of it.

mod cache;
pub mod markdown;
mod rules;
mod scan;

use std::ops::Range;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use bark_term_core::{ByteEdit, Rope};
use cache::Cache;

/// Lines scanned before checking for a newer request.
const BATCH: usize = 5_000;

/// What a piece of text is, for choosing its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Comment,
    Constant,
    Emphasis,
    Function,
    Heading,
    Keyword,
    Link,
    Property,
    String,
    Strong,
    Type,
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
    TypeScript,
    Yaml,
}

impl Language {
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
            "ts" | "tsx" => Self::TypeScript,
            "yaml" | "yml" => Self::Yaml,
            _ => return None,
        })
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

#[derive(Default)]
pub struct Highlights {
    pub version: u64,
    /// Later spans take priority over earlier ones.
    pub spans: Vec<(Range<usize>, Kind)>,
    /// A line in the range was too long to colour.
    pub long_line: bool,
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
    thread::spawn(move || run(language, &receiver, respond));
    sender
}

fn run(language: Language, requests: &Receiver<Request>, respond: impl Fn(Highlights)) {
    let mut cache = Cache::new(language);
    let mut waiting = None;
    while let Some(mut latest) = waiting.take().or_else(|| requests.recv().ok()) {
        cache.edit(&latest.edits);
        // Skip to the newest request, but keep every change on the way.
        while let Ok(next) = requests.try_recv() {
            cache.edit(&next.edits);
            latest = next;
        }
        let first = latest.rope.byte_to_line(latest.range.start);
        while waiting.is_none() && !cache.advance(&latest.rope, first, BATCH) {
            waiting = requests.try_recv().ok();
        }
        if waiting.is_none() {
            let mut highlights = cache.highlight(&latest.rope, latest.range);
            highlights.version = latest.version;
            respond(highlights);
        }
    }
}
