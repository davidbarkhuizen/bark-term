use crate::Rope;

/// Lines looked at to find the indentation.
const SAMPLE: usize = 10_000;

/// What one level of indentation is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indent {
    Tabs,
    Spaces(usize),
}

/// How a file is laid out, so that new text can match it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// Unknown if no line is indented.
    pub indent: Option<Indent>,
    /// Most lines end with CR LF.
    pub crlf: bool,
}

impl Format {
    pub fn of(rope: &Rope) -> Self {
        let (mut lf, mut crlf) = (0usize, 0usize);
        let mut last = 0;
        for chunk in rope.chunks() {
            for &byte in chunk.as_bytes() {
                if byte == b'\n' {
                    if last == b'\r' {
                        crlf += 1;
                    } else {
                        lf += 1;
                    }
                }
                last = byte;
            }
        }
        Self {
            indent: indent(rope),
            crlf: crlf > lf,
        }
    }
}

/// The text with one kind of line end. A lone CR is not a line end.
pub fn with_line_ends(text: &str, crlf: bool) -> String {
    let text = text.replace("\r\n", "\n");
    if crlf {
        text.replace('\n', "\r\n")
    } else {
        text
    }
}

fn indent(rope: &Rope) -> Option<Indent> {
    let mut tabs = 0;
    // How often the indentation grows by each number of spaces.
    let mut steps = [0; 9];
    let mut previous = 0;
    for line in rope.lines().take(SAMPLE) {
        let mut chars = line.chars();
        let mut spaces = 0;
        let first = loop {
            match chars.next() {
                Some(' ') if spaces < 200 => spaces += 1,
                other => break other,
            }
        };
        match first {
            Some('\t') if spaces == 0 => tabs += 1,
            None | Some('\n' | '\r' | '\t') => {}
            Some(_) => {
                if spaces > previous
                    && let Some(count) = steps.get_mut(spaces - previous)
                {
                    *count += 1;
                }
                previous = spaces;
            }
        }
    }
    // One space is alignment, as in the comments of many languages.
    let (width, &count) = steps
        .iter()
        .enumerate()
        .skip(2)
        // The first of equals, so prefer the smaller width.
        .rev()
        .max_by_key(|(_, count)| **count)?;
    if tabs == 0 && count == 0 {
        None
    } else if tabs >= count {
        Some(Indent::Tabs)
    } else {
        Some(Indent::Spaces(width))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> Format {
        Format::of(&Rope::from_str(text))
    }

    #[test]
    fn finds_the_indentation() {
        assert_eq!(of("a\nb\n").indent, None);
        assert_eq!(of("a\n\tb\n\t\tc\n").indent, Some(Indent::Tabs));
        let two = "a:\n  b:\n    c\n  d:\n    e\n";
        assert_eq!(of(two).indent, Some(Indent::Spaces(2)));
        let four = "/*\n * x\n */\nfn a() {\n    b(\n        c);\n}\n";
        assert_eq!(of(four).indent, Some(Indent::Spaces(4)));
    }

    #[test]
    fn finds_the_usual_line_ending() {
        assert!(!of("").crlf);
        assert!(!of("a\r\nb\nc\n").crlf);
        assert!(of("a\r\nb\r\nc\n").crlf);
        assert!(of(&"a line of text\r\n".repeat(1000)).crlf);
    }
}
