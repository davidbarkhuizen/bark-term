//! An icon among the user's apps, which starts yoke in a terminal.

use std::env;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use yoke_workspace::absolute_var;

/// It must not change, as pinned icons depend on it. A window with this name
/// belongs to the launcher with the same file name.
const NAME: &str = "io.github.davidbarkhuizen.yoke";
const ICON: &str = include_str!("launcher/yoke.svg");

/// Writes the launcher and its icon into the user's folder for data. They
/// replace those from before, and nothing else is changed.
pub fn install() -> io::Result<()> {
    let data = data()?;
    let program = env::current_exe()?;
    let path = env::var_os("PATH").unwrap_or_default();
    let ptyxis = env::split_paths(&path).any(|folder| folder.join("ptyxis").is_file());
    let text = entry(&program, ptyxis).map_err(io::Error::other)?;
    let [launcher, icon] = files(&data);
    for (file, text) in [(&icon, ICON), (&launcher, &text)] {
        fs::create_dir_all(file.parent().unwrap_or(&data))?;
        fs::write(file, text)?;
        println!("wrote {}", file.display());
    }
    refresh(&data);
    if !ptyxis {
        println!("Ptyxis is not there, so the window will have the icon of your terminal");
    }
    Ok(())
}

pub fn remove() -> io::Result<()> {
    let data = data()?;
    let mut found = false;
    for file in files(&data) {
        match fs::remove_file(&file) {
            Ok(()) => println!("removed {}", file.display()),
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        }
        found = true;
    }
    if found {
        refresh(&data);
    } else {
        println!("there is no launcher");
    }
    Ok(())
}

fn data() -> io::Result<PathBuf> {
    let home = || Some(absolute_var("HOME")?.join(".local/share"));
    let data = absolute_var("XDG_DATA_HOME").or_else(home);
    data.ok_or_else(|| io::Error::other("HOME is not set"))
}

fn files(data: &Path) -> [PathBuf; 2] {
    [
        data.join(format!("applications/{NAME}.desktop")),
        data.join(format!("icons/hicolor/scalable/apps/{NAME}.svg")),
    ]
}

/// Tells the desktop to look again. The launcher works without it.
fn refresh(data: &Path) {
    let icons = File::open(data.join("icons/hicolor"));
    let _ = icons.and_then(|folder| folder.set_modified(SystemTime::now()));
    let mut update = Command::new("update-desktop-database");
    update.arg(data.join("applications"));
    let done = update.stdout(Stdio::null()).stderr(Stdio::null()).status();
    if !done.is_ok_and(|status| status.success()) {
        println!("update-desktop-database did not run, so \"Open With\" may not change yet");
    }
}

/// The launcher. Only with Ptyxis can the window have a name of its own.
fn entry(program: &Path, ptyxis: bool) -> Result<String, String> {
    let wrong = |what| format!("a launcher cannot start {}: {what}", program.display());
    let path = program.to_str().ok_or_else(|| wrong("it is not UTF-8"))?;
    if path.contains(|c: char| c.is_control() || c == '=') {
        return Err(wrong("there is a control character or = in its path"));
    }
    // First for the quotation marks, then for the file, where a backslash
    // stands for itself only if there are two.
    let mut quoted = String::new();
    for c in path.chars() {
        match c {
            '"' | '`' | '$' | '\\' => quoted.extend(['\\', c]),
            '%' => quoted += "%%",
            _ => quoted.push(c),
        }
    }
    let quoted = quoted.replace('\\', r"\\");
    let start = if ptyxis {
        format!("ptyxis -s --gapplication-app-id={NAME} -- ")
    } else if path.contains('%') {
        // GLib looks for the first program before it makes one % of two.
        "env ".to_owned()
    } else {
        String::new()
    };
    let (tried, terminal) = (path.replace('\\', r"\\"), !ptyxis);
    // More types would make yoke the default for them.
    Ok(format!(
        "[Desktop Entry]
Type=Application
Version=1.5
Name=yoke
GenericName=Text Editor
Comment=Work on the files of a folder, together with a language model
Exec={start}\"{quoted}\" -- %F
TryExec={tried}
Icon={NAME}
Terminal={terminal}
StartupNotify=false
Categories=Utility;TextEditor;
Keywords=text;editor;markdown;workspace;llm;
MimeType=text/plain;inode/directory;
"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_path_is_written_so_that_it_can_be_started() {
        let line = |path: &str, key: &str| {
            let text = entry(Path::new(path), false).unwrap();
            let line = text.lines().find_map(|line| line.strip_prefix(key));
            line.unwrap().to_owned()
        };
        let odd = r#"/a b/"c"/$d/e%f/g\h/yoke"#;
        assert_eq!(
            line(odd, "Exec="),
            r#"env "/a b/\\"c\\"/\\$d/e%%f/g\\\\h/yoke" -- %F"#
        );
        assert_eq!(line("/a b/yoke", "Exec="), r#""/a b/yoke" -- %F"#);
        assert_eq!(line(odd, "TryExec="), r#"/a b/"c"/$d/e%f/g\\h/yoke"#);
        for path in ["/a=b/yoke", "/a\nExec=b"] {
            assert!(entry(Path::new(path), true).is_err());
        }
    }

    #[test]
    fn the_icon_is_small_and_has_nothing_from_elsewhere() {
        assert!(ICON.starts_with("<svg xmlns=") && ICON.trim_end().ends_with("</svg>"));
        assert!(ICON.len() < 4_000 && !ICON.contains("href"));
    }
}
