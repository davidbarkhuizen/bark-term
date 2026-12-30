//! Settings that can be different for single projects: the toolboxes, and the
//! user's own instructions.

use std::env;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::tools::{Boxes, State, Toolbox};

/// The most characters of instructions, general ones and those of a project
/// together.
const LONGEST: usize = 8_000;

/// Something in general, and for the projects in some folders.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Scoped<T> {
    general: T,
    projects: Vec<(PathBuf, T)>,
}

impl<T: Default> Default for Scoped<T> {
    fn default() -> Self {
        Self {
            general: T::default(),
            projects: Vec::new(),
        }
    }
}

impl<T> Scoped<T> {
    /// Reads a section. `one` reads what can be there in general and for each
    /// project.
    fn read(mut values: Table, one: impl Fn(Table) -> Result<T, String>) -> Result<Self, String> {
        let projects = match values.remove("projects") {
            None => Vec::new(),
            Some(Value::Array(projects)) => projects,
            Some(_) => return Err("projects must be written as [[….projects]]".into()),
        };
        let project = |value| {
            let Value::Table(mut values) = value else {
                return Err("projects must be written as [[….projects]]".to_owned());
            };
            let folder = values.remove("folder");
            let folder = folder.as_ref().and_then(Value::as_str);
            let folder = folder.ok_or("each project needs a folder, as text")?;
            Ok((real(absolute(folder)?), one(values)?))
        };
        Ok(Self {
            projects: projects
                .into_iter()
                .map(project)
                .collect::<Result<_, _>>()?,
            general: one(values)?,
        })
    }

    /// What is said for the nearest folder that the project is in.
    fn nearest(&self, project: &Path) -> Option<&T> {
        if self.projects.is_empty() {
            return None;
        }
        let project = real(project.to_owned());
        let fit = self.projects.iter();
        let fit = fit.filter(|(folder, _)| project.starts_with(folder));
        let nearest = fit.max_by_key(|(folder, _)| folder.components().count());
        nearest.map(|(_, one)| one)
    }
}

/// Without links, if it is there.
fn real(path: PathBuf) -> PathBuf {
    path.canonicalize().unwrap_or(path)
}

/// `~/` is the user's own folder.
fn absolute(folder: &str) -> Result<PathBuf, String> {
    let path = match folder.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            let home = env::var_os("HOME").ok_or("HOME is not set")?;
            PathBuf::from(home).join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(folder),
    };
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(format!("the folder {folder} must begin with / or ~/"))
    }
}

/// The states of some toolboxes. The others are as they would be otherwise.
type States = Vec<(Toolbox, State)>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Toolboxes(Scoped<States>);

impl Toolboxes {
    pub fn read(values: Table) -> Result<Self, String> {
        let one = |values: Table| {
            let states = values.into_iter().map(|(name, state)| {
                let toolbox = Toolbox::named(&name);
                let toolbox = toolbox.ok_or_else(|| format!("there is no toolbox \"{name}\""))?;
                let state = state.as_str().and_then(State::parse);
                let state = state.ok_or_else(|| format!("{name} must be off, offer or open"))?;
                Ok((toolbox, state))
            });
            states.collect::<Result<_, String>>()
        };
        Scoped::read(values, one).map(Self)
    }

    /// For a dialog that begins now, in this project if one is open.
    pub fn boxes(&self, project: Option<&Path>) -> Boxes {
        let mut boxes = Boxes::default();
        let nearest = project.and_then(|project| self.0.nearest(project));
        for (toolbox, state) in self.0.general.iter().chain(nearest.into_iter().flatten()) {
            boxes.set(*toolbox, *state);
        }
        boxes
    }
}

/// What the user tells every model, or every model in a project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Instructions(Scoped<String>);

impl Instructions {
    pub fn read(values: Table) -> Result<Self, String> {
        let one = |values: Table| {
            let mut text = String::new();
            for (name, value) in values {
                if name != "instructions" {
                    return Err(format!("there is no setting \"{name}\" there"));
                }
                let given = value.as_str().ok_or("instructions must be text")?;
                given.trim().clone_into(&mut text);
            }
            Ok(text)
        };
        let read = Scoped::read(values, one)?;
        let length = |text: &String| text.chars().count();
        let longest = read.projects.iter().map(|(_, text)| length(text)).max();
        if length(&read.general) + longest.unwrap_or(0) > LONGEST {
            return Err(format!(
                "instructions can have {LONGEST} characters, together with those of a project"
            ));
        }
        Ok(Self(read))
    }

    /// The general ones first. Empty if there are none.
    pub fn text(&self, project: Option<&Path>) -> String {
        let nearest = project.and_then(|project| self.0.nearest(project));
        let texts = [Some(&self.0.general), nearest].into_iter().flatten();
        let texts: Vec<_> = texts.filter(|text| !text.is_empty()).cloned().collect();
        texts.join("\n\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    fn table(text: &str) -> Table {
        text.parse().unwrap()
    }

    #[test]
    fn the_nearest_folder_counts() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        for name in ["code/boot/loader", "code/bootleg", "other"] {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        symlink(root.join("code/boot"), root.join("link")).unwrap();
        let at = |name: &str| root.join(name);
        let text = format!(
            "time = \"off\"\n\
             [[projects]]\nfolder = \"{0}/link\"\ntime = \"open\"\n\
             [[projects]]\nfolder = \"{0}/code\"\nproject = \"offer\"\n",
            root.display()
        );
        let toolboxes = Toolboxes::read(table(&text)).unwrap();
        let states = |project: Option<&Path>| {
            let boxes = toolboxes.boxes(project);
            (boxes.state(Toolbox::Project), boxes.state(Toolbox::Time))
        };
        assert_eq!(states(None), (State::Open, State::Off));
        assert_eq!(states(Some(&at("other"))), (State::Open, State::Off));
        assert_eq!(states(Some(&at("code"))), (State::Offer, State::Off));
        // Not below code/boot, although it begins with the same letters.
        assert_eq!(
            states(Some(&at("code/bootleg"))),
            (State::Offer, State::Off)
        );
        // By a link, and nearer than code, whose settings do not count then.
        for name in ["code/boot", "code/boot/loader", "link/loader"] {
            assert_eq!(states(Some(&at(name))), (State::Open, State::Open));
        }
        // What is said when nothing is.
        let boxes = Toolboxes::default().boxes(None);
        assert_eq!(boxes.state(Toolbox::Project), State::Open);
        assert_eq!(boxes.state(Toolbox::Time), State::Offer);
    }

    #[test]
    fn instructions_are_joined() {
        let text = "instructions = \" Be brief. \"\n\
                    [[projects]]\nfolder = \"/a\"\ninstructions = \"Intel syntax.\"\n";
        let instructions = Instructions::read(table(text)).unwrap();
        assert_eq!(instructions.text(None), "Be brief.");
        assert_eq!(instructions.text(Some(Path::new("/b"))), "Be brief.");
        assert_eq!(
            instructions.text(Some(Path::new("/a/c"))),
            "Be brief.\n\nIntel syntax."
        );
        assert_eq!(Instructions::default().text(None), "");
    }

    #[test]
    fn mistakes_are_explained() {
        let boxes = |text| Toolboxes::read(table(text)).unwrap_err();
        assert_eq!(boxes("tme = \"open\""), "there is no toolbox \"tme\"");
        assert_eq!(boxes("time = true"), "time must be off, offer or open");
        assert_eq!(
            boxes("[[projects]]\ntime = \"open\""),
            "each project needs a folder, as text"
        );
        assert_eq!(
            boxes("[[projects]]\nfolder = \"code\""),
            "the folder code must begin with / or ~/"
        );
        assert!(boxes("projects = 1").starts_with("projects must be written as"));
        let prompt = |text: &str| Instructions::read(table(text)).unwrap_err();
        assert_eq!(prompt("text = \"a\""), "there is no setting \"text\" there");
        let long = "é".repeat(LONGEST / 2 + 1);
        let text = format!(
            "instructions = \"{long}\"\n[[projects]]\nfolder = \"/a\"\ninstructions = \"{long}\""
        );
        assert!(prompt(&text).starts_with("instructions can have 8000 characters"));
    }
}
