use super::*;

fn plain(text: &Text) -> String {
    text.iter().map(|span| &*span.text).collect()
}

/// A short form of the model, to compare in tests.
fn outline(blocks: &[Block]) -> String {
    let one = |block: &Block| match &block.kind {
        BlockKind::Heading(level, text) => format!("h{level}({})", plain(text)),
        BlockKind::Paragraph(text) => format!("p({})", plain(text)),
        BlockKind::Quote(blocks) => format!("quote({})", outline(blocks)),
        BlockKind::List { start, items } => {
            let mark = |item: &Item| match item.task {
                Some(true) => "done ",
                Some(false) => "todo ",
                None => "",
            };
            let items = items
                .iter()
                .map(|i| format!("{}{}", mark(i), outline(&i.blocks)));
            let items: Vec<_> = items.collect();
            let start = start.map_or(String::new(), |n| n.to_string());
            format!("list{start}[{}]", items.join("; "))
        }
        BlockKind::Code(text) => format!("code({text})"),
        BlockKind::Table { rows, .. } => {
            let rows = rows
                .iter()
                .map(|r| r.iter().map(plain).collect::<Vec<_>>().join("|"));
            format!("table({})", rows.collect::<Vec<_>>().join(" / "))
        }
        BlockKind::Rule => "rule".into(),
        BlockKind::Placeholder(label) => label.clone(),
    };
    blocks.iter().map(one).collect::<Vec<_>>().join(" ")
}

fn of(source: &str) -> String {
    outline(&parse(source).blocks)
}

#[test]
fn blocks() {
    assert_eq!(
        of("# One\n\ntwo\nthree  \nfour\n\n---\n"),
        "h1(One) p(two three\nfour) rule"
    );
    assert_eq!(of("> a\n> > b\n"), "quote(p(a) quote(p(b)))");
    assert_eq!(of("3. a\n   - b\n4. c\n"), "list3[p(a) list[p(b)]; p(c)]");
    assert_eq!(
        of("- [x] a\n- [ ] b\n- c\n"),
        "list[done p(a); todo p(b); p(c)]"
    );
    assert_eq!(of("- [x] a\n\n- [ ] b\n"), "list[done p(a); todo p(b)]");
    assert_eq!(of("- `[x]` a\n"), "list[p([x] a)]");
    assert_eq!(of("```rust\nlet a;\n```\n"), "code(let a;\n)");
    assert_eq!(of("|a|b|\n|-|:-:|\n|1|**2**|\n"), "table(a|b / 1|2)");
}

#[test]
fn placeholders() {
    for (source, expected) in [
        ("![a *cat*](cat.png)", "[image: a cat (cat.png)]"),
        ("![](x.png)", "[image: (x.png)]"),
        ("```mermaid\ngraph\n```", "[diagram: mermaid]"),
        ("```dot\ngraph\n```", "[diagram: dot]"),
        ("$$x^2$$", "[math]"),
        ("<div>\nhello\n</div>", "[html]"),
        ("---\ntitle: x\n---\n", "[unsupported: metadata]"),
        (
            "see `a` ![b](c) $x$ on",
            "p(see a [image: b (c)] [math] on)",
        ),
        ("a <b>bold</b> word", "p(a bold word)"),
        (
            "a[^1]\n\n[^1]: note",
            "p(a[unsupported: footnote]) [unsupported: footnote]",
        ),
    ] {
        assert_eq!(of(source), expected, "{source}");
    }
}

#[test]
fn looks_and_links() {
    let page = parse("**a *b*** ~~c~~ `d` [e **f**](g.md) <https://h.i>");
    assert_eq!(page.links, ["g.md", "https://h.i"]);
    let BlockKind::Paragraph(text) = &page.blocks[0].kind else {
        panic!("not a paragraph");
    };
    let look = |wanted: &str| text.iter().find(|s| s.text == wanted).unwrap().look;
    let none = Look::default();
    assert_eq!(look("a "), Look { bold: true, ..none });
    let both = Look {
        bold: true,
        italic: true,
        ..none
    };
    assert_eq!(look("b"), both);
    assert_eq!(
        look("c"),
        Look {
            struck: true,
            ..none
        }
    );
    assert_eq!(look("d"), Look { code: true, ..none });
    assert_eq!((look("e ").link, look("f").link), (Some(0), Some(0)));
    assert_eq!(look("https://h.i").link, Some(1));
}

#[test]
fn blocks_know_their_lines() {
    let page = parse("# a\n\nb\nc\n\n- d\n\n  e\n");
    let lines: Vec<_> = page.blocks.iter().map(|b| b.line).collect();
    assert_eq!(lines, [0, 2, 5]);
    let BlockKind::List { items, .. } = &page.blocks[2].kind else {
        panic!("not a list");
    };
    assert_eq!(items[0].blocks[1].line, 7);
}

#[test]
fn hostile_nesting_is_survived() {
    for source in [
        ">".repeat(50_000) + "a",
        "- ".repeat(5_000) + "a",
        "*a ".repeat(20_000) + &"b*".repeat(20_000),
        "![".repeat(20_000) + "a" + &"](b)".repeat(20_000),
        "[".repeat(50_000),
    ] {
        parse(&source);
    }
    assert!(of(&(">".repeat(100) + "a")).contains("[unsupported: deep nesting]"));
}

/// The text of some HTML, without white space.
fn html_text(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        let end = rest[start..]
            .find('>')
            .map_or(rest.len(), |end| start + end + 1);
        rest = &rest[end..];
    }
    text.push_str(rest);
    let text = text.replace("&lt;", "<").replace("&gt;", ">");
    let text = text.replace("&quot;", "\"").replace("&amp;", "&");
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn model_text(blocks: &[Block], text: &mut String) {
    for block in blocks {
        match &block.kind {
            BlockKind::Heading(_, t) | BlockKind::Paragraph(t) => text.push_str(&plain(t)),
            BlockKind::Quote(blocks) => model_text(blocks, text),
            BlockKind::List { items, .. } => {
                for item in items {
                    if let Some(done) = item.task {
                        text.push_str(if done { TASK_DONE } else { TASK_OPEN });
                    }
                    model_text(&item.blocks, text);
                }
            }
            BlockKind::Code(code) => text.push_str(code),
            BlockKind::Placeholder(label) => text.push_str(label),
            BlockKind::Table { rows, .. } => {
                rows.iter()
                    .flatten()
                    .for_each(|cell| text.push_str(&plain(cell)));
            }
            BlockKind::Rule => {}
        }
    }
}

/// Every CommonMark example keeps all of its text, and has as many blocks of
/// each kind as its expected HTML.
#[test]
fn commonmark_examples() {
    let spec = include_str!("../../testdata/commonmark-spec.txt");
    let fence = "`".repeat(32);
    let mut checked = 0;
    for example in spec.split(&format!("{fence} example\n")).skip(1) {
        let example = example.split(&format!("\n{fence}\n")).next().unwrap();
        let (source, html) = example.split_once("\n.\n").unwrap_or((example, ""));
        let source = source.strip_suffix("\n.").unwrap_or(source);
        let source = source.replace('→', "\t");
        let html = html.replace('→', "\t");
        // `html_text` does not understand every tag that these contain.
        if Parser::new(&source).any(|event| matches!(event, Event::InlineHtml(_))) {
            continue;
        }
        let page = parse(&source);
        let mut text = String::new();
        model_text(&page.blocks, &mut text);
        // These have labels instead of their contents.
        if ["[html]", "[image: ", "[unsupported: ", "[math]"]
            .iter()
            .any(|p| text.contains(p))
        {
            continue;
        }
        let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert_eq!(text, html_text(&html), "{source}");
        let outline = outline(&page.blocks);
        for (tag, name) in [
            ("<blockquote>", "quote("),
            ("<pre>", "code("),
            ("<hr />", "rule"),
        ] {
            let count = html.matches(tag).count();
            assert!(
                outline.matches(name).count() >= count,
                "{source}\n{outline}"
            );
        }
        checked += 1;
    }
    assert!(checked > 520, "{checked}");
}
