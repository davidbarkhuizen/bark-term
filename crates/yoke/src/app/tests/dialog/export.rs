//! Exporting a dialog.

use super::*;
use crate::export::{Export, Version, zone};

impl App {
    /// Waits until the thread for files has done everything.
    fn finish_disk(&self) {
        let (done, finished) = channel();
        self.send(Job::Finish(done));
        finished.recv_timeout(WAIT).unwrap();
    }
}

impl Run {
    /// Chooses a form that begins with this.
    fn export(&mut self, form: &str) {
        self.app.run_command(Command::ExportDialog);
        assert!(matches!(self.app.prompt, Some(Prompt::List(_))));
        self.typed(form);
        self.press("enter");
    }

    fn exported(&self, version: Version) -> Export {
        let dialog = self.app.documents[0].dialog.as_ref().unwrap();
        Export::of(dialog.exchanges(), version, &zone())
    }

    /// The path in the prompt.
    fn suggested(&self) -> String {
        match &self.app.prompt {
            Some(Prompt::SaveAs(_, path) | Prompt::ExportTo(_, path)) => path.field.text(),
            _ => panic!("no prompt for a path"),
        }
    }
}

#[test]
fn markdown_opens_in_a_tab_and_is_saved_from_there() {
    let (mut run, asked) = dialog();
    run.open_workspace();
    run.exchange(&asked, "Why, then?", "because");
    let summary = run.exported(Version::Summary);
    run.app.run_command(Command::ExportDialog);
    run.press("enter");
    assert_eq!(run.text(), summary.markdown());
    let name = summary.name("md");
    assert!(name.ends_with("-why-then.md"));
    assert_eq!(run.suggested(), shown(&run.path(&name)));
    run.press("enter");
    run.until("save", |app| app.notice.starts_with("saved"));
    assert_eq!(run.file(&name), summary.markdown());
    assert!(!run.app.document().modified());

    // Leaving the prompt leaves the text.
    run.app.show(0);
    run.export("markdown, d");
    let detail = run.exported(Version::Detail);
    assert!(run.suggested().ends_with("-why-then-detail.md"));
    run.press("esc");
    assert_eq!(run.text(), detail.markdown());
    assert!(run.app.document().modified() && !run.path(&detail.name("md")).exists());

    let kept = run.copies();
    run.app.tick(Instant::now() + Duration::from_secs(60));
    run.app.finish_keeping();
    assert!(run.copies() > kept, "it has a recovery copy");
    run.press("ctrl+w");
    assert!(run.question().contains("unsaved changes"));
    run.press("esc");

    // What is there is not overwritten, whether it is open or not.
    run.app.show(0);
    run.export("markdown, s");
    run.press("enter");
    run.until("refusal", |app| app.notice.contains("already open"));
    fs::write(run.path(&detail.name("md")), "mine").unwrap();
    run.app.show(0);
    run.export("markdown, d");
    run.press("enter");
    run.until("question", asks);
    assert!(run.question().contains("already exists"));
    assert_eq!(run.file(&detail.name("md")), "mine");
    run.answer("o");
    run.until("save", |app| app.notice.starts_with("saved"));
    assert_eq!(run.file(&detail.name("md")), detail.markdown());
}

#[test]
fn only_a_whole_dialog_is_exported() {
    let (mut run, asked) = dialog();
    run.app.run_command(Command::ExportDialog);
    assert!(run.app.notice.contains("nothing in this dialog"));
    run.send("ask");
    let mut reply = next(&asked);
    reply.reply("par");
    run.shows("par");
    run.app.run_command(Command::ExportDialog);
    assert!(run.app.prompt.is_none() && run.app.notice.contains("still arriving"));
    // A copy is quickly made again.
    run.app.run_command(Command::CopyDialog);
    let copied = run.app.clipboard.paste(None).concat();
    assert!(copied.ends_with("par\n\n*[still arriving]*\n"), "{copied}");
    reply.end();
    run.header("7 tokens");
    run.app.run_command(Command::ExportDialog);
    run.press("esc");
    assert_eq!(run.app.documents.len(), 1);
    run.press("ctrl+n");
    run.app.run_command(Command::ExportDialog);
    assert_eq!(run.app.notice, "only in an LLM dialog");
}

#[test]
fn folding_changes_neither_a_copy_nor_an_export() {
    let (mut run, asked) = dialog();
    run.send("ask");
    let mut reply = next(&asked);
    reply.send(r#"{"message":{"thinking":"hm"}}"#);
    reply.reply("so");
    reply.end();
    run.header("7 tokens");
    let copy = |run: &mut Run| {
        run.app.run_command(Command::CopyDialog);
        run.app.clipboard.paste(None).concat()
    };
    let folded = copy(&mut run);
    assert_eq!(folded, run.exported(Version::Summary).markdown());
    assert!(!folded.contains("hm"));
    run.app.document().dialog.as_mut().unwrap().fold(0);
    assert_eq!(copy(&mut run), folded);
    assert!(run.exported(Version::Detail).markdown().contains("hm"));
}

#[test]
fn the_credit_is_only_on_the_screen() {
    let (mut run, asked) = dialog();
    run.credit(Some("$98765.43 left"));
    run.exchange(&asked, "one", "first");
    run.header("$98765.43 left");
    run.app.run_command(Command::CopyDialog);
    let copied = run.app.clipboard.paste(None).concat();
    let summary = run.exported(Version::Summary);
    let detail = run.exported(Version::Detail);
    run.credit(Some("$98765.43 left"));
    run.send("two");
    let second = next(&asked);
    run.finish_files();
    let mut files = fs::read_dir(run.path("state/dialogs")).unwrap();
    let file = fs::read_to_string(files.next().unwrap().unwrap().path()).unwrap();
    for text in [
        copied,
        summary.markdown(),
        summary.html(),
        detail.markdown(),
        detail.html(),
        second.system,
        second.body,
        file,
    ] {
        assert!(!text.contains("98765"), "{text}");
    }
}

#[test]
fn html_is_saved_without_a_tab() {
    let (mut run, asked) = dialog();
    run.open_workspace();
    run.exchange(&asked, "Why, then?", "because");
    let summary = run.exported(Version::Summary);
    let name = summary.name("html");
    run.export("html, s");
    assert_eq!(run.suggested(), shown(&run.path(&name)));
    run.press("esc");
    run.app.finish_disk();
    assert!(run.app.prompt.is_none() && !run.path(&name).exists());

    run.export("html, s");
    run.press("enter");
    run.until("export", |app| app.notice.starts_with("exported to"));
    assert!(run.app.notice.ends_with(&name));
    assert_eq!(run.file(&name), summary.html());
    assert_eq!(run.app.documents.len(), 1);

    // What is there is only overwritten if the user wants that.
    fs::write(run.path(&name), "mine").unwrap();
    run.export("html, s");
    run.press("enter");
    run.until("question", asks);
    assert!(run.question().contains("already exists"));
    run.press("esc");
    run.app.finish_disk();
    assert_eq!(run.file(&name), "mine");
    run.export("html, s");
    run.press("enter");
    run.until("question", asks);
    run.app.notice.clear();
    run.answer("o");
    run.until("export", |app| app.notice.starts_with("exported to"));
    assert_eq!(run.file(&name), summary.html());

    // Nor is a file that is open, nor a folder without a name.
    run.app.open(run.path(&name), false);
    run.until("file", |app| app.documents.len() == 2);
    run.app.show(0);
    run.export("html, s");
    run.press("enter");
    run.until("refusal", |app| app.notice.contains("already open"));
    run.export("html, d");
    assert!(run.suggested().ends_with("-why-then-detail.html"));
    for _ in 0..80 {
        run.press("backspace");
    }
    run.typed("/");
    run.press("enter");
    assert!(run.app.notice.contains("needs a name"));
}

#[test]
fn quitting_waits_for_an_export() {
    let (mut run, asked) = dialog();
    run.exchange(&asked, "ask", "so");
    let export = run.exported(Version::Detail);
    let name = export.name("html");
    fs::write(run.path(&name), "mine").unwrap();
    let export_and_quit = |run: &mut Run| {
        run.export("html, d");
        let path = run.path(&name).to_str().unwrap().to_owned();
        let Some(Prompt::ExportTo(_, field)) = &mut run.app.prompt else {
            panic!();
        };
        field.field.set(&path);
        run.press("enter");
        run.press("ctrl+q");
        assert!(!run.app.quit);
    };
    export_and_quit(&mut run);
    run.until("question", asks);
    run.answer("o");
    run.until("end", |app| app.quit);
    assert_eq!(run.file(&name), export.html());
    // If it fails, the user can see that.
    run.app.quit = false;
    fs::remove_file(run.path(&name)).unwrap();
    fs::create_dir(run.path(&name)).unwrap();
    export_and_quit(&mut run);
    run.until("failure", |app| app.notice.starts_with("NOT saved"));
    assert!(!run.app.quit && run.app.flow.is_none());
}
