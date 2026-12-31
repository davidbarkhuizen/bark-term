//! Exporting the dialog in front.

use std::path::{Path, PathBuf};
use std::time::Instant;

use yoke_core::Rope;
use yoke_workspace::{Fingerprint, SaveError};

use super::{App, ONLY_IN_DIALOG};
use crate::app::{Focus, shown, shown_folder};
use crate::disk::{self, Job};
use crate::export::{Export, Format, Version, zone};
use crate::prompt::{Action, Item, List, PathField, Prompt};

impl App {
    pub(in crate::app) fn choose_export(&mut self) {
        let Some(dialog) = &self.document().dialog else {
            self.notice = ONLY_IN_DIALOG.into();
            return;
        };
        if dialog.is_empty() {
            self.notice = "there is nothing in this dialog yet".into();
            return;
        }
        if dialog.running.is_some() {
            // Half a reply would look like a whole one.
            self.notice = "a reply is still arriving: wait for it, or stop it".into();
            return;
        }
        let item = |title: &str, note: &str, format, version| Item {
            title: title.into(),
            note: note.into(),
            action: Action::Export(format, version),
        };
        let items = vec![
            item(
                "Markdown, summary",
                "opens in a tab",
                Format::Markdown,
                Version::Summary,
            ),
            item(
                "Markdown, detail",
                "opens in a tab; with file contents and system prompt",
                Format::Markdown,
                Version::Detail,
            ),
            item(
                "HTML, summary",
                "saves a file",
                Format::Html,
                Version::Summary,
            ),
            item(
                "HTML, detail",
                "saves a file; with file contents and system prompt",
                Format::Html,
                Version::Detail,
            ),
        ];
        self.prompt = Some(Prompt::List(List::new("Export dialog", items)));
    }

    pub(in crate::app) fn export(&mut self, format: Format, version: Version) {
        let Some(dialog) = &self.document().dialog else {
            return;
        };
        let export = Export::of(dialog.exchanges(), version, &zone());
        let folder = shown_folder(&self.workspace_folder());
        if format == Format::Html {
            let text = Rope::from_str(&export.html());
            let start = folder + &export.name("html");
            self.prompt = Some(Prompt::ExportTo(text, PathField::new("Save as", &start)));
            return;
        }
        self.add_untitled(Rope::from_str(&export.markdown()));
        self.focus = Focus::Editor;
        let document = self.document();
        // It is nowhere else, so closing it asks.
        document.saved = None;
        document.keep_soon(Instant::now());
        let id = document.id;
        self.ask_where_from(id, &(folder + &export.name("md")));
    }

    pub(in crate::app) fn save_export(&mut self, path: PathBuf, expected: Fingerprint, text: Rope) {
        let job = Job::Export(disk::Export {
            path,
            text,
            expected,
            open: self.other_paths(None),
            workspace: self.tree.as_ref().map(|tree| tree.root.clone()),
        });
        if self.disk.send(job).is_ok() {
            self.exporting += 1;
        } else {
            self.notice = "NOT saved: the part of yoke that writes files has failed".into();
        }
    }

    pub(in crate::app) fn exported(
        &mut self,
        path: &Path,
        text: Rope,
        result: Result<(), SaveError>,
    ) {
        self.exporting -= 1;
        match result {
            Ok(()) => {
                self.notice = format!("exported to {}", shown(path));
                // Quitting waits for it.
                self.advance();
            }
            // Deleted since the question. There is nothing to overwrite.
            Err(SaveError::Changed(Fingerprint::Absent)) => {
                self.save_export(path.to_owned(), Fingerprint::Absent, text);
            }
            Err(SaveError::Changed(found)) => {
                let action = Action::OverwriteExport(path.to_owned(), found, text);
                self.ask(
                    format!("{} already exists.", shown(path)),
                    vec![('o', "Overwrite it", action)],
                );
            }
            Err(error) => {
                self.flow = None;
                self.notice = format!("NOT saved: {}: {error}", shown(path));
            }
        }
    }
}
