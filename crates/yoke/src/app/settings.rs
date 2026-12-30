//! Keeps the settings, the theme and their files alike, whichever changes.

use std::path::{Path, PathBuf, absolute};
use std::time::Instant;

use yoke_tui::{THEMES, Theme, printable};

use super::{App, CHECK_AFTER};
use crate::config::{self, Settings};
use crate::disk::{Change, Job};
use crate::prompt::{Action, Item, List, Prompt};
use crate::themes::{self, Found};

/// Why a theme was asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The settings were saved in a tab.
    Saved,
    /// Change Theme, which keeps it in the settings if it is valid.
    Chosen,
    /// A file has changed.
    Followed,
}

/// A file that configures yoke.
pub enum ConfigFile {
    Settings,
    Keys,
    Llm,
    /// With the name of the theme.
    Theme(String),
}

pub struct Asked {
    request: u64,
    why: Why,
}

/// Whether two paths lead to one file, which need not exist yet.
fn is_file(file: &Option<PathBuf>, path: &Path) -> bool {
    let resolved = |path: &Path| {
        path.canonicalize().ok().or_else(|| {
            let path = absolute(path).ok()?;
            Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?))
        })
    };
    file.as_ref().is_some_and(|file| {
        file == path || resolved(file).is_some_and(|file| resolved(path) == Some(file))
    })
}

pub fn theme_notice(name: &str, error: &str) -> String {
    format!("theme \"{name}\" not applied: {error}")
}

impl App {
    pub(super) fn is_settings(&self, path: &Path) -> bool {
        is_file(&self.files.settings, path)
    }

    /// Which configuration file a path is, if it is one.
    pub(super) fn config_file(&self, path: &Path) -> Option<ConfigFile> {
        if self.is_settings(path) {
            Some(ConfigFile::Settings)
        } else if is_file(&self.files.keys, path) {
            Some(ConfigFile::Keys)
        } else if is_file(&self.files.llm, path) {
            Some(ConfigFile::Llm)
        } else {
            self.theme_at(path).map(ConfigFile::Theme)
        }
    }

    /// Writes a setting that a command has changed to the file.
    pub(super) fn change_setting(&mut self, name: &'static str, value: String, notice: String) {
        let unsaved = self.settings_tab();
        let unsaved = unsaved.is_some_and(|index| self.documents[index].modified());
        let error = match self.files.settings.clone() {
            None => "there is no home folder for settings",
            // Writing now would make the two conflict.
            Some(_) if unsaved => "settings.toml has unsaved changes",
            Some(path) => {
                let change = Change {
                    path,
                    name,
                    value,
                    notice: notice.clone(),
                    in_use: self.settings.clone(),
                };
                if self.disk.send(Job::ChangeSetting(change)).is_ok() {
                    self.settings_changing += 1;
                    self.notice = notice;
                    return;
                }
                "the part of yoke that writes files has failed"
            }
        };
        self.notice = format!("{notice}, but not kept: {error}");
    }

    /// The document that is the settings file, if it is open.
    fn settings_tab(&self) -> Option<usize> {
        self.documents.iter().position(|d| {
            let path = d.path.as_deref();
            path.is_some_and(|path| self.is_settings(path))
        })
    }

    pub(super) fn setting_changed(&mut self, notice: &str, result: Result<String, String>) {
        self.settings_changing -= 1;
        // While more of our own changes are on their way, it is out of date.
        let last = self.settings_changing == 0;
        match result {
            Ok(text) => {
                // It may hold changes by others too.
                if last && let Ok(settings) = config::parse_settings(&text) {
                    self.follow_file(settings);
                    self.settings_seen = Ok(Some(text));
                }
                if let Some(index) = self.settings_tab() {
                    self.check(index);
                }
                // The folder may be new.
                self.watch();
            }
            Err(error) => {
                self.notice = format!("{notice}, but not kept: {error}");
                // An earlier one may have been written.
                self.settings_due = Some(Instant::now());
            }
        }
    }

    /// Applies what has changed in the file, and says whether anything has.
    fn follow_file(&mut self, now: Settings) -> bool {
        let before = self.settings.clone();
        self.settings.follow(&self.settings_in_file, now.clone());
        self.settings_in_file = now;
        if self.settings.theme != before.theme {
            self.use_theme(Why::Followed);
        }
        self.settings != before
    }

    /// Reads the file again if it is time to.
    pub(super) fn read_settings(&mut self, now: Instant) {
        if self.settings_due.is_some_and(|due| due <= now) {
            self.settings_due = None;
            if let Some(path) = self.files.settings.clone() {
                self.send(Job::ReadSettings(path));
            }
        }
    }

    pub(super) fn settings_read(&mut self, read: Result<Option<String>, String>) {
        if self.settings_changing > 0 {
            // This may be from before our own change.
            self.settings_due = Some(Instant::now() + CHECK_AFTER);
            return;
        }
        if read == self.settings_seen {
            return;
        }
        self.settings_seen = read.clone();
        let result = match read {
            // Deleted, which changes nothing until the next start.
            Ok(None) => return,
            Ok(Some(text)) => config::parse_settings(&text),
            Err(error) => Err(error),
        };
        match result {
            Ok(settings) => {
                // The message must not hide one that matters more.
                if self.follow_file(settings) && self.notice.is_empty() {
                    self.notice = "settings applied from the file".into();
                }
            }
            Err(error) => self.notice = format!("settings file not applied: {error}"),
        }
    }

    // ---- themes ----

    /// The name of the theme that a file is for, if it is a theme's file.
    fn theme_at(&self, path: &Path) -> Option<String> {
        if self.theme_file.as_deref() == Some(path) {
            return Some(self.settings.theme.clone());
        }
        let path = absolute(path).ok()?;
        let here = is_file(&self.files.themes, path.parent()?);
        Some(themes::name_of(&path).filter(|_| here)?.to_owned())
    }

    /// Applies the theme that the settings name. Only a built-in one needs no
    /// disk, and is in use when this returns true.
    pub(super) fn use_theme(&mut self, why: Why) -> bool {
        self.ask_for_theme(self.settings.theme.clone(), why)
    }

    pub(super) fn ask_for_theme(&mut self, name: String, why: Why) -> bool {
        let chosen = self.theme_asked.as_ref();
        let chosen = chosen.is_some_and(|asked| asked.why == Why::Chosen);
        // What the user has just chosen comes first.
        let later = chosen && why == Why::Followed;
        if let Some(theme) = Theme::named(&name) {
            self.theme = theme;
            self.theme_file = None;
            self.theme_error = None;
            if !later {
                self.theme_asked = None;
            }
            self.watch();
            if why == Why::Chosen {
                self.keep_theme(name);
            }
            return true;
        }
        if later {
            self.theme_due = Some(Instant::now() + CHECK_AFTER);
            return false;
        }
        self.last_id += 1;
        let request = self.last_id;
        self.theme_asked = Some(Asked { request, why });
        self.send(Job::FindTheme {
            request,
            folder: self.files.themes.clone(),
            name,
        });
        false
    }

    /// Makes a theme that is in use the one that the settings name.
    fn keep_theme(&mut self, name: String) {
        let value = toml::Value::from(name.as_str()).to_string();
        let notice = format!("theme: {name}");
        self.settings.theme = name;
        self.change_setting("theme", value, notice);
    }

    /// Offers the built-in themes and then the user's own.
    pub(super) fn choose_theme(&mut self, own: Vec<String>) {
        let built_in = THEMES.iter().map(|(name, _)| (*name).to_owned());
        let item = |name: String| Item {
            title: printable(&name),
            note: if name == self.settings.theme {
                "in the settings".into()
            } else {
                String::new()
            },
            action: Action::Theme(name),
        };
        let items = built_in.chain(own).map(item).collect();
        self.prompt = Some(Prompt::List(List::new("Theme", items)));
    }

    /// Reads the theme file again if it is time to.
    pub(super) fn read_theme(&mut self, now: Instant) {
        if self.theme_due.is_some_and(|due| due <= now) {
            // One that was asked for earlier may be from before the change.
            self.theme_due = self.theme_asked.as_ref().map(|_| now + CHECK_AFTER);
            if self.theme_asked.is_none() {
                self.use_theme(Why::Followed);
            }
        }
    }

    pub(super) fn theme_found(&mut self, request: u64, name: String, found: Found) {
        let asked = self.theme_asked.take_if(|asked| asked.request == request);
        // Another has been asked for since.
        let Some(asked) = asked else { return };
        if asked.why == Why::Chosen
            && let Err(error) = &found.theme
        {
            self.notice = theme_notice(&name, error);
            return;
        }
        if self.theme_file != found.file {
            self.theme_file = found.file;
            self.watch();
        }
        let before = (self.theme, self.theme_error.take());
        self.theme_error = found.theme.as_ref().err().cloned();
        if let Ok(theme) = found.theme {
            self.theme = *theme;
        }
        match (&self.theme_error, asked.why) {
            (None, Why::Chosen) => self.keep_theme(name),
            (None, Why::Saved) => self.notice = "saved and applied".into(),
            (None, Why::Followed) => {
                if self.theme != before.0 && self.notice.is_empty() {
                    self.notice = "theme applied from its file".into();
                }
            }
            (Some(error), Why::Saved) => {
                self.notice = format!("saved, but {}", theme_notice(&name, error));
            }
            // It was said already.
            (error, Why::Followed) if *error == before.1 => {}
            (Some(error), _) => self.notice = theme_notice(&name, error),
        }
    }

    /// Applies a theme's file that was saved in a tab, if it is in use.
    pub(super) fn theme_saved(&mut self, name: &str, text: &str) -> Option<Result<(), String>> {
        if Theme::named(name).is_some() {
            self.notice = format!("saved, but not used: \"{name}\" is a built-in theme");
            return None;
        }
        let theme = themes::parse(text);
        if name != self.settings.theme {
            if let Err(error) = theme {
                self.notice = format!("saved, but this theme is not valid: {error}");
            }
            return None;
        }
        self.theme_error = theme.as_ref().err().cloned();
        Some(theme.map(|theme| self.theme = theme))
    }
}
