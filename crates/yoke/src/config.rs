//! Settings and key bindings, kept in TOML files.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use toml::de::DeTable;
use toml::{Table, Value};
use yoke_core::{Indent, Rope};
use yoke_tui::LineEnds;
use yoke_workspace::{Fingerprint, Loaded, NOT_UTF8, SaveError, Store, absolute_var};

use crate::command::{COMMANDS, Keymap};
use crate::themes;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// The theme's name.
    pub theme: String,
    pub soft_wrap: bool,
    pub tab_width: usize,
    pub indent: Indent,
    /// What other programs get when text is copied.
    pub copy_line_ends: LineEnds,
    /// Whether the workspace tree shows `.git`.
    pub show_git: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "terminal".into(),
            soft_wrap: true,
            tab_width: 4,
            indent: Indent::Spaces(4),
            copy_line_ends: LineEnds::default(),
            show_git: false,
        }
    }
}

impl Settings {
    /// A settings file that says all of this.
    pub fn file(&self) -> String {
        let Self {
            theme,
            soft_wrap,
            tab_width,
            indent,
            copy_line_ends,
            show_git,
        } = self;
        let theme = Value::from(theme.as_str());
        let indent = match indent {
            Indent::Tabs => "\"tabs\"".into(),
            Indent::Spaces(width) => width.to_string(),
        };
        let copy_line_ends = line_ends(*copy_line_ends);
        format!(
            "\
# Settings for yoke. Changes apply when this file is saved.

# Colours: \"terminal\" uses your terminal's own. Or \"dark\", or \"light\", or the
# name of a file in the themes folder beside this one, without .toml.
theme = {theme}

# Wrap long lines to fit the window.
soft-wrap = {soft_wrap}

# How wide a tab looks.
tab-width = {tab_width}

# Indentation for files that do not show their own: \"tabs\", or a number of spaces.
indent = {indent}

# Line ends of copied text: \"linux\", or \"windows\" for programs that need them.
# When tmux pastes those in another program, line ends may be doubled. Files are
# not changed by this.
copy-line-ends = {copy_line_ends}

# Show .git, where Git keeps its data, in the workspace tree.
show-git = {show_git}
"
        )
    }

    /// Takes over what has changed in the file, and nothing else: a change
    /// that could not be kept there stays in use.
    pub fn follow(&mut self, before: &Self, now: Self) {
        let Self {
            theme,
            soft_wrap,
            tab_width,
            indent,
            copy_line_ends,
            show_git,
        } = now;
        if theme != before.theme {
            self.theme = theme;
        }
        if soft_wrap != before.soft_wrap {
            self.soft_wrap = soft_wrap;
        }
        if tab_width != before.tab_width {
            self.tab_width = tab_width;
        }
        if indent != before.indent {
            self.indent = indent;
        }
        if copy_line_ends != before.copy_line_ends {
            self.copy_line_ends = copy_line_ends;
        }
        if show_git != before.show_git {
            self.show_git = show_git;
        }
    }
}

/// The value of `copy-line-ends`, as in the file.
pub fn line_ends(ends: LineEnds) -> &'static str {
    match ends {
        LineEnds::Linux => "\"linux\"",
        LineEnds::Windows => "\"windows\"",
    }
}

/// `$XDG_CONFIG_HOME/yoke`, or `~/.config/yoke`.
pub fn folder() -> Option<PathBuf> {
    let all =
        absolute_var("XDG_CONFIG_HOME").or_else(|| Some(absolute_var("HOME")?.join(".config")));
    Some(all?.join("yoke"))
}

/// Where the two files are, if the user has a home folder.
#[derive(Clone, Default)]
pub struct Files {
    /// The folder of all of them.
    pub folder: Option<PathBuf>,
    pub llm: Option<PathBuf>,
    pub settings: Option<PathBuf>,
    pub keys: Option<PathBuf>,
    /// The folder of the user's own themes.
    pub themes: Option<PathBuf>,
    /// Where tool servers say that they are there.
    pub servers: Option<PathBuf>,
}

impl Files {
    pub fn find() -> Self {
        let folder = folder();
        let file = |name| Some(folder.as_ref()?.join(name));
        Self {
            settings: file("settings.toml"),
            keys: file("keys.toml"),
            themes: file("themes"),
            llm: file("llm.toml"),
            folder: folder.clone(),
            servers: servers(),
        }
    }
}

/// Where tool servers say that they are there. It is empty after a restart.
pub fn servers() -> Option<PathBuf> {
    Some(absolute_var("XDG_RUNTIME_DIR")?.join("tool-servers"))
}

/// A path that the user has written, where `~` may stand for the home folder.
pub fn expand(text: &str) -> PathBuf {
    let rest = text.strip_prefix('~');
    let rest = rest.filter(|rest| rest.is_empty() || rest.starts_with('/'));
    match (rest, absolute_var("HOME")) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches('/')),
        _ => PathBuf::from(text),
    }
}

/// Creates the settings file, unless there is one.
pub fn create_settings(path: &Path) {
    // Not in place of a link whose target is missing, either.
    if fs::symlink_metadata(path).is_err_and(|e| e.kind() == ErrorKind::NotFound) {
        // If this fails, changing a setting will say why.
        let _ = path.parent().map(fs::create_dir_all);
        let text = Rope::from_str(&Settings::default().file());
        let _ = yoke_workspace::save(path, &text, false, &Fingerprint::Absent, None);
    }
}

fn load(path: &Path) -> Result<Loaded, String> {
    match yoke_workspace::load(path) {
        Ok(loaded) if loaded.lossy => Err(NOT_UTF8.into()),
        other => other.map_err(|error| error.to_string()),
    }
}

/// The text of a file, or none if it does not exist.
pub fn read(path: &Path) -> Result<Option<String>, String> {
    let loaded = load(path)?;
    Ok((loaded.print != Fingerprint::Absent).then(|| loaded.text.to_string()))
}

/// Changes one setting in the settings file, and returns its new text. If there
/// is no file, it gets all the settings in use.
pub fn change_setting(
    path: &Path,
    name: &str,
    value: &str,
    in_use: &Settings,
    store: Option<&Store>,
) -> Result<String, String> {
    let mut tries = 0..3;
    loop {
        let loaded = load(path)?;
        let old = if loaded.print == Fingerprint::Absent {
            // If this fails, saving says why.
            let _ = path.parent().map(fs::create_dir_all);
            in_use.file()
        } else {
            loaded.text.to_string()
        };
        let new = with_setting(&old, name, value)?;
        let text = Rope::from_str(&new);
        match yoke_workspace::save(path, &text, loaded.bom, &loaded.print, store) {
            Ok(_) => return Ok(new),
            Err(SaveError::Changed(_)) if tries.next().is_some() => {}
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// The text with one setting changed or added, and all else as it was.
fn with_setting(text: &str, name: &str, value: &str) -> Result<String, String> {
    // It would be refused at the next start, whatever is written.
    parse_settings(text)?;
    let table = DeTable::parse(text).map_err(|error| explain(text, &error))?;
    let table = table.get_ref();
    let mut new = text.to_owned();
    if let Some((_, old)) = table.iter().find(|(key, _)| key.get_ref() == name) {
        new.replace_range(old.span(), value);
        return Ok(new);
    }
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let line = format!("{name} = {value}{end}");
    match table.iter().map(|(_, value)| value.span().end).max() {
        None => new.insert_str(0, &line),
        Some(last) => match text[last..].find('\n') {
            Some(rest) => new.insert_str(last + rest + 1, &line),
            None => new += &format!("{end}{line}"),
        },
    }
    Ok(new)
}

pub fn table(text: &str) -> Result<Table, String> {
    text.parse::<Table>().map_err(|error| explain(text, &error))
}

fn explain(text: &str, error: &toml::de::Error) -> String {
    let line = error
        .span()
        .map(|span| text[..span.start.min(text.len())].matches('\n').count() + 1);
    let message = error.message();
    match line {
        Some(line) => format!("line {line}: {message}"),
        None => message.to_owned(),
    }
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
                    .filter(|name| themes::is_name(name))
                    .map(str::to_owned)
                    .ok_or_else(|| bad("the name of a theme, such as \"dark\""))?;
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
            "copy-line-ends" => {
                settings.copy_line_ends = match value.as_str() {
                    Some("linux") => LineEnds::Linux,
                    Some("windows") => LineEnds::Windows,
                    _ => return Err(bad("\"linux\" or \"windows\"")),
                };
            }
            "show-git" => {
                settings.show_git = value.as_bool().ok_or_else(|| bad("true or false"))?;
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
        "# Key bindings for yoke. Changes apply when this file is saved.\n\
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
    fn a_tilde_is_the_home_folder() {
        let home = absolute_var("HOME").unwrap();
        assert_eq!(expand("~"), home);
        assert_eq!(expand("~/a"), home.join("a"));
        assert_eq!(expand("~a"), Path::new("~a"));
        assert_eq!(expand("a/~"), Path::new("a/~"));
    }

    #[test]
    fn templates_give_the_defaults() {
        for settings in [
            Settings::default(),
            Settings {
                theme: "dark".into(),
                soft_wrap: false,
                tab_width: 8,
                indent: Indent::Tabs,
                copy_line_ends: LineEnds::Windows,
                show_git: true,
            },
        ] {
            assert_eq!(parse_settings(&settings.file()), Ok(settings));
        }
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
    fn changing_a_setting_changes_nothing_else() {
        for (old, new) in [
            (
                "# top\r\ntheme = 'dark' # mine\r\n\r\nsoft-wrap=false # why\r\n",
                "# top\r\ntheme = 'dark' # mine\r\n\r\nsoft-wrap=true # why\r\n",
            ),
            ("\"soft-wrap\" = false", "\"soft-wrap\" = true"),
            // It is added where it does not become part of a section.
            ("", "soft-wrap = true\n"),
            ("# none\n", "soft-wrap = true\n# none\n"),
            ("indent = 2", "indent = 2\nsoft-wrap = true\n"),
            (
                "indent = 2 # two\r\ntheme = 'dark'\r\n\r\n# end\r\n",
                "indent = 2 # two\r\ntheme = 'dark'\r\nsoft-wrap = true\r\n\r\n# end\r\n",
            ),
        ] {
            let changed = with_setting(old, "soft-wrap", "true").unwrap();
            assert_eq!(changed, new, "{old:?}");
            assert!(parse_settings(&changed).unwrap().soft_wrap);
        }
        // One that is refused at the start stays as it is.
        for (text, expected) in [("indent = 1\nx =", "line 2"), ("colour = 1", "colour")] {
            let error = with_setting(text, "soft-wrap", "true").unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn mistakes_are_explained() {
        for (text, expected) in [
            ("theme = 'dark'\nx =", "line 2"),
            ("theme = 'a/b'", "theme must be"),
            ("theme = 1", "theme must be"),
            ("tab-width = 0", "tab-width must be"),
            ("indent = 'x'", "indent must be"),
            ("soft-wrap = 1", "true or false"),
            ("show-git = 1", "true or false"),
            ("copy-line-ends = 'mac'", "\"linux\" or \"windows\""),
            ("copy-line-ends = 1", "copy-line-ends must be"),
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
