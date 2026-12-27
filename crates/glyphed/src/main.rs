use std::io::{self, IsTerminal};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use std::{env, fs};

use glyphed_core::{Query, Rope, find_all};

const USAGE: &str = "\
glyphed, prototype M0. Files are opened but never saved.

  glyphed FILE                    open a file
  glyphed --check                 check this terminal's keys, mouse and clipboard
  glyphed --search PATTERN FILE   time an in-file regular expression search";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["--check"] => require_terminal().and_then(|()| glyphed_tui::check()),
        ["--search", pattern, file] => search(pattern, Path::new(file)),
        [file] if !file.starts_with('-') => open(Path::new(file)),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("glyphed: {error}");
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

fn open(path: &Path) -> io::Result<()> {
    require_terminal()?;
    let rope = load(path)?;
    let language = glyphed_syntax::Language::from_path(path);
    let name = path.file_name().unwrap_or(path.as_os_str());
    glyphed_tui::edit(&name.to_string_lossy(), rope, language)
}

fn load(path: &Path) -> io::Result<Rope> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::other("only regular files can be opened"));
    }
    let text = String::from_utf8(fs::read(path)?)
        .map_err(|_| io::Error::other("the file is not valid UTF-8"))?;
    Ok(Rope::from_str(&text))
}

fn search(pattern: &str, path: &Path) -> io::Result<()> {
    let start = Instant::now();
    let rope = load(path)?;
    println!("load:   {:?}", start.elapsed());
    let query = Query::new(pattern, true, true, false).map_err(io::Error::other)?;
    let start = Instant::now();
    let found = find_all(&rope, &query, &AtomicBool::new(false)).unwrap_or_default();
    println!("search: {:?}, {} matches", start.elapsed(), found.len());
    Ok(())
}
