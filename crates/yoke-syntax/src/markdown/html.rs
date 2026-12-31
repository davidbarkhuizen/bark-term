//! Markdown as HTML in which nothing but the Markdown has an effect. What a
//! browser would act on or load is shown as text.

use std::collections::BTreeSet;

use pulldown_cmark::{
    Alignment, CodeBlockKind, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd,
};

use super::COMMON;

/// With formulas only so that nothing in them is taken for Markdown.
const OPTIONS: Options = COMMON.union(Options::ENABLE_MATH);

pub fn html(source: &str) -> String {
    let source = with_definitions(source.to_owned());
    let mut writer = Writer::default();
    for (event, range) in Parser::new_ext(&source, OPTIONS).into_offset_iter() {
        // `\(` and `\[` begin a formula more often than they escape something.
        let formula = matches!(&event, Event::Text(text) if text.starts_with(['(', ')', '[', ']']))
            && source[..range.start].ends_with('\\');
        if formula {
            writer.html.push('\\');
        }
        writer.event(event);
    }
    writer.html
}

/// Text for between tags or in an attribute.
pub fn escaped(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => safe += "&amp;",
            '<' => safe += "&lt;",
            '>' => safe += "&gt;",
            '"' => safe += "&quot;",
            '\'' => safe += "&#39;",
            c => safe.push(c),
        }
    }
    safe
}

/// Definitions such as `[1]: https://a.b` are not shown. Those of footnotes,
/// and those that no link uses, become text so that they are not lost.
fn with_definitions(mut source: String) -> String {
    loop {
        let parser = Parser::new_ext(&source, OPTIONS);
        let definitions = parser.reference_definitions().iter();
        let definitions: Vec<_> = definitions
            .map(|(label, link)| (label.to_owned(), link.dest.to_string(), link.span.start))
            .collect();
        let used = parser.filter_map(|event| match event {
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                Some(dest_url.into_string())
            }
            _ => None,
        });
        let used: BTreeSet<_> = used.collect();
        let lost = definitions
            .iter()
            .filter(|(label, address, _)| label.starts_with('^') || !used.contains(address));
        let places = lost.filter_map(|(_, _, start)| Some(start + source[*start..].find('[')?));
        let places: BTreeSet<_> = places.collect();
        if places.is_empty() {
            return source;
        }
        for at in places.into_iter().rev() {
            // Unlike `\[`, this is shown as only the bracket.
            source.replace_range(at..=at, "&#91;");
        }
    }
}

/// Whether a browser may go there.
fn is_safe(address: &str) -> bool {
    let scheme = address.split_once(':').map(|(scheme, _)| scheme);
    scheme.is_some_and(|scheme| {
        let known = ["http", "https", "mailto"];
        known.iter().any(|name| scheme.eq_ignore_ascii_case(name))
    })
}

#[derive(Default)]
struct Writer {
    html: String,
    /// What ends each open link and image.
    ends: Vec<String>,
    /// How many of those are links in the HTML, which cannot be nested.
    links: usize,
    columns: Vec<Alignment>,
    /// The next cell, and whether it is in the heading.
    column: usize,
    heading: bool,
}

impl Writer {
    fn event(&mut self, event: Event) {
        match event {
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                self.html += &escaped(&text);
            }
            Event::Code(code) => self.html += &format!("<code>{}</code>", escaped(&code)),
            Event::InlineMath(text) => self.html += &format!("${}$", escaped(&text)),
            Event::DisplayMath(text) => {
                self.html += &format!("<span class=\"source\">$${}$$</span>", escaped(&text));
            }
            // Not asked for, but it would be its source.
            Event::FootnoteReference(name) => self.html += &format!("[^{}]", escaped(&name)),
            Event::SoftBreak | Event::HardBreak => self.html += "<br>\n",
            Event::Rule => self.html += "<hr>\n",
            Event::TaskListMarker(done) => {
                self.html += if done { "☑ " } else { "☐ " };
            }
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph => self.html += "<p>",
            Tag::Heading { level, .. } => self.html += &format!("<{}>", name(level)),
            Tag::BlockQuote(_) => self.html += "<blockquote>\n",
            Tag::CodeBlock(kind) => {
                if let CodeBlockKind::Fenced(language) = kind
                    && !language.trim().is_empty()
                {
                    let language = escaped(language.trim());
                    self.html += &format!("<div class=\"language\">{language}</div>");
                }
                self.html += "<pre><code>";
            }
            Tag::HtmlBlock => self.html += "<p class=\"source\">",
            Tag::List(None) => self.html += "<ul>\n",
            Tag::List(Some(start)) => self.html += &format!("<ol start=\"{start}\">\n"),
            Tag::Item => self.html += "<li>",
            Tag::Table(columns) => {
                self.columns = columns;
                self.html += "<div class=\"table\"><table>\n";
            }
            Tag::TableHead | Tag::TableRow => {
                self.heading = matches!(tag, Tag::TableHead);
                self.column = 0;
                self.html += "<tr>";
            }
            Tag::TableCell => {
                let class = match self.columns.get(self.column) {
                    Some(Alignment::Center) => " class=\"centre\"",
                    Some(Alignment::Right) => " class=\"right\"",
                    _ => "",
                };
                self.column += 1;
                self.html += &format!("<{}{class}>", self.cell());
            }
            Tag::Emphasis => self.html += "<em>",
            Tag::Strong => self.html += "<strong>",
            Tag::Strikethrough => self.html += "<del>",
            Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            } => self.link(link_type, &dest_url, &title),
            Tag::Image {
                dest_url, title, ..
            } => {
                // Loading it could tell a stranger what is in the address.
                let end = if is_safe(&dest_url) && self.links == 0 {
                    let address = escaped(&dest_url);
                    format!(
                        " (image: <a href=\"{address}\">{address}</a>{})",
                        titled(&title)
                    )
                } else {
                    format!(" (image: {}{})", escaped(&dest_url), titled(&title))
                };
                self.ends.push(end);
            }
            // Not asked for.
            _ => {}
        }
    }

    fn link(&mut self, kind: LinkType, address: &str, title: &str) {
        let address = match kind {
            LinkType::Email => format!("mailto:{address}"),
            _ => address.to_owned(),
        };
        if is_safe(&address) && self.links == 0 {
            self.links += 1;
            self.html += &format!("<a href=\"{}\">", escaped(&address));
            self.ends.push(format!(
                "</a>{}",
                if title.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", escaped(title))
                }
            ));
            return;
        }
        self.ends.push(match kind {
            // Its words are the address.
            LinkType::Autolink | LinkType::Email => String::new(),
            _ => format!(" ({}{})", escaped(&address), titled(title)),
        });
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::HtmlBlock => self.html += "</p>\n",
            TagEnd::Heading(level) => self.html += &format!("</{}>\n", name(level)),
            TagEnd::BlockQuote(_) => self.html += "</blockquote>\n",
            TagEnd::CodeBlock => self.html += "</code></pre>\n",
            TagEnd::List(false) => self.html += "</ul>\n",
            TagEnd::List(true) => self.html += "</ol>\n",
            TagEnd::Item => self.html += "</li>\n",
            TagEnd::Table => self.html += "</table></div>\n",
            TagEnd::TableHead | TagEnd::TableRow => self.html += "</tr>\n",
            TagEnd::TableCell => self.html += &format!("</{}>", self.cell()),
            TagEnd::Emphasis => self.html += "</em>",
            TagEnd::Strong => self.html += "</strong>",
            TagEnd::Strikethrough => self.html += "</del>",
            TagEnd::Link | TagEnd::Image => {
                let end = self.ends.pop().unwrap_or_default();
                self.links -= usize::from(end.starts_with("</a>"));
                self.html += &end;
            }
            _ => {}
        }
    }

    fn cell(&self) -> &'static str {
        if self.heading { "th" } else { "td" }
    }
}

fn titled(title: &str) -> String {
    match title {
        "" => String::new(),
        title => format!(", {}", escaped(title)),
    }
}

fn name(level: HeadingLevel) -> &'static str {
    match level {
        HeadingLevel::H1 => "h1",
        HeadingLevel::H2 => "h2",
        HeadingLevel::H3 => "h3",
        HeadingLevel::H4 => "h4",
        HeadingLevel::H5 => "h5",
        HeadingLevel::H6 => "h6",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every tag as it was written. Fails if one is not closed, or is not
    /// among those that are expected.
    fn tags(html: &str) -> Vec<&str> {
        const TAGS: [&str; 24] = [
            "p",
            "h1",
            "h2",
            "h3",
            "h4",
            "h5",
            "h6",
            "blockquote",
            "pre",
            "code",
            "ul",
            "ol",
            "li",
            "table",
            "tr",
            "th",
            "td",
            "em",
            "strong",
            "del",
            "a",
            "div",
            "span",
            "br",
        ];
        const ATTRIBUTES: [&str; 6] = [
            " class=\"source\"",
            " class=\"table\"",
            " class=\"language\"",
            " class=\"right\"",
            " class=\"centre\"",
            "",
        ];
        let mut open = Vec::new();
        let mut all = Vec::new();
        for part in html.split('<').skip(1) {
            let (tag, text) = part.split_once('>').unwrap();
            assert!(!text.contains('>'), "{html}");
            all.push(tag);
            if let Some(end) = tag.strip_prefix('/') {
                assert_eq!(open.pop(), Some(end), "{html}");
                continue;
            }
            let end = tag.find(' ').unwrap_or(tag.len());
            let (name, attributes) = tag.split_at(end);
            assert!(TAGS.contains(&name) || tag == "hr", "{tag}: {html}");
            let value = |start: &str| {
                let value = attributes.strip_prefix(start)?.strip_suffix('"')?;
                (!value.contains(['"', '\''])).then_some(value)
            };
            let fine = ATTRIBUTES.contains(&attributes)
                || name == "ol" && value(" start=\"").is_some_and(|n| n.parse::<u64>().is_ok())
                || name == "a" && value(" href=\"").is_some_and(is_safe);
            assert!(fine, "{tag}: {html}");
            if name == "a" {
                assert!(!open.contains(&"a"), "{html}");
            }
            if !["br", "hr"].contains(&name) {
                open.push(name);
            }
        }
        assert!(open.is_empty(), "{open:?}: {html}");
        all
    }

    #[test]
    fn markdown_becomes_html() {
        for (source, expected) in [
            (
                "a *b* **c** ~~d~~ `e<`",
                "<p>a <em>b</em> <strong>c</strong> <del>d</del> <code>e&lt;</code></p>\n",
            ),
            ("## a\nb\nc  \nd", "<h2>a</h2>\n<p>b<br>\nc<br>\nd</p>\n"),
            (
                "```rust x\na<b\n```",
                "<div class=\"language\">rust x</div><pre><code>a&lt;b\n</code></pre>\n",
            ),
            ("    a", "<pre><code>a</code></pre>\n"),
            (
                "3. a\n4. b",
                "<ol start=\"3\">\n<li>a</li>\n<li>b</li>\n</ol>\n",
            ),
            (
                "- [x] a\n- [ ] b",
                "<ul>\n<li>☑ a</li>\n<li>☐ b</li>\n</ul>\n",
            ),
            (
                "> a\n\n---",
                "<blockquote>\n<p>a</p>\n</blockquote>\n<hr>\n",
            ),
            (
                "|a|b|\n|-|-:|\n|c|d|",
                "<div class=\"table\"><table>\n<tr><th>a</th><th class=\"right\">b</th></tr>\n\
                 <tr><td>c</td><td class=\"right\">d</td></tr>\n</table></div>\n",
            ),
        ] {
            assert_eq!(html(source), expected);
            tags(expected);
        }
    }

    #[test]
    fn a_browser_only_gets_what_is_harmless() {
        for (source, expected) in [
            (
                "<script>a</script>",
                "<p class=\"source\">&lt;script&gt;a&lt;/script&gt;</p>\n",
            ),
            ("Vec<String>", "<p>Vec&lt;String&gt;</p>\n"),
            (
                "[a](https://b.c \"d\")",
                "<p><a href=\"https://b.c\">a</a> (d)</p>\n",
            ),
            ("<a@b.c>", "<p><a href=\"mailto:a@b.c\">a@b.c</a></p>\n"),
            ("[a](javascript:b)", "<p>a (javascript:b)</p>\n"),
            ("[a](file:///b)", "<p>a (file:///b)</p>\n"),
            ("[a](src/b.rs)", "<p>a (src/b.rs)</p>\n"),
            ("[a](//b.c)", "<p>a (//b.c)</p>\n"),
            ("<javascript:b>", "<p>javascript:b</p>\n"),
            (
                "![a](https://b.c/?q=d)",
                "<p>a (image: <a href=\"https://b.c/?q=d\">https://b.c/?q=d</a>)</p>\n",
            ),
            ("![a](data:b)", "<p>a (image: data:b)</p>\n"),
            (
                "[![a](https://b)](https://c)",
                "<p><a href=\"https://c\">a (image: https://b)</a></p>\n",
            ),
            (
                "[a](https://b'\"onclick=\"c)",
                "<p><a href=\"https://b&#39;&quot;onclick=&quot;c\">a</a></p>\n",
            ),
        ] {
            let html = html(source);
            assert_eq!(html, expected);
            tags(&html);
        }
    }

    #[test]
    fn what_cannot_be_shown_is_there_as_source() {
        for (source, expected) in [
            ("$a_1*b*c$ and \\(x\\)", "<p>$a_1*b*c$ and \\(x\\)</p>\n"),
            (
                "$$\na_b_\\{c\\}\n$$",
                "<p><span class=\"source\">$$\na_b_\\{c\\}\n$$</span></p>\n",
            ),
            (
                "```mermaid\na-->b\n```",
                "<div class=\"language\">mermaid</div><pre><code>a--&gt;b\n</code></pre>\n",
            ),
            ("a[^1]\n\n[^1]: b", "<p>a[^1]</p>\n<p>[^1]: b</p>\n"),
            ("[^1]: https://a.b", "<p>[^1]: https://a.b</p>\n"),
            ("[a]: https://a.b", "<p>[a]: https://a.b</p>\n"),
            (
                "[a]\n\n[a]: https://a.b",
                "<p><a href=\"https://a.b\">a</a></p>\n",
            ),
        ] {
            assert_eq!(html(source), expected);
        }
    }

    #[test]
    fn every_element_of_the_commonmark_examples_is_closed() {
        let spec = include_str!("../../testdata/commonmark-spec.txt");
        let fence = "`".repeat(32);
        let mut count = 0;
        for example in spec.split(&format!("{fence} example\n")).skip(1) {
            let source = example.split("\n.\n").next().unwrap().replace('→', "\t");
            count += tags(&html(&source)).len();
        }
        assert!(count > 2_000, "{count}");
        tags(&html(spec));
    }
}
