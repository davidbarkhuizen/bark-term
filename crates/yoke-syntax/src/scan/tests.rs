use super::*;
use Kind::{
    Comment, Constant, Emphasis, Function, Heading, Keyword, Link, Property, String, Strong, Type,
};

/// Checks the kind of some pieces of text. Each is looked for after the one
/// before it, and must have one kind throughout.
fn check(language: Language, text: &str, expected: &[(&str, Option<Kind>)]) {
    let mut kinds = vec![None; text.len()];
    let (mut state, mut start) = (State::default(), 0);
    for part in text.split_inclusive('\n') {
        let mut spans = Spans::new();
        state = line(language, part.as_bytes(), state, &mut spans);
        for (span, kind) in spans {
            kinds[start + span.start..start + span.end].fill(Some(kind));
        }
        start += part.len();
    }
    let mut at = 0;
    for &(piece, kind) in expected {
        let found = text[at..]
            .find(piece)
            .unwrap_or_else(|| panic!("{piece:?}"));
        let range = at + found..at + found + piece.len();
        assert!(
            kinds[range.clone()].iter().all(|k| *k == kind),
            "{language:?} {piece:?}: {:?}",
            &kinds[range]
        );
        at += found + piece.len();
    }
}

#[test]
fn rust() {
    check(
        Language::Rust,
        r##"/* a /* b */ c
 d */ fn f<'a>(x: &'a str) -> Vec<u8> {
let s = r#"q " // no
"#; let c = '"'; let d = '\''; let é = 'é'; // end
println!("a \" b
 c", 0x1f, 1.5e-3, 1..2); if a != b {} }"##,
        &[
            ("/* a /* b */ c", Some(Comment)),
            (" d */", Some(Comment)),
            ("fn", Some(Keyword)),
            ("f", Some(Function)),
            ("'a", Some(Property)),
            ("str", Some(Type)),
            ("Vec", Some(Type)),
            ("r#\"q \" // no", Some(String)),
            ("\"#", Some(String)),
            ("let", Some(Keyword)),
            ("'\"'", Some(String)),
            (r"'\''", Some(String)),
            ("'é'", Some(String)),
            ("// end", Some(Comment)),
            ("println", Some(Function)),
            (r#""a \" b"#, Some(String)),
            (" c\"", Some(String)),
            ("0x1f", Some(Constant)),
            ("1.5e-3", Some(Constant)),
            ("..", None),
            ("a !=", None),
        ],
    );
}

#[test]
fn python() {
    check(
        Language::Python,
        r#"@app.route
def f(x: int):
    """doc "q"
    # text"""
    return rb'a # b' + x.match(None) # note
y = 'open
class A: pass"#,
        &[
            ("@app.route", Some(Function)),
            ("def", Some(Keyword)),
            ("int", Some(Type)),
            (r#""""doc "q""#, Some(String)),
            (r#"# text""""#, Some(String)),
            ("return", Some(Keyword)),
            ("rb'a # b'", Some(String)),
            ("match", Some(Function)),
            ("None", Some(Constant)),
            ("# note", Some(Comment)),
            ("class", Some(Keyword)),
        ],
    );
}

#[test]
fn javascript() {
    check(
        Language::JavaScript,
        r#"#!/usr/bin/env node
const a = `x ${ {b: `y ${c} z`}.b } w
 v`; let r = /[/"]+/g.test(q) / 2 / d;
p.catch(e => x.default); // note
return /`/; <p>it's</p>;
const e = 1;"#,
        &[
            ("#!/usr/bin/env node", Some(Comment)),
            ("const", Some(Keyword)),
            ("`x ${", Some(String)),
            ("b", None),
            ("`y ${", Some(String)),
            ("c", None),
            ("} z`", Some(String)),
            ("}.b ", None),
            ("} w", Some(String)),
            (" v`", Some(String)),
            ("let", Some(Keyword)),
            (r#"/[/"]+/g"#, Some(String)),
            ("test", Some(Function)),
            (" / ", None),
            ("2", Some(Constant)),
            (" / d", None),
            ("catch", Some(Function)),
            ("default", None),
            ("// note", Some(Comment)),
            ("return", Some(Keyword)),
            ("/`/", Some(String)),
            ("const", Some(Keyword)),
        ],
    );
    check(
        Language::TypeScript,
        "interface A { b: string }",
        &[
            ("interface", Some(Keyword)),
            ("A", Some(Type)),
            ("string", Some(Type)),
        ],
    );
}

#[test]
fn json() {
    check(
        Language::Json,
        r#"{"a": "b\"", "c" : [1, -2.5e+3, true]}"#,
        &[
            (r#""a""#, Some(Property)),
            (r#""b\"""#, Some(String)),
            (r#""c""#, Some(Property)),
            ("1", Some(Constant)),
            ("2.5e+3", Some(Constant)),
            ("true", Some(Constant)),
        ],
    );
}

#[test]
fn toml() {
    check(
        Language::Toml,
        r#"[a.b] # note
key-1 = 'x\'
"q" = """m
 [n] = 1"""
d = [
  'e="f"',
  [1, 2],
]"#,
        &[
            ("[a.b]", Some(Type)),
            ("# note", Some(Comment)),
            ("key-1", Some(Property)),
            (r"'x\'", Some(String)),
            (r#""q""#, Some(Property)),
            (r#""""m"#, Some(String)),
            (r#" [n] = 1""""#, Some(String)),
            ("d", Some(Property)),
            (r#"'e="f"'"#, Some(String)),
            ("1", Some(Constant)),
        ],
    );
}

#[test]
fn yaml() {
    check(
        Language::Yaml,
        r#"---
a b: don't # note
- key: |
    text: # x

    more
  other: "q
    r"
url: http://x#y
list: [true, 'z', 3]
ref: *id"#,
        &[
            ("---", Some(Keyword)),
            ("a b", Some(Property)),
            ("don't", None),
            ("# note", Some(Comment)),
            ("key", Some(Property)),
            ("|", Some(Keyword)),
            ("text: # x", Some(String)),
            ("more", Some(String)),
            ("other", Some(Property)),
            ("\"q", Some(String)),
            ("r\"", Some(String)),
            ("url", Some(Property)),
            ("http://x#y", None),
            ("true", Some(Constant)),
            ("'z'", Some(String)),
            ("3", Some(Constant)),
            ("*id", Some(Type)),
        ],
    );
}

#[test]
fn shell() {
    check(
        Language::Bash,
        r#"if [ $# -gt 0 ]; then echo "a $b
 # c" 'd\' # note
fi
cat <<-'END' | sort
	for # text
	END
cat << ' E F' >x
 if
 E F
x=${y#z}; f() { :; }; a=$((1<<2 | 1 << B))
done"#,
        &[
            ("if", Some(Keyword)),
            ("$#", Some(Property)),
            ("then", Some(Keyword)),
            ("\"a $b", Some(String)),
            (" # c\"", Some(String)),
            (r"'d\'", Some(String)),
            ("# note", Some(Comment)),
            ("fi", Some(Keyword)),
            ("'END'", Some(String)),
            ("sort", None),
            ("for # text", Some(String)),
            ("END", Some(String)),
            ("' E F'", Some(String)),
            ("if", Some(String)),
            ("${y#z}", Some(Property)),
            ("f", Some(Function)),
            ("done", Some(Keyword)),
        ],
    );
}

#[test]
fn css() {
    check(
        Language::Css,
        "/* a\n b */ a:hover, .c-d { color: #fff; margin: 1.5em !important }\n@media x { }",
        &[
            ("/* a", Some(Comment)),
            (" b */", Some(Comment)),
            ("a", Some(Type)),
            (".c-d", Some(Type)),
            ("color", Some(Property)),
            ("#fff", Some(Constant)),
            ("margin", Some(Property)),
            ("1.5em", Some(Constant)),
            ("!important", Some(Keyword)),
            ("@media", Some(Keyword)),
        ],
    );
}

#[test]
fn html() {
    check(
        Language::Html,
        r#"<!-- a
 <b> --><p class="x
 > y" id='z'>it's &amp; if</p>
<script src="s">
let a = `</p>
`; </script><i>let</i>
<style>p { color: red }</style><br/>"#,
        &[
            ("<!-- a", Some(Comment)),
            (" <b> -->", Some(Comment)),
            ("p", Some(Type)),
            ("class", Some(Property)),
            ("\"x", Some(String)),
            (" > y\"", Some(String)),
            ("id", Some(Property)),
            ("'z'", Some(String)),
            ("it's ", None),
            ("&amp;", Some(Constant)),
            ("if", None),
            ("script", Some(Type)),
            ("let", Some(Keyword)),
            ("`</p>", Some(String)),
            ("`", Some(String)),
            ("script", Some(Type)),
            ("i", Some(Type)),
            ("let", None),
            ("style", Some(Type)),
            ("color", Some(Property)),
            ("style", Some(Type)),
            ("br", Some(Type)),
        ],
    );
}

#[test]
fn the_shortest_comments_end_where_they_begin() {
    for language in [Language::Markdown, Language::Html] {
        for comment in ["<!-->", "<!--->", "<!---->"] {
            check(
                language,
                &format!("{comment} text\nmore"),
                &[(comment, Some(Comment)), (" text", None), ("more", None)],
            );
        }
    }
}

#[test]
fn markdown() {
    check(
        Language::Markdown,
        "# Title
> - a **b c** *d* `e*` [f](g) snake_case_name 2 * 3 * 4
````rust
# code
```
````
1. x <!-- n
 * m --> __y__
---",
        &[
            ("# Title", Some(Heading)),
            (">", Some(Keyword)),
            ("-", Some(Keyword)),
            ("a ", None),
            ("**b c**", Some(Strong)),
            ("*d*", Some(Emphasis)),
            ("`e*`", Some(String)),
            ("[f]", Some(Link)),
            ("(g)", Some(String)),
            (" snake_case_name 2 * 3 * 4", None),
            ("````rust", Some(String)),
            ("# code", Some(String)),
            ("```", Some(String)),
            ("````", Some(String)),
            ("1.", Some(Keyword)),
            ("<!-- n", Some(Comment)),
            (" * m -->", Some(Comment)),
            ("__y__", Some(Strong)),
            ("---", Some(Keyword)),
        ],
    );
}

#[test]
fn any_text_is_safe_and_spans_fit() {
    let pieces = [
        "'",
        "\"",
        "\\",
        "`",
        "${",
        "}",
        "{",
        "/",
        "/*",
        "*/",
        "#",
        "r#",
        "\"\"\"",
        "'''",
        "<",
        ">",
        "<!--",
        "-->",
        "<script>",
        "</script>",
        "<style>",
        "<<A",
        "\nA\n",
        "\n",
        " ",
        "é",
        "日",
        "a",
        "1e",
        "|",
        ":",
        "- ",
        "[",
        "](",
        ")",
        "*",
        "**",
        "_",
        "~~~",
        "```",
        "$'",
        "=",
        "@",
        "&",
        ";",
        "\r\n",
        "0x",
        ".",
        "!",
        "\t",
    ];
    use Language::*;
    let mut random = 7u64;
    for language in [
        Bash, Css, Html, JavaScript, Json, Markdown, Python, Rust, Toml, TypeScript, Yaml,
    ] {
        for _ in 0..3_000 {
            let mut text = std::string::String::new();
            for _ in 0..25 {
                random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
                text.push_str(pieces[(random >> 33) as usize % pieces.len()]);
            }
            let mut state = State::default();
            for part in text.split_inclusive('\n') {
                let mut spans = Spans::new();
                state = line(language, part.as_bytes(), state, &mut spans);
                for (span, _) in spans {
                    assert!(span.start < span.end && span.end <= part.len(), "{part:?}");
                }
            }
        }
    }
}
