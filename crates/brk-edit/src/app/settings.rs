//! Keeps the settings and their file alike, whichever of them changes.

use std::path::Path;
use std::time::Instant;

use super::{App, CHECK_AFTER, is_file};
use crate::config::{self, Settings};
use crate::disk::{Change, Job};

impl App {
    pub(super) fn is_settings(&self, path: &Path) -> bool {
        is_file(&self.files.settings, path)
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
                "the part of brk-edit that writes files has failed"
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
}
