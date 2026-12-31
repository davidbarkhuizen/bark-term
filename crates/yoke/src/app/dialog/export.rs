//! Exporting the dialog in front.

use std::time::Instant;

use yoke_core::Rope;

use super::{App, ONLY_IN_DIALOG};
use crate::app::{Focus, shown_folder};
use crate::export::{Export, Version, zone};
use crate::prompt::{Action, Item, List, Prompt};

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
        let item = |title: &str, note: &str, version| Item {
            title: title.into(),
            note: note.into(),
            action: Action::Export(version),
        };
        let items = vec![
            item("Markdown, summary", "opens in a tab", Version::Summary),
            item(
                "Markdown, detail",
                "opens in a tab; with file contents and system prompt",
                Version::Detail,
            ),
        ];
        self.prompt = Some(Prompt::List(List::new("Export dialog", items)));
    }

    pub(in crate::app) fn export(&mut self, version: Version) {
        let Some(dialog) = &self.document().dialog else {
            return;
        };
        let export = Export::of(dialog.exchanges(), version, &zone());
        let text = Rope::from_str(&export.markdown());
        let start = shown_folder(&self.workspace_folder()) + &export.name("md");
        self.add_untitled(text);
        self.focus = Focus::Editor;
        let document = self.document();
        // It is nowhere else, so closing it asks.
        document.saved = None;
        document.keep_soon(Instant::now());
        let id = document.id;
        self.ask_where_from(id, &start);
    }
}
