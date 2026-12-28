//! Settings and key bindings, kept in TOML files.

use std::env;
use std::path::PathBuf;

use bark_term_core::Indent;
use bark_term_tui::Theme;
use toml::{Table, Value};

use crate::command::{COMMANDS, Keymap};

pub const SETTINGS_TEMPLATE: &str = "\
# Settings for bark-term. Changes apply when this file is saved.

# Colours: \"terminal\" uses your terminal's own. Or \"dark\", or \"light\".
theme = \"terminal\"

# Wrap long lines to fit the window.
soft-wrap = false

# How wide a tab looks.
tab-width = 4

# Indentation for files that do not show their own: \"tabs\", or a number of spaces.
indent = 4
";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub theme: Theme,
    pub soft_wrap: bool,
    pub tab_width: usize,
    pub indent: Indent,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::TERMINAL,
            soft_wrap: false,
            tab_width: 4,
            indent: Indent::Spaces(4),
        }
    }
}

/// Where the two files are, if the user has a home folder.
#[derive(Clone, Default)]
pub struct Files {
    pub settings: Option<PathBuf>,
    pub keys: Option<PathBuf>,
}

impl Files {
    pub fn find() -> Self {
        let set = |name| {
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let folder = set("XDG_CONFIG_HOME").or_else(|| Some(set("HOME")?.join(".config")));
        let file = |name| Some(folder.as_ref()?.join("bark-term").join(name));
        Self {
            settings: file("settings.toml"),
            keys: file("keys.toml"),
        }
    }
}

fn table(text: &str) -> Result<Table, String> {
    text.parse::<Table>().map_err(|error| {
        let line = error
            .span()
            .map(|span| text[..span.start.min(text.len())].matches('\n').count() + 1);
        let message = error.message();
        match line {
            Some(line) => format!("line {line}: {message}"),
            None => message.to_owned(),
        }
    })
}

pub fn parse_settings(text: &str) -> Result<Settings, String> {
    let mut settings = Settings::default();
    for (name, value) in table(text)? {
        let bad = |expected: &str| format!("{name} must be {expected}");
        let width = |value: &Value| {
            let number = value.as_integer().filter(|n| (1..=16).contains(n));
            number.map(|n| n as usize)
        };
        match name.as_str() {
            "theme" => {
                settings.theme = value
                    .as_str()
                    .and_then(Theme::named)
                    .ok_or_else(|| bad("\"terminal\", \"dark\" or \"light\""))?;
            }
            "soft-wrap" => {
                settings.soft_wrap = value.as_bool().ok_or_else(|| bad("true or false"))?;
            }
            "tab-width" => {
                settings.tab_width = width(&value).ok_or_else(|| bad("from 1 to 16"))?;
            }
            "indent" => {
                settings.indent = if value.as_str() == Some("tabs") {
                    Indent::Tabs
                } else {
                    let width = width(&value).ok_or_else(|| bad("\"tabs\", or from 1 to 16"))?;
                    Indent::Spaces(width)
                };
            }
            _ => return Err(format!("there is no setting \"{name}\"")),
        }
    }
    Ok(settings)
}

pub fn parse_keys(text: &str) -> Result<Keymap, String> {
    let mut changes = Vec::new();
    for (name, value) in table(text)? {
        let bad = || format!("{name} must be a key such as \"ctrl+s\", or a list of them");
        let keys = match value {
            Value::String(key) => vec![key],
            Value::Array(keys) => {
                let keys = keys.into_iter().map(|key| match key {
                    Value::String(key) => Ok(key),
                    _ => Err(bad()),
                });
                keys.collect::<Result<_, _>>()?
            }
            _ => return Err(bad()),
        };
        changes.push((name, keys));
    }
    Keymap::with(&changes)
}

/// Every command with its default keys, all commented out.
pub fn keys_template() -> String {
    let mut text = String::from(
        "# Key bindings for bark-term. Changes apply when this file is saved.\n\
         # Remove the # from a line to change it. An empty list, [], removes a shortcut.\n\n",
    );
    for entry in COMMANDS {
        let keys: Vec<_> = entry.keys.iter().map(|k| format!("\"{k}\"")).collect();
        text += &format!("# {} = [{}]\n", entry.name, keys.join(", "));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, Key};

    #[test]
    fn templates_give_the_defaults() {
        assert_eq!(parse_settings(SETTINGS_TEMPLATE), Ok(Settings::default()));
        assert_eq!(parse_settings(""), Ok(Settings::default()));
        parse_keys(&keys_template()).unwrap();
        // With the comment marks removed, every line is valid too.
        let lines = keys_template();
        let lines = lines.lines().filter(|l| l.contains(" = "));
        let text: Vec<_> = lines.map(|l| l.trim_start_matches("# ")).collect();
        let keys = parse_keys(&text.join("\n")).unwrap();
        for entry in COMMANDS {
            let shown = |map: &Keymap| map.keys(entry.command);
            assert_eq!(shown(&keys), shown(&Keymap::default()));
        }
    }

    #[test]
    fn mistakes_are_explained() {
        for (text, expected) in [
            ("theme = 'dark'\nx =", "line 2"),
            ("theme = 'pink'", "theme must be"),
            ("tab-width = 0", "tab-width must be"),
            ("indent = 'x'", "indent must be"),
            ("soft-wrap = 1", "true or false"),
            ("colour = 1", "no setting \"colour\""),
        ] {
            let error = parse_settings(text).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        assert!(parse_keys("save = 1").is_err());
        let keys = parse_keys("save = 'f5'").unwrap();
        assert_eq!(keys.command(Key::parse("f5").unwrap()), Some(Command::Save));
    }
}
