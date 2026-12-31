//! The launcher for the desktop, in a folder of the test.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const LAUNCHER: &str = "applications/io.github.davidbarkhuizen.yoke.desktop";
const ICON: &str = "icons/hicolor/scalable/apps/io.github.davidbarkhuizen.yoke.svg";

/// What it prints, with only the programs of this folder in reach.
fn yoke(option: &str, data: &Path, programs: &Path) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_yoke"));
    command.arg(option).env("XDG_DATA_HOME", data);
    command.env("HOME", data.join("home")).env("PATH", programs);
    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// All files with what is in them.
fn files(folder: &Path) -> BTreeMap<PathBuf, String> {
    let mut found = BTreeMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(folder).unwrap().to_owned();
                found.insert(name, fs::read_to_string(path).unwrap());
            }
        }
    }
    found
}

#[test]
fn the_launcher_is_two_files_that_can_be_taken_away() {
    let folder = tempfile::tempdir().unwrap();
    let (data, with, without) = ("data", "with", "without");
    let [data, with, without] = [data, with, without].map(|name| folder.path().join(name));
    for folder in [&data, &with, &without] {
        fs::create_dir(folder).unwrap();
    }
    fs::write(with.join("ptyxis"), "").unwrap();
    let program = fs::canonicalize(env!("CARGO_BIN_EXE_yoke")).unwrap();
    let program = program.display();
    // The defaults of the user, and a launcher of another program.
    fs::create_dir(data.join("applications")).unwrap();
    fs::write(data.join("applications/mimeapps.list"), "mine").unwrap();
    let before = files(&data);

    assert!(yoke("--remove-desktop", &data, &with).contains("there is no launcher"));
    for (programs, exec, terminal) in [
        (
            &with,
            format!(
                "Exec=ptyxis -s --gapplication-app-id=io.github.davidbarkhuizen.yoke -- \
                 \"{program}\" -- %F"
            ),
            "Terminal=false",
        ),
        (
            &without,
            format!("Exec=\"{program}\" -- %F"),
            "Terminal=true",
        ),
    ] {
        yoke("--install-desktop", &data, programs);
        let after = files(&data);
        assert_eq!(after.len(), before.len() + 2);
        assert_eq!(after[Path::new("applications/mimeapps.list")], "mine");
        assert!(after[Path::new(ICON)].starts_with("<svg"));
        let lines: Vec<_> = after[Path::new(LAUNCHER)].lines().collect();
        assert!(lines.contains(&&*exec) && lines.contains(&terminal));
        assert!(lines.contains(&&*format!("TryExec={program}")));
        // With any more types, yoke would become the default for them.
        assert!(lines.contains(&"MimeType=text/plain;inode/directory;"));
        yoke("--install-desktop", &data, programs);
        assert_eq!(files(&data), after);

        // Not everybody has it. CI does.
        let validate = Command::new("desktop-file-validate")
            .arg(data.join(LAUNCHER))
            .output();
        match validate {
            Ok(output) => assert!(
                output.status.success() && output.stdout.is_empty(),
                "{output:?}"
            ),
            Err(_) => assert!(std::env::var_os("CI").is_none(), "desktop-file-utils"),
        }
    }
    yoke("--remove-desktop", &data, &with);
    assert_eq!(files(&data), before);
}
