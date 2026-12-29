mod app;
mod command;
mod config;
mod dialogs;
mod disk;
mod document;
mod draw;
mod llm;
mod prompt;
mod themes;
mod tools;

use std::collections::HashMap;
use std::env;
use std::ffi::OsString;
use std::io::{self, IsTerminal};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::Instant;

use app::{App, Message, Setup};
use config::Files;
use yoke_core::{Query, find_all};
use yoke_project::{Search, SearchEvent, Store};
use yoke_tui::{Clipboard, Session, start_input};

const USAGE: &str = "\
A text editor for the terminal.

  yoke [FILE]...               open files, or an empty one
  yoke --check                 check this terminal's keys, mouse and clipboard
  yoke --search PATTERN PATH   time a regular expression search of a file or folder
  yoke --ask SERVER [FOLDER]   ask ollama or deepseek each line of the input. It
                               may read the files in the folder. With --edits
                               at the end, it may also change them, but only in
                               memory: the changes are shown and not saved
  yoke --version

Use -- before a file name that starts with a dash.";

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let words: Vec<&str> = args.iter().map(|a| a.to_str().unwrap_or("")).collect();
    let result = match words[..] {
        ["--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        ["--version" | "-V"] => {
            println!("yoke {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["--check"] => require_terminal().and_then(|()| {
            let keys: Vec<_> = command::default_keys().map(command::Key::event).collect();
            yoke_tui::check(&keys)
        }),
        ["--search", pattern, _] => search(pattern, Path::new(&args[2])),
        ["--ask", server] => llm::ask_each_line(server, None, false),
        ["--ask", server, _] => llm::ask_each_line(server, Some(Path::new(&args[2])), false),
        ["--ask", server, _, "--edits"] => {
            llm::ask_each_line(server, Some(Path::new(&args[2])), true)
        }
        ["--", ..] => edit(args[1..].iter().map(PathBuf::from).collect()),
        _ if words.iter().any(|w| w.starts_with('-')) => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
        _ => edit(args.iter().map(PathBuf::from).collect()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("yoke: {error}");
            ExitCode::FAILURE
        }
    }
}

fn require_terminal() -> io::Result<()> {
    if io::stdin().is_terminal() && io::stdout().is_terminal() {
        return Ok(());
    }
    Err(io::Error::other("needs a terminal"))
}

fn edit(paths: Vec<PathBuf>) -> io::Result<()> {
    require_terminal()?;
    let mut files = Files::find();
    if let Some(path) = &mut files.settings {
        config::create_settings(path);
        // It may be a link, and changes are reported for the file itself.
        if let Ok(real) = yoke_project::resolve(path) {
            *path = real;
        }
    }
    let read = |file: &Option<PathBuf>| file.as_deref().map_or(Ok(None), config::read);
    let setup = Setup {
        paths,
        settings_text: read(&files.settings),
        keys_text: read(&files.keys),
        files,
        store: Store::open(),
    };
    let (sender, messages) = channel();
    let mut session = Session::start()?;
    let input = sender.clone();
    start_input(move |event| input.send(Message::Input(event)).is_ok())?;
    let replies = sender.clone();
    let clipboard = Clipboard::start(move |reply| {
        let _ = replies.send(Message::Clipboard(reply));
    });
    let mut app = App::new(setup, clipboard, sender);
    let result = catch_unwind(AssertUnwindSafe(|| app.run(&mut session, &messages)));
    drop(session);
    match result {
        Ok(Ok(())) => {
            app.close();
            Ok(())
        }
        // The terminal has gone, or the program has a bug. Save what we can.
        Ok(Err(error)) => {
            app.keep_all();
            Err(error)
        }
        Err(panic) => {
            app.keep_all();
            eprintln!("yoke has failed. Unsaved text was kept: open the file again to restore it.");
            resume_unwind(panic)
        }
    }
}

fn search(pattern: &str, path: &Path) -> io::Result<()> {
    let query = Query::new(pattern, true, true, false).map_err(io::Error::other)?;
    let start = Instant::now();
    if path.is_dir() {
        let count = AtomicUsize::new(0);
        let search = Search {
            folder: path,
            query: &query,
            template: None,
            open: HashMap::new(),
            cancel: &AtomicBool::new(false),
        };
        search.run(|event| {
            if let SearchEvent::File(found) = event {
                count.fetch_add(found.matches.len(), Ordering::Relaxed);
            }
        });
        let count = count.into_inner();
        println!("search: {:?}, {count} matches", start.elapsed());
        return Ok(());
    }
    let text = yoke_project::load(path)
        .map_err(|error| io::Error::other(error.to_string()))?
        .text;
    println!("load:   {:?}", start.elapsed());
    let start = Instant::now();
    let found = find_all(&text, &query, &AtomicBool::new(false)).unwrap_or_default();
    println!("search: {:?}, {} matches", start.elapsed(), found.len());
    Ok(())
}
