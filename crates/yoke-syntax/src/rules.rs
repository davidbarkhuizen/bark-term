//! What sets the simpler languages apart. Word lists must be sorted.

/// A kind of string literal.
pub struct Quote {
    pub open: &'static str,
    pub close: &'static str,
    /// Whether a backslash protects the next character.
    pub escape: bool,
    pub multiline: bool,
}

const fn quote(open: &'static str, escape: bool, multiline: bool) -> Quote {
    Quote {
        open,
        close: open,
        escape,
        multiline,
    }
}

pub struct Rules {
    pub line_comment: Option<&'static str>,
    pub block_comment: Option<(&'static str, &'static str)>,
    pub nested_comments: bool,
    /// Longer openings come first.
    pub quotes: &'static [Quote],
    /// Characters allowed in names, besides letters, digits and `_`.
    pub name_extra: &'static [u8],
    pub keywords: &'static [&'static str],
    pub constants: &'static [&'static str],
    pub types: &'static [&'static str],
    /// Names that start with a capital letter are types.
    pub capital_types: bool,
}

const PLAIN: Rules = Rules {
    line_comment: None,
    block_comment: None,
    nested_comments: false,
    quotes: &[],
    name_extra: b"",
    keywords: &[],
    constants: &[],
    types: &[],
    capital_types: false,
};

pub static RUST: Rules = Rules {
    line_comment: Some("//"),
    block_comment: Some(("/*", "*/")),
    nested_comments: true,
    quotes: &[quote("\"", true, true)],
    keywords: &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
        "pub", "ref", "return", "self", "static", "struct", "super", "trait", "type", "unsafe",
        "use", "where", "while",
    ],
    constants: &["false", "true"],
    types: &[
        "bool", "char", "f32", "f64", "i128", "i16", "i32", "i64", "i8", "isize", "str", "u128",
        "u16", "u32", "u64", "u8", "usize",
    ],
    capital_types: true,
    ..PLAIN
};

pub static PYTHON: Rules = Rules {
    line_comment: Some("#"),
    quotes: &[
        quote("\"\"\"", true, true),
        quote("'''", true, true),
        quote("\"", true, false),
        quote("'", true, false),
    ],
    keywords: &[
        "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
        "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is",
        "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with",
        "yield",
    ],
    constants: &["False", "None", "True"],
    types: &[
        "bool", "bytes", "dict", "float", "int", "list", "object", "set", "str", "tuple",
    ],
    capital_types: true,
    ..PLAIN
};

const SCRIPT_KEYWORDS: &[&str] = &[
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "export",
    "extends",
    "finally",
    "for",
    "from",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "let",
    "new",
    "of",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

const SCRIPT_CONSTANTS: &[&str] = &["Infinity", "NaN", "false", "null", "true", "undefined"];

pub static JAVASCRIPT: Rules = Rules {
    line_comment: Some("//"),
    block_comment: Some(("/*", "*/")),
    quotes: &[quote("\"", true, false), quote("'", true, false)],
    name_extra: b"$",
    keywords: SCRIPT_KEYWORDS,
    constants: SCRIPT_CONSTANTS,
    capital_types: true,
    ..PLAIN
};

pub static TYPESCRIPT: Rules = Rules {
    keywords: &[
        "abstract",
        "as",
        "async",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "debugger",
        "declare",
        "default",
        "delete",
        "do",
        "else",
        "enum",
        "export",
        "extends",
        "finally",
        "for",
        "from",
        "function",
        "if",
        "implements",
        "import",
        "in",
        "infer",
        "instanceof",
        "interface",
        "is",
        "keyof",
        "let",
        "namespace",
        "new",
        "of",
        "private",
        "protected",
        "public",
        "readonly",
        "return",
        "satisfies",
        "static",
        "super",
        "switch",
        "this",
        "throw",
        "try",
        "type",
        "typeof",
        "var",
        "void",
        "while",
        "with",
        "yield",
    ],
    types: &[
        "any", "bigint", "boolean", "never", "number", "object", "string", "symbol", "unknown",
    ],
    ..JAVASCRIPT
};

pub static JSON: Rules = Rules {
    // Comments are not standard, but common in configuration files.
    line_comment: Some("//"),
    block_comment: Some(("/*", "*/")),
    quotes: &[quote("\"", true, false)],
    constants: &["false", "null", "true"],
    ..PLAIN
};

pub static TOML: Rules = Rules {
    line_comment: Some("#"),
    quotes: &[
        quote("\"\"\"", true, true),
        quote("'''", false, true),
        quote("\"", true, false),
        quote("'", false, false),
    ],
    name_extra: b"-",
    constants: &["false", "inf", "nan", "true"],
    ..PLAIN
};

pub static CSS: Rules = Rules {
    block_comment: Some(("/*", "*/")),
    quotes: &[quote("\"", true, false), quote("'", true, false)],
    name_extra: b"-",
    ..PLAIN
};

pub static SHELL: Rules = Rules {
    quotes: &[quote("\"", true, true), quote("'", false, true)],
    name_extra: b"-",
    keywords: &[
        "break", "case", "continue", "declare", "do", "done", "elif", "else", "esac", "eval",
        "exec", "exit", "export", "fi", "for", "function", "if", "in", "local", "readonly",
        "return", "select", "set", "shift", "source", "then", "trap", "unset", "until", "while",
    ],
    constants: &["false", "true"],
    ..PLAIN
};

pub static YAML: Rules = Rules {
    quotes: &[quote("\"", true, true), quote("'", false, true)],
    constants: &[
        "False", "No", "Null", "True", "Yes", "false", "no", "null", "off", "on", "true", "yes",
        "~",
    ],
    ..PLAIN
};

/// Languages with a scanner of their own.
pub static OTHER: Rules = PLAIN;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_lists_are_sorted() {
        let all = [
            &RUST,
            &PYTHON,
            &JAVASCRIPT,
            &TYPESCRIPT,
            &JSON,
            &TOML,
            &CSS,
            &SHELL,
            &YAML,
        ];
        for rules in all {
            for list in [rules.keywords, rules.constants, rules.types] {
                assert!(list.is_sorted(), "{list:?}");
            }
        }
    }
}
