//! What a language model can do in a project: list, read and search its files.
//! Nothing here changes anything, or knows about servers and the interface.
//!
//! A model is not trusted, and neither is a file that it has read. So nothing
//! here reaches a file that project search would leave out.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use serde_json::{Map, Value, json};
use yoke_core::{Query, Rope};
use yoke_llm::{Call, Tool, Usage};
use yoke_project::{LoadError, OpenText, Search, SearchEvent, files, load};

/// How often a model may use tools for one question.
pub const STEPS: usize = 20;

/// The most characters of one result.
const LONGEST: usize = 16_000;

/// Beyond this many files, a list has only what is directly in the folder.
const FILES: usize = 300;

/// The most lines that a search returns.
const LINES: usize = 100;

pub const NO_MORE: &str = "no more tools for this question: answer with what you have";
pub const FULL: &str = "not sent: the context is nearly full. Answer with what you have";

/// The tools as the model sees them. Always the same, for the server's cache.
pub fn all() -> Vec<Tool> {
    let text = |what: &str| json!({ "type": "string", "description": what });
    let number = |what: &str| json!({ "type": "integer", "description": what });
    let flag = |what: &str| json!({ "type": "boolean", "description": what });
    let folder = "Relative to the project folder. Default: the whole project";
    let tool = |name, description, properties: Value, required: &[&str]| Tool {
        name,
        description,
        parameters: json!({ "type": "object", "properties": properties, "required": required }),
    };
    vec![
        tool(
            "list_files",
            "List the files in the user's project, or in one of its folders and all folders \
             below it. If there are many, lists only what is directly in the folder. Files \
             that Git ignores are left out here and in the other tools, so they may exist.",
            json!({ "folder": text(folder) }),
            &[],
        ),
        tool(
            "read_file",
            "Read lines of a text file in the user's project, with line numbers. Returns at \
             most 16000 characters, and says how to get the rest.",
            json!({
                "path": text("Relative to the project folder, such as src/main.rs"),
                "first_line": number("Counting from 1. Default: 1"),
                "line_count": number("Default: as many as fit"),
            }),
            &["path"],
        ),
        tool(
            "search_files",
            "Find lines in the files of the user's project. Returns at most 100 lines, each \
             as path:line: text.",
            json!({
                "pattern": text("What to find, within one line"),
                "regex": flag("The pattern is a regular expression. Default: false"),
                "match_case": flag("Default: false"),
                "folder": text(folder),
            }),
            &["pattern"],
        ),
    ]
}

/// What came of a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// What was called, for the user. It comes from the model, so it is not
    /// safe to show as it is.
    pub label: String,
    /// What the model gets.
    pub result: String,
    pub failed: bool,
    /// What the user should know, but the model should not.
    pub why: Option<String>,
}

impl Outcome {
    /// One that was kept in a file.
    pub fn again(call: &Call, result: String, failed: bool, why: Option<String>) -> Self {
        Self {
            label: label(call),
            result,
            failed,
            why,
        }
    }

    /// For a call that is not run, or whose result is not sent.
    pub fn refused(call: &Call, why: &str) -> Self {
        Self {
            label: label(call),
            result: format!("error: {why}"),
            failed: true,
            why: None,
        }
    }
}

/// Whether some results leave room in the context. Three characters are taken
/// for one token, which is on the safe side.
pub fn fits(context: Option<u64>, usage: Usage, outcomes: &[Outcome]) -> bool {
    let new: usize = outcomes.iter().map(|o| o.result.chars().count()).sum();
    let used = usage.read + usage.written + new as u64 / 3;
    context.is_none_or(|size| used <= size / 5 * 4)
}

/// A project as it is when a step begins.
pub struct Project {
    root: PathBuf,
    /// Refused even inside the project.
    private: Vec<PathBuf>,
    /// By their real paths.
    open: HashMap<PathBuf, OpenText>,
}

struct Failure {
    /// For the model.
    error: String,
    why: Option<&'static str>,
}

impl From<String> for Failure {
    fn from(error: String) -> Self {
        Self { error, why: None }
    }
}

type Found = Result<String, Failure>;

impl Project {
    pub fn new(
        root: &Path,
        private: &[PathBuf],
        open: HashMap<PathBuf, OpenText>,
    ) -> io::Result<Self> {
        let private = private.iter().filter_map(|path| path.canonicalize().ok());
        Ok(Self {
            root: root.canonicalize()?,
            private: private.collect(),
            open,
        })
    }

    /// Runs a call. If it is cancelled, the outcome means nothing.
    pub fn run(&self, call: &Call, cancel: &AtomicBool) -> Outcome {
        let found = Arguments::of(call).and_then(|arguments| match call.name.as_str() {
            "list_files" => self.list(&arguments, cancel),
            "read_file" => self.read(&arguments, cancel),
            _ => self.search(&arguments, cancel),
        });
        let failed = found.is_err();
        let (result, why) = match found {
            Ok(result) => (result, None),
            Err(Failure { error, why }) => (format!("error: {error}"), why),
        };
        Outcome {
            label: label(call),
            result,
            failed,
            why: why.map(str::to_owned),
        }
    }

    /// Where a path of the model's leads, and the files there that it may see.
    fn reach(
        &self,
        path: &str,
        cancel: &AtomicBool,
    ) -> Result<(PathBuf, Vec<PathBuf>), &'static str> {
        let real = self.root.join(path).canonicalize();
        let real = real.map_err(|_| "not there")?;
        if !real.starts_with(&self.root) {
            return Err("outside the project");
        }
        if self.private.iter().any(|private| real.starts_with(private)) {
            return Err("yoke's own files are private");
        }
        let mut found = files(&self.root, &real, cancel);
        found.retain(|file| !self.private.iter().any(|p| file.starts_with(p)));
        if found.is_empty() {
            return Err("ignored by Git, empty, or not a file");
        }
        Ok((real, found))
    }

    /// The model is not told why, or it might ask the user to change it.
    fn folder(
        &self,
        arguments: &Arguments,
        cancel: &AtomicBool,
    ) -> Result<(PathBuf, Vec<PathBuf>), Failure> {
        let folder = arguments.text("folder")?.unwrap_or(".");
        let (real, found) = self.reach(folder, cancel).map_err(|why| Failure {
            error: format!("there are no files in {folder} in the project"),
            why: Some(why),
        })?;
        if found == [real.clone()] {
            return Err(format!("{folder} is a file, not a folder").into());
        }
        Ok((real, found))
    }

    fn name(&self, path: &Path) -> String {
        let path = path.strip_prefix(&self.root).unwrap_or(path);
        path.to_string_lossy().into_owned()
    }

    fn list(&self, arguments: &Arguments, cancel: &AtomicBool) -> Found {
        let (folder, found) = self.folder(arguments, cancel)?;
        let mut names: Vec<_> = found.iter().map(|file| self.name(file)).collect();
        if found.len() > FILES {
            // Folders are counted, and stand among the files in order.
            let mut direct: BTreeMap<PathBuf, usize> = BTreeMap::new();
            for file in &found {
                let inside = file.strip_prefix(&folder).unwrap_or(file);
                let mut parts = inside.components();
                let first = parts.next().map(|part| folder.join(part));
                let below = usize::from(parts.next().is_some());
                *direct.entry(first.unwrap_or_default()).or_default() += below;
            }
            let name = |(path, count): (&PathBuf, &usize)| match count {
                0 => self.name(path),
                1 => format!("{}/ (1 file)", self.name(path)),
                _ => format!("{}/ ({count} files)", self.name(path)),
            };
            names = direct.iter().map(name).collect();
        }
        let total = names.len();
        let (mut list, shown) = lines(names.into_iter().take(FILES));
        if shown < total {
            list += &format!("[the first {shown} of {total}. Use search_files, or a folder]");
        } else if found.len() > FILES {
            list += &format!(
                "[{} files in all. Use a folder to see what is in it]",
                found.len()
            );
        }
        Ok(list)
    }

    fn read(&self, arguments: &Arguments, cancel: &AtomicBool) -> Found {
        let path = arguments.needed("path")?;
        let missing = |why| Failure {
            error: format!("there is no file {path} in the project"),
            why: Some(why),
        };
        let first = arguments.number("first_line")?.unwrap_or(1);
        let count = arguments.number("line_count")?.unwrap_or(usize::MAX);
        let (real, found) = self.reach(path, cancel).map_err(missing)?;
        if found != [real.clone()] {
            return Err(format!("{path} is a folder: use list_files").into());
        }
        let (text, lossy) = match self.open.get(&real) {
            Some(open) => (open.text.clone(), open.lossy),
            None => match load(&real) {
                Ok(loaded) if loaded.binary => {
                    return Err(format!("{path} is a binary file").into());
                }
                Ok(loaded) => (loaded.text, loaded.lossy),
                Err(error @ LoadError::TooLarge) => return Err(format!("{path} is {error}").into()),
                Err(_) => return Err(missing("it cannot be read")),
            },
        };
        let mut result = numbered(&text, first, count)
            .ok_or_else(|| format!("{path} has only {} lines", line_count(&text)))?;
        if lossy {
            result += "[not valid UTF-8: some characters are replaced]";
        }
        Ok(result)
    }

    fn search(&self, arguments: &Arguments, cancel: &AtomicBool) -> Found {
        let pattern = arguments.needed("pattern")?;
        let regex = arguments.flag("regex")?;
        let query = Query::new(pattern, regex, arguments.flag("match_case")?, false);
        let query = query.map_err(|error| {
            // The last line says what is wrong. The others draw it.
            let error = error.to_string();
            let last = error.lines().last().unwrap_or_default();
            last.trim_start_matches("error: ").to_owned()
        })?;
        let (_, seen) = self.folder(arguments, cancel)?;
        // The search takes in a tab whose file is gone, and nothing then says
        // whether Git ignores it.
        let open = self.open.iter().filter(|(path, _)| path.exists());
        let open = open.map(|(path, open)| {
            let open = OpenText {
                text: open.text.clone(),
                ..*open
            };
            (path.clone(), open)
        });
        let events = Mutex::new(Vec::new());
        // From the top, as the rules of a folder do not say whether the folder
        // itself is ignored.
        Search {
            folder: &self.root,
            query: &query,
            template: None,
            open: open.collect(),
            cancel,
        }
        .run(|event| {
            if let Ok(mut events) = events.lock() {
                events.push(event);
            }
        });
        let mut found = Vec::new();
        let (mut unread, mut cut) = (0, false);
        let visible = |path: &Path| seen.binary_search_by(|s| s.as_path().cmp(path)).is_ok();
        for event in events.into_inner().unwrap_or_default() {
            match event {
                SearchEvent::File(file) if visible(&file.path) => found.push(file),
                SearchEvent::File(_) => {}
                SearchEvent::Finished {
                    incomplete,
                    cut_short,
                    ..
                } => {
                    unread = incomplete.iter().filter(|(path, _)| visible(path)).count();
                    cut = cut_short;
                }
            }
        }
        // They come in any order.
        found.sort_by(|a, b| a.path.cmp(&b.path));
        let mut all = Vec::new();
        for file in found {
            let name = self.name(&file.path);
            let mut matches = file.matches;
            matches.dedup_by_key(|m| m.line);
            all.extend(
                matches
                    .into_iter()
                    .map(|m| format!("{name}:{}: {}", m.line + 1, m.excerpt)),
            );
        }
        let total = all.len();
        let (mut result, shown) = lines(all.into_iter().take(LINES));
        if total == 0 {
            result += "[nothing found]\n";
        } else if shown < total {
            result += &format!(
                "[the first {shown} of {total} lines. Use a longer pattern, or a folder]\n"
            );
        }
        if cut {
            result += "[the search stopped early: there were too many matches]\n";
        }
        if unread > 0 {
            result += &format!("[{unread} of the files could not be searched completely]\n");
        }
        Ok(result)
    }
}

/// As many lines as fit, and how many those are.
fn lines(all: impl Iterator<Item = String>) -> (String, usize) {
    let (mut text, mut length, mut count) = (String::new(), 0, 0);
    for line in all {
        length += line.chars().count() + 1;
        if length > LONGEST {
            break;
        }
        text += &line;
        text.push('\n');
        count += 1;
    }
    (text, count)
}

/// What is after the last line end counts only if there is something.
fn line_count(text: &Rope) -> usize {
    let count = text.len_lines();
    count - usize::from(text.line(count - 1).len_chars() == 0)
}

/// Lines of a file with their numbers, from `first` on. None if there is no
/// such line.
fn numbered(text: &Rope, first: usize, count: usize) -> Option<String> {
    let total = line_count(text);
    if total == 0 && first == 1 {
        return Some("[the file is empty]\n".into());
    }
    if first > total {
        return None;
    }
    let wanted = count.min(total - first + 1);
    let line = |number: usize| {
        // More could not be shown, and a line can be very long.
        let start: String = text.line(number - 1).chars().take(LONGEST + 2).collect();
        format!("{number}: {}", start.trim_end_matches(['\n', '\r']))
    };
    let (mut result, mut shown) = lines((first..first + wanted).map(line));
    if shown == 0 {
        result = line(first).chars().take(LONGEST).collect();
        result += "\n[this line is cut off: it is too long]\n";
        shown = 1;
    }
    let last = first + shown - 1;
    if shown < wanted {
        let next = last + 1;
        result += &format!(
            "[lines {first}-{last} of {total}. Call read_file again with first_line {next} for more]\n"
        );
    } else if shown < total {
        result += &format!("[lines {first}-{last} of {total}]\n");
    }
    Some(result)
}

/// The arguments of a call, which are only known to have the right names.
struct Arguments(Map<String, Value>);

impl Arguments {
    fn of(call: &Call) -> Result<Self, Failure> {
        let tools = all();
        let Some(tool) = tools.iter().find(|tool| tool.name == call.name) else {
            let names: Vec<_> = tools.iter().map(|tool| tool.name).collect();
            let names = names.join(", ");
            return Err(format!("no tool named {}; available: {names}", call.name).into());
        };
        // Some models send nothing if there is nothing to say.
        let text = match call.arguments.trim() {
            "" => "{}",
            text => text,
        };
        let Ok(Value::Object(mut given)) = serde_json::from_str(text) else {
            return Err("the arguments must be a JSON object".to_owned().into());
        };
        given.retain(|_, value| !value.is_null());
        let known = &tool.parameters["properties"];
        if let Some(name) = given.keys().find(|name| known.get(name).is_none()) {
            return Err(format!("{} has no argument {name}", call.name).into());
        }
        Ok(Self(given))
    }

    fn text(&self, name: &str) -> Result<Option<&str>, String> {
        let text = |value: &'_ Value| format!("{name} must be text, not {value}");
        let value = self.0.get(name);
        value
            .map(|value| value.as_str().ok_or_else(|| text(value)))
            .transpose()
    }

    fn needed(&self, name: &str) -> Result<&str, String> {
        let given = self.text(name)?.filter(|text| !text.is_empty());
        given.ok_or_else(|| format!("{name} is missing"))
    }

    /// Some models send numbers as text, or with a point.
    fn number(&self, name: &str) -> Result<Option<usize>, String> {
        let Some(value) = self.0.get(name) else {
            return Ok(None);
        };
        let number = match value {
            Value::String(text) => text.trim().parse().ok(),
            value => value.as_f64(),
        };
        let number = number.filter(|n| n.fract() == 0.0 && (1.0..1e15).contains(n));
        let wrong = || format!("{name} must be a whole number of at least 1, not {value}");
        number.map(|n| Some(n as usize)).ok_or_else(wrong)
    }

    fn flag(&self, name: &str) -> Result<bool, String> {
        match self.0.get(name) {
            None => Ok(false),
            Some(Value::Bool(on)) => Ok(*on),
            Some(Value::String(text)) if text == "true" => Ok(true),
            Some(Value::String(text)) if text == "false" => Ok(false),
            Some(value) => Err(format!("{name} must be true or false, not {value}")),
        }
    }
}

/// A call in a few words.
fn label(call: &Call) -> String {
    const MOST: usize = 60;
    let short = |text: &str| match text.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    };
    let mut label = short(&call.name);
    let Ok(arguments) = Arguments::of(call) else {
        return label;
    };
    let text = |name| arguments.text(name).ok().flatten().map(short);
    if let Some(pattern) = text("pattern") {
        label += &format!(" \"{pattern}\"");
    }
    if let Some(path) = text("path").or(text("folder")) {
        label += &format!(" {path}");
    }
    let first = arguments.number("first_line").ok().flatten();
    let count = arguments.number("line_count").ok().flatten();
    match (first, count) {
        (None, None) => {}
        (first, None) => label += &format!(", from line {}", first.unwrap_or(1)),
        (first, Some(count)) => {
            let first = first.unwrap_or(1);
            label += &format!(", lines {first}-{}", first + count - 1);
        }
    }
    label
}

#[cfg(test)]
mod tests;
