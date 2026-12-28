mod app;
mod command;
mod config;
mod disk;
mod document;
mod draw;
mod prompt;

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{self, IsTerminal};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::Instant;
use std::{env, fs};

use app::{App, Message, Setup};
use bark_term_core::{Query, find_all};
use bark_term_project::{Search, SearchEvent, Store};
use bark_term_tui::{Clipboard, Session, start_input};
use config::Files;

const USAGE: &str = "\
A text editor for the terminal.

  bark-term [FILE]...               open files, or an empty one
  bark-term --check                 check this terminal's keys, mouse and clipboard
  bark-term --search PATTERN PATH   time a regular expression search of a file or folder
  bark-term --version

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
            println!("bark-term {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["--check"] => require_terminal().and_then(|()| {
            let keys: Vec<_> = command::default_keys().map(command::Key::event).collect();
            bark_term_tui::check(&keys)
        }),
        ["--search", pattern, _] => search(pattern, Path::new(&args[2])),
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
            eprintln!("bark-term: {error}");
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
    let files = Files::find();
    let read = |file: &Option<PathBuf>| fs::read_to_string(file.as_ref()?).ok();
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
            eprintln!(
                "bark-term has failed. Unsaved text was kept: open the file again to restore it."
            );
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
    let text = bark_term_project::load(path)
        .map_err(|error| io::Error::other(error.to_string()))?
        .text;
    println!("load:   {:?}", start.elapsed());
    let start = Instant::now();
    let found = find_all(&text, &query, &AtomicBool::new(false)).unwrap_or_default();
    println!("search: {:?}, {} matches", start.elapsed(), found.len());
    Ok(())
}
