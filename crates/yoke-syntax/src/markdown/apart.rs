//! Markdown that other Markdown can follow. A message can leave something open
//! that would swallow all that comes after it.

use std::collections::BTreeSet;
use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};

use super::COMMON;

/// The same text, but nothing in it reaches beyond its end, and HTML in it is
/// shown as text.
pub fn apart(source: &str) -> String {
    let mut text = longer_rules(&without_html(source.to_owned()));
    if let Some(fence) = open_fence(&text) {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text += &fence;
    }
    text
}

/// The same as a quote, which ends by itself. Its line breaks are kept.
pub fn quoted(source: &str) -> String {
    let lines = source.trim_end().split('\n').map(|line| match line {
        "" => ">".to_owned(),
        line => format!("> {line}"),
    });
    // Only now, as the marks can change what the rest means.
    let text = longer_rules(&without_html(lines.collect::<Vec<_>>().join("\n")));
    let breaks = Parser::new_ext(&text, COMMON).into_offset_iter();
    let breaks = breaks.filter(|(event, _)| matches!(event, Event::SoftBreak));
    let breaks = breaks.map(|(_, range)| range.start).collect();
    insert(&text, &breaks, "  ")
}

/// Escapes until there is no HTML, as what was inside it is Markdown then.
fn without_html(mut text: String) -> String {
    loop {
        let mut places = BTreeSet::new();
        // Some programs know more kinds of Markdown than others.
        for options in [
            COMMON,
            COMMON | Options::ENABLE_MATH | Options::ENABLE_FOOTNOTES,
        ] {
            for (event, range) in Parser::new_ext(&text, options).into_offset_iter() {
                if matches!(event, Event::Html(_) | Event::InlineHtml(_)) {
                    places.extend(unescaped(&text, range));
                }
            }
        }
        if places.is_empty() {
            return text;
        }
        text = insert(&text, &places, "\\");
    }
}

/// Where `<` is not escaped yet. A second mark would undo the first.
fn unescaped(text: &str, range: Range<usize>) -> impl Iterator<Item = usize> {
    let start = range.start;
    let places = text[range].match_indices('<').map(move |(i, _)| start + i);
    places.filter(|&at| {
        let before = &text[..at];
        (before.len() - before.trim_end_matches('\\').len()).is_multiple_of(2)
    })
}

/// Three dashes can begin metadata, which goes on to the next three. Four are
/// only a line.
fn longer_rules(text: &str) -> String {
    let rules = Parser::new_ext(text, COMMON).into_offset_iter();
    let rules = rules.filter(|(event, _)| matches!(event, Event::Rule));
    let ends = rules.filter_map(|(_, range)| {
        let rule = text[range.clone()].trim_end();
        let end = range.start + rule.len();
        let next = text[end..].split('\n').nth(1);
        (rule == "---" && next.is_some_and(|line| !line.trim().is_empty())).then_some(end)
    });
    insert(text, &ends.collect(), "-")
}

/// What closes a code block that is still open at the end.
fn open_fence(text: &str) -> Option<String> {
    let probe = format!("{text}\n\nx");
    let mut depth = 0;
    let mut last = None;
    for (event, range) in Parser::new_ext(&probe, COMMON).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_)))
                if depth == 0 && range.end == probe.len() =>
            {
                last = Some(range.start);
            }
            _ => {}
        }
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
    }
    let fence = probe[last?..].trim_start();
    let mark = fence.chars().next()?;
    Some(fence.chars().take_while(|c| *c == mark).collect())
}

fn insert(text: &str, places: &BTreeSet<usize>, what: &str) -> String {
    let mut result = String::with_capacity(text.len() + places.len() * what.len());
    let mut from = 0;
    for &at in places {
        result += &text[from..at];
        result += what;
        from = at;
    }
    result + &text[from..]
}

#[cfg(test)]
mod tests {
    use super::super::{Block, BlockKind, parse};
    use super::*;

    /// The words of the blocks at the top, and what kind they are.
    fn blocks(source: &str) -> Vec<String> {
        let words = |text: &super::super::Text| {
            let words = text.iter().map(|span| span.text.as_str());
            words.collect::<String>()
        };
        let show = |block: Block| match block.kind {
            BlockKind::Heading(_, text) => format!("# {}", words(&text)),
            BlockKind::Paragraph(text) => words(&text),
            BlockKind::Quote(blocks) => match &blocks[..] {
                [
                    Block {
                        kind: BlockKind::Paragraph(text),
                        ..
                    },
                ] => format!("> {}", words(text)),
                _ => ">".into(),
            },
            BlockKind::Code(code) => format!("code {code}"),
            other => format!("{other:?}"),
        };
        parse(source).blocks.into_iter().map(show).collect()
    }

    /// All that a message could leave open, and combinations.
    const OPEN: [&str; 24] = [
        "```rust\nlet a = 1;",
        "```rust\nlet a = 1;\n",
        "```",
        "~~~~\n```\n~~~",
        "  ```\ncode",
        "<!-- a",
        "a\n\n<!--",
        "<pre>",
        "<pre>\n```\ncode",
        "<script>\n<style>\n<!--",
        "<textarea>\n\n<!--\n\n```",
        "<?php",
        "<!DOCTYPE",
        "<![CDATA[",
        "<div>\n<pre>",
        "<pre>\n\\<!-- \\\\<b>",
        "- ```\n  code",
        "> ```\n> code",
        "- <pre>",
        "$$\na <b",
        "[^1]: <pre>",
        "---\nrule",
        "> ---\n> a\n\n> ---\n> b",
        "a <b>`c` <!-- d",
    ];

    #[test]
    fn nothing_reaches_the_next_message() {
        for open in OPEN {
            for message in [apart(open), quoted(open)] {
                let text = format!("{message}\n\n## You\n\n> why?\n\n---\n");
                let blocks = blocks(&text);
                let end = &blocks[blocks.len().saturating_sub(3)..];
                assert_eq!(end, ["# You", "> why?", "Rule"], "{open:?}: {text}");
                let mut events = Parser::new_ext(&text, Options::all());
                let html = |e: Event| matches!(e, Event::Html(_) | Event::InlineHtml(_));
                assert!(!events.any(html), "{open:?}: {text}");
            }
            assert_eq!(apart(&apart(open)), apart(open), "{open:?}");
        }
    }

    #[test]
    fn html_is_shown_as_text() {
        for (source, expected) in [
            ("Vec<String> and a < b", "Vec\\<String> and a < b"),
            ("`Vec<String>` <https://a.b>", "`Vec<String>` <https://a.b>"),
            ("```\n<pre>\n```", "```\n<pre>\n```"),
            ("a<br>b", "a\\<br>b"),
            ("\\<b>", "\\<b>"),
        ] {
            assert_eq!(apart(source), expected);
        }
        assert_eq!(blocks(&apart("Vec<String>")), ["Vec<String>"]);
    }

    #[test]
    fn what_is_closed_stays_as_it_is() {
        for source in [
            "",
            "# a\n\n- b\n\n```\nc\n```",
            "```\nc\n```\n",
            "    code",
            "$$\na\n$$",
            "a\n---\nb",
            "a\n\n---\n\nb",
        ] {
            assert_eq!(apart(source), source);
        }
        assert_eq!(apart("````md\n```"), "````md\n```\n````");
    }

    #[test]
    fn a_quote_keeps_its_lines() {
        assert_eq!(quoted("a\nb\n\nc\n"), "> a  \n> b\n>\n> c");
        // Not in code.
        assert_eq!(quoted("```\na\nb\n```"), "> ```\n> a\n> b\n> ```");
        assert_eq!(quoted("\t<pre>"), "> \t\\<pre>");
    }

    #[test]
    fn commonmark_examples_stay_apart() {
        let spec = include_str!("../../testdata/commonmark-spec.txt");
        let fence = "`".repeat(32);
        for example in spec.split(&format!("{fence} example\n")).skip(1) {
            let source = example.split("\n.\n").next().unwrap().replace('→', "\t");
            for message in [apart(&source), quoted(&source)] {
                let blocks = blocks(&format!("{message}\n\n## You\n\n> why?\n"));
                assert!(
                    blocks.ends_with(&["# You".into(), "> why?".into()]),
                    "{source}"
                );
            }
        }
    }
}
