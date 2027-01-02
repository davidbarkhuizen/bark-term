//! The user's own themes: files that change parts of a built-in theme.

use std::fs;
use std::path::{Path, PathBuf};

use toml::{Table, Value};
use yoke_tui::ratatui::style::{Color, Modifier, Style};
use yoke_tui::{THEMES, Theme};

use crate::config::{read, table};

/// The terminal's own colours, numbered from 0 to 15.
const COLOURS: [(&str, Color); 17] = [
    ("black", Color::Black),
    ("red", Color::Red),
    ("green", Color::Green),
    ("yellow", Color::Yellow),
    ("blue", Color::Blue),
    ("magenta", Color::Magenta),
    ("cyan", Color::Cyan),
    ("white", Color::Gray),
    ("bright-black", Color::DarkGray),
    ("bright-red", Color::LightRed),
    ("bright-green", Color::LightGreen),
    ("bright-yellow", Color::LightYellow),
    ("bright-blue", Color::LightBlue),
    ("bright-magenta", Color::LightMagenta),
    ("bright-cyan", Color::LightCyan),
    ("bright-white", Color::White),
    ("default", Color::Reset),
];

const MODIFIERS: [(&str, Modifier); 4] = [
    ("bold", Modifier::BOLD),
    ("italic", Modifier::ITALIC),
    ("underline", Modifier::UNDERLINED),
    ("reversed", Modifier::REVERSED),
];

/// Parts that have the background of the text, so must change with it.
const ON_TEXT: [&str; 4] = ["dim", "thinking", "current-number", "current-tab"];

/// Whether this can name a theme file.
pub fn is_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\0'])
}

/// The theme that a file in the folder of themes is for.
pub fn name_of(file: &Path) -> Option<&str> {
    let name = file.file_name()?.to_str()?.strip_suffix(".toml")?;
    is_name(name).then_some(name)
}

/// The names of the themes in a folder, except those that built-in ones hide.
pub fn list(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<_> = entries
        .filter_map(|entry| Some(name_of(&entry.path())?.to_owned()))
        .filter(|name| Theme::named(name).is_none())
        .collect();
    names.sort();
    names
}

/// A theme, and the file it comes from unless it is built in.
pub struct Found {
    pub file: Option<PathBuf>,
    pub theme: Result<Box<Theme>, String>,
}

/// Finds a theme by name.
pub fn find(folder: Option<&Path>, name: &str) -> Found {
    if let Some(theme) = Theme::named(name) {
        return Found {
            file: None,
            theme: Ok(Box::new(theme)),
        };
    }
    let Some(folder) = folder else {
        return Found {
            file: None,
            theme: Err("there is no home folder for themes".into()),
        };
    };
    let file = folder.join(format!("{name}.toml"));
    // It may be a link, and changes are reported for the file itself.
    let file = yoke_workspace::resolve(&file).unwrap_or(file);
    let theme = match read(&file) {
        Ok(Some(text)) => parse(&text).map(Box::new),
        Ok(None) => Err("it is not built in, and has no file".into()),
        Err(error) => Err(error),
    };
    Found {
        file: Some(file),
        theme,
    }
}

pub fn parse(text: &str) -> Result<Theme, String> {
    let mut file = table(text)?;
    let mut theme = match file.remove("base") {
        None => Theme::TERMINAL,
        Some(base) => base.as_str().and_then(Theme::named).ok_or_else(|| {
            let names = THEMES.map(|(name, _)| format!("\"{name}\""));
            format!("base must be one of {}", names.join(", "))
        })?,
    };
    let mut section = |name: &str| match file.remove(name) {
        None => Ok(Table::new()),
        Some(Value::Table(table)) => Ok(table),
        Some(_) => Err(format!("{name} must be a section, [{name}]")),
    };
    let (mut screen, mut code) = (section("screen")?, section("code")?);
    if let Some(name) = file.keys().next() {
        return Err(format!("there is no \"{name}\" in a theme"));
    }

    let has_background = |value: Option<&Value>| value.is_some_and(|v| v.get("bg").is_some());
    let follows = has_background(screen.get("text"));
    let own = ON_TEXT.map(|name| has_background(screen.get(name)));
    change("screen", &mut screen, theme.screen())?;
    change("code", &mut code, theme.code())?;
    if follows {
        let background = theme.text.bg;
        for (name, style) in theme.screen() {
            let part = ON_TEXT.iter().position(|part| *part == name);
            if part.is_some_and(|part| !own[part]) {
                style.bg = background;
            }
        }
    }
    Ok(theme)
}

/// Changes the styles that a section names.
fn change<const N: usize>(
    section: &str,
    values: &mut Table,
    styles: [(&str, &mut Style); N],
) -> Result<(), String> {
    for (name, style) in styles {
        if let Some(value) = values.remove(name) {
            restyle(style, value).map_err(|error| format!("[{section}] {name}: {error}"))?;
        }
    }
    match values.keys().next() {
        Some(name) => Err(format!("[{section}] has no \"{name}\"")),
        None => Ok(()),
    }
}

fn restyle(style: &mut Style, value: Value) -> Result<(), String> {
    let mut table = match value {
        Value::Table(table) => table,
        colour => Table::from_iter([("fg".to_owned(), colour)]),
    };
    let mut coloured = false;
    for (name, place) in [("fg", &mut style.fg), ("bg", &mut style.bg)] {
        if let Some(value) = table.remove(name) {
            *place = Some(colour(&value)?);
            coloured = true;
        }
    }
    // Otherwise a new background would colour the text.
    if coloured && !table.contains_key("reversed") {
        style.add_modifier.remove(Modifier::REVERSED);
    }
    for (name, modifier) in MODIFIERS {
        if let Some(value) = table.remove(name) {
            let on = value.as_bool();
            let on = on.ok_or_else(|| format!("{name} must be true or false"))?;
            style.add_modifier.set(modifier, on);
        }
    }
    match table.keys().next() {
        Some(name) => Err(format!("a style has no \"{name}\"")),
        None => Ok(()),
    }
}

fn colour(value: &Value) -> Result<Color, String> {
    let named = |name: &str| COLOURS.iter().find(|(known, _)| *known == name);
    let colour = match value {
        Value::Integer(number) => u8::try_from(*number).ok().map(Color::Indexed),
        Value::String(name) => named(name).map(|(_, colour)| *colour),
        _ => None,
    };
    colour.ok_or_else(|| {
        format!("{value} is not a colour: use 0 to 255, or a name such as \"bright-blue\"")
    })
}

/// A theme file that changes nothing yet, and shows all that can be changed.
pub fn template() -> String {
    let mut theme = Theme::DARK;
    let mut text = String::from(
        "\
# A theme for yoke. To use it, save it, then run Change Theme.
# Everything not listed here comes from this built-in theme.
base = \"dark\"

# Remove the # from a line to change it. Colours are numbers from 0 to 255, or
# the terminal's own: \"red\", \"bright-red\" and so on, or \"default\".
# Styles also have bold, italic, underline and reversed.

[screen]
",
    );
    let lines = |styles: &mut [(&str, &mut Style)]| {
        let lines = styles.iter();
        let lines = lines.map(|(name, style)| format!("# {name} = {}\n", describe(style)));
        lines.collect::<String>()
    };
    text += &lines(&mut theme.screen());
    text += "\n[code]\n";
    text += &lines(&mut theme.code());
    text
}

fn describe(style: &Style) -> String {
    let colour = |colour: Option<Color>| match colour? {
        Color::Indexed(number) => Some(number.to_string()),
        colour => {
            let known = COLOURS.iter().find(|(_, known)| *known == colour)?;
            Some(format!("\"{}\"", known.0))
        }
    };
    let mut parts = Vec::new();
    parts.extend(colour(style.fg).map(|c| format!("fg = {c}")));
    parts.extend(colour(style.bg).map(|c| format!("bg = {c}")));
    for (name, modifier) in MODIFIERS {
        if style.add_modifier.contains(modifier) {
            parts.push(format!("{name} = true"));
        }
    }
    format!("{{ {} }}", parts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_changes_only_what_it_lists() {
        for (base, theme) in THEMES {
            let mut expected = theme;
            assert_eq!(parse(&format!("base = '{base}'")), Ok(theme));
            expected.selection.bg = Some(Color::Indexed(24));
            for (name, style) in expected.code() {
                match name {
                    "comment" => style.fg = Some(Color::Red),
                    "keyword" => {
                        style.fg = Some(Color::Indexed(176));
                        style.add_modifier = Modifier::BOLD;
                    }
                    "heading" => style.add_modifier = Modifier::empty(),
                    _ => {}
                }
            }
            let text = format!(
                "base = '{base}'\n[screen]\nselection = {{ bg = 24 }}\n[code]\ncomment = 'red'\n\
                 keyword = {{ fg = 176, bold = true }}\nheading = {{ bold = false }}\n"
            );
            assert_eq!(parse(&text), Ok(expected), "{base}");
        }
        assert_eq!(parse(""), Ok(Theme::TERMINAL));
    }

    #[test]
    fn every_name_has_its_own_effect() {
        let mut seen = vec![Theme::TERMINAL];
        let mut dark = Theme::DARK;
        let screen = dark.screen().map(|(name, _)| ("screen", name));
        let code = dark.code().map(|(name, _)| ("code", name));
        for (section, name) in screen.into_iter().chain(code) {
            let theme = parse(&format!("[{section}]\n{name} = 99")).unwrap();
            assert!(!seen.contains(&theme), "{name}");
            seen.push(theme);
        }
    }

    #[test]
    fn colours_go_where_they_are_expected() {
        // It is reversed in the base, which would colour the text.
        let theme = parse("[screen]\nbar = { bg = 24 }").unwrap();
        assert_eq!(theme.bar, Style::new().bg(Color::Indexed(24)));
        let theme = parse("[screen]\nbar = { bg = 24, reversed = true }").unwrap();
        assert!(theme.bar.add_modifier.contains(Modifier::REVERSED));
        // The rest of the background follows that of the text.
        let text = "base = 'dark'\n[screen]\ntext = { bg = 17 }\ndim = { bg = 18 }";
        let theme = parse(text).unwrap();
        let backgrounds = [
            theme.dim,
            theme.thinking,
            theme.current_number,
            theme.current_tab,
        ];
        let backgrounds = backgrounds.map(|style| style.bg.unwrap());
        assert_eq!(backgrounds, [18, 17, 17, 17].map(Color::Indexed));
    }

    #[test]
    fn the_template_shows_the_dark_theme() {
        assert_eq!(parse(&template()), Ok(Theme::DARK));
        let is_name = |line: &&str| line.contains(" = ");
        let lines = template();
        let lines: Vec<_> = lines
            .lines()
            .filter(|line| is_name(line) || line.starts_with('['))
            .map(|line| line.trim_start_matches("# ").replace("base = \"dark\"", ""))
            .collect();
        let text = format!("base = 'dark'\n{}", lines.join("\n"));
        assert_eq!(text.matches(" = {").count(), 25);
        assert_eq!(parse(&text), Ok(Theme::DARK));
    }

    #[test]
    fn mistakes_in_a_theme_are_explained() {
        for (text, expected) in [
            ("base = 'mine'", "base must be one of"),
            ("[code]\nx =", "line 2"),
            ("[code]\nkey = 1", "[code] has no \"key\""),
            ("[code]\ntype = 256", "[code] type: 256 is not a colour"),
            ("[screen]\ntext = '#ffffff'", "is not a colour"),
            ("[screen]\nbar = { bold = 1 }", "bold must be true or false"),
            (
                "[screen]\nbar = { blink = true }",
                "a style has no \"blink\"",
            ),
            ("code = 1", "code must be a section"),
            ("colour = 1", "no \"colour\" in a theme"),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        for name in ["", ".x", "a/b", "../x"] {
            assert!(!is_name(name), "{name}");
        }
    }
}
