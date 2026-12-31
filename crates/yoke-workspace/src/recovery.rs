//! Copies of unsaved text, for when the program ends without saving it.
//!
//! A copy's name says which process owns it. Renaming a copy takes it over,
//! which only one process can do.

use std::ffi::OsString;
use std::fs::{self, DirBuilder, File};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;
use std::{env, process};

use yoke_core::Rope;

use crate::Fingerprint;

const HEADING: &str = "yoke recovery copy 1";

/// Without a dot, so that it is never taken for a copy.
const LAST_LOCATION: &str = "last-location";

/// What a copy holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contents {
    /// Text that had not been saved.
    Text,
    /// What a file held before it was written in place.
    Previous,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    /// Where the text belongs, unless it was never saved.
    pub path: Option<PathBuf>,
    pub contents: Contents,
    pub bom: bool,
    /// The file when it was last loaded or saved.
    pub print: Fingerprint,
}

/// A copy left by a process that has ended.
#[derive(Clone, Debug)]
pub struct Copy {
    pub file: PathBuf,
    pub details: Details,
    pub written: SystemTime,
}

/// The folder of recovery copies, and this process's name in it.
#[derive(Clone, Debug)]
pub struct Store {
    folder: PathBuf,
    owner: String,
}

static NEXT: AtomicU64 = AtomicU64::new(0);

impl Store {
    /// Uses `$XDG_STATE_HOME/yoke`, or `~/.local/state/yoke`.
    pub fn open() -> io::Result<Self> {
        let place = Self::place().ok_or_else(|| io::Error::other("HOME is not set"))?;
        Self::at(&place)
    }

    /// The folder that `open` uses, which need not exist yet.
    pub fn place() -> Option<PathBuf> {
        let state = absolute_var("XDG_STATE_HOME")
            .or_else(|| Some(absolute_var("HOME")?.join(".local/state")));
        Some(state?.join("yoke"))
    }

    pub fn at(folder: &Path) -> io::Result<Self> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        Ok(Self {
            folder: folder.to_owned(),
            owner: owner(process::id())?,
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The file or workspace that was opened last, by any process.
    pub fn last_location(&self) -> Option<PathBuf> {
        let bytes = fs::read(self.folder.join(LAST_LOCATION)).ok()?;
        let path = PathBuf::from(OsString::from_vec(bytes));
        path.is_absolute().then_some(path)
    }

    /// Not flushed to disk, as losing it does no harm.
    pub fn set_last_location(&self, path: &Path) -> io::Result<()> {
        let mut file = tempfile::Builder::new()
            .prefix(".new-")
            .tempfile_in(&self.folder)?;
        file.write_all(path.as_os_str().as_bytes())?;
        let place = self.folder.join(LAST_LOCATION);
        file.persist(place).map_err(|e| e.error)?;
        Ok(())
    }

    /// Writes a copy of a text and returns its file. The same `name` replaces
    /// the copy made before.
    pub fn keep_text(&self, name: &str, details: &Details, text: &Rope) -> io::Result<PathBuf> {
        self.keep(name, details, |file| {
            text.chunks().try_for_each(|c| file.write_all(c.as_bytes()))
        })
    }

    /// Like `keep_text`, but never replaces another copy.
    pub(crate) fn keep_new_text(&self, details: &Details, text: &Rope) -> io::Result<PathBuf> {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        self.keep_text(&format!("in-place-{number}"), details, text)
    }

    pub(crate) fn keep_file(&self, details: &Details, old: &mut File) -> io::Result<PathBuf> {
        // One left by an earlier failure must not be replaced.
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("previous-{number}");
        self.keep(&name, details, |file| io::copy(old, file).map(drop))
    }

    fn keep(
        &self,
        name: &str,
        details: &Details,
        write: impl FnOnce(&mut BufWriter<&File>) -> io::Result<()>,
    ) -> io::Result<PathBuf> {
        // Private to the user, whatever the umask.
        let temporary = tempfile::Builder::new()
            .prefix(".new-")
            .tempfile_in(&self.folder)?;
        let mut file = BufWriter::new(temporary.as_file());
        file.write_all(header(details).as_bytes())?;
        write(&mut file)?;
        file.flush()?;
        drop(file);
        temporary.as_file().sync_all()?;
        let path = self.folder.join(format!("{}.{name}", self.owner));
        temporary.persist(&path).map_err(|e| e.error)?;
        let _ = File::open(&self.folder).and_then(|folder| folder.sync_all());
        Ok(path)
    }

    pub fn remove(&self, copy: &Path) {
        // Nothing useful can be done if this fails. The copy is offered later.
        let _ = fs::remove_file(copy);
    }

    /// Copies whose owner has ended, newest first.
    pub fn abandoned(&self) -> Vec<Copy> {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let mut copies: Vec<Copy> = entries
            .filter_map(|entry| {
                let file = entry.ok()?.path();
                let name = file.file_name()?.to_str()?;
                let (owner, _) = name.split_once('.')?;
                if owner.is_empty() || owner == self.owner || is_running(owner) {
                    return None;
                }
                let mut reader = BufReader::new(File::open(&file).ok()?);
                let details = parse_header(&mut reader).ok()?;
                let written = reader.get_ref().metadata().ok()?.modified().ok()?;
                Some(Copy {
                    file,
                    details,
                    written,
                })
            })
            .collect();
        copies.sort_by_key(|copy| std::cmp::Reverse(copy.written));
        copies
    }

    /// Takes over an abandoned copy, so that no other process can.
    pub fn claim(&self, copy: &Copy) -> io::Result<(PathBuf, Rope)> {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let file = self.folder.join(format!("{}.claimed-{number}", self.owner));
        fs::rename(&copy.file, &file)?;
        let mut bytes = Vec::new();
        self.open_contents(&file)?.read_to_end(&mut bytes)?;
        let text = Rope::from_str(&String::from_utf8_lossy(&bytes));
        Ok((file, text))
    }

    /// Opens a copy at the start of its text.
    pub(crate) fn open_contents(&self, copy: &Path) -> io::Result<impl Read + use<>> {
        let mut reader = BufReader::new(File::open(copy)?);
        parse_header(&mut reader)?;
        Ok(reader)
    }
}

/// A path from the environment. One that is not absolute does not count.
pub fn absolute_var(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// Names a process so that a later one with the same number differs.
fn owner(process: u32) -> io::Result<String> {
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
    let start = start_time(process).ok_or_else(|| io::Error::other("cannot read /proc"))?;
    Ok(format!("{}_{process}_{start}", boot.trim()))
}

fn start_time(process: u32) -> Option<u64> {
    let stat = fs::read(format!("/proc/{process}/stat")).ok()?;
    let stat = String::from_utf8_lossy(&stat).into_owned();
    // The name comes second, in brackets, and may hold anything.
    let fields = stat.rsplit_once(')')?.1;
    let mut fields = fields.split_ascii_whitespace();
    // A process that has ended but not been collected is not running.
    if matches!(fields.next()?, "Z" | "X") {
        return None;
    }
    fields.nth(18)?.parse().ok()
}

fn is_running(name: &str) -> bool {
    let process = name.split('_').nth(1).and_then(|p| p.parse().ok());
    // If the name cannot be read, the copy is not one of ours.
    let Some(process) = process else { return true };
    match owner(process) {
        Ok(running) => running == name,
        // Without /proc nothing can be known, so leave the copy alone.
        Err(_) => !Path::new("/proc/self/stat").exists(),
    }
}

fn header(details: &Details) -> String {
    let path = match &details.path {
        Some(path) => {
            let bytes = path.as_os_str().as_bytes().iter();
            bytes.map(|b| format!("{b:02x}")).collect()
        }
        None => "-".to_owned(),
    };
    let contents = match details.contents {
        Contents::Text => "text",
        Contents::Previous => "previous",
    };
    let print = match details.print {
        Fingerprint::Absent => "absent".to_owned(),
        Fingerprint::File {
            size,
            modified,
            inode,
            hash,
        } => format!("{size} {modified} {inode} {hash}"),
    };
    let bom = details.bom;
    format!("{HEADING}\n{path}\n{contents}\n{bom}\n{print}\n")
}

fn parse_header(reader: &mut impl BufRead) -> io::Result<Details> {
    let bad = || io::Error::other("not a recovery copy");
    let mut next = || {
        let mut line = String::new();
        reader.take(1 << 16).read_line(&mut line)?;
        line.pop().filter(|&c| c == '\n').ok_or_else(bad)?;
        Ok::<_, io::Error>(line)
    };
    if next()? != HEADING {
        return Err(bad());
    }
    let path = match next()?.as_str() {
        "-" => None,
        hex => {
            let digits = hex.as_bytes().chunks(2).map(|pair| {
                let pair = std::str::from_utf8(pair).ok()?;
                u8::from_str_radix(pair, 16).ok()
            });
            let bytes: Vec<u8> = digits.collect::<Option<_>>().ok_or_else(bad)?;
            Some(PathBuf::from(OsString::from_vec(bytes)))
        }
    };
    let contents = match next()?.as_str() {
        "text" => Contents::Text,
        "previous" => Contents::Previous,
        _ => return Err(bad()),
    };
    let bom = next()? == "true";
    let line = next()?;
    let print = if line == "absent" {
        Fingerprint::Absent
    } else {
        let mut numbers = line.split(' ');
        let mut next = || numbers.next().ok_or_else(bad);
        Fingerprint::File {
            size: next()?.parse().map_err(|_| bad())?,
            modified: next()?.parse().map_err(|_| bad())?,
            inode: next()?.parse().map_err(|_| bad())?,
            hash: next()?.parse().map_err(|_| bad())?,
        }
    };
    Ok(Details {
        path,
        contents,
        bom,
        print,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    fn details(path: Option<&str>) -> Details {
        Details {
            path: path.map(PathBuf::from),
            contents: Contents::Text,
            bom: true,
            print: Fingerprint::File {
                size: 1,
                modified: -2,
                inode: 3,
                hash: u64::MAX,
            },
        }
    }

    /// The same folder, seen by a process that has ended.
    fn ended(store: &Store) -> Store {
        let mut child = Command::new("true").spawn().unwrap();
        let owner = owner(child.id()).unwrap_or_else(|_| {
            format!(
                "{}_{}_1",
                store.owner.split('_').next().unwrap(),
                child.id()
            )
        });
        child.wait().unwrap();
        Store {
            owner,
            ..store.clone()
        }
    }

    #[test]
    fn copies_are_private_and_come_back_whole() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::at(&folder.path().join("state")).unwrap();
        let text = Rope::from_str("héllo\r\n\0\n");
        for path in [Some("/a b/ü\n.txt"), None] {
            let file = ended(&store).keep_text("1", &details(path), &text).unwrap();
            let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&file), 0o600);
            assert_eq!(mode(&store.folder), 0o700);
            let copies = store.abandoned();
            assert_eq!(copies.len(), 1);
            assert_eq!(copies[0].details, details(path));
            let (claimed, found) = store.claim(&copies[0]).unwrap();
            assert_eq!(found, text);
            // Now it is ours, and nobody else can have it.
            assert!(store.claim(&copies[0]).is_err());
            assert!(store.abandoned().is_empty());
            store.remove(&claimed);
        }
    }

    #[test]
    fn copies_of_running_editors_are_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::at(folder.path()).unwrap();
        let mut child = Command::new("sleep")
            .arg("60")
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let other = Store {
            owner: owner(child.id()).unwrap(),
            ..store.clone()
        };
        let text = Rope::from_str("x");
        store.keep_text("1", &details(None), &text).unwrap();
        other.keep_text("1", &details(None), &text).unwrap();
        assert!(store.abandoned().is_empty());
        child.kill().unwrap();
        // Dead but not collected, then gone.
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(store.abandoned().len(), 1);
        child.wait().unwrap();
        assert_eq!(store.abandoned().len(), 1);
    }

    #[test]
    fn a_reused_process_number_or_a_restart_does_not_hide_a_copy() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::at(folder.path()).unwrap();
        let (boot, rest) = store.owner.split_once('_').unwrap();
        let (process, start) = rest.split_once('_').unwrap();
        for owner in [
            format!("{boot}_{process}_{start}1"),
            format!("0{boot}_{process}_{start}"),
        ] {
            let other = Store {
                owner,
                ..store.clone()
            };
            other
                .keep_text("1", &details(None), &Rope::from_str("x"))
                .unwrap();
        }
        assert_eq!(store.abandoned().len(), 2);
    }

    #[test]
    fn the_last_location_comes_back_whole() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::at(folder.path()).unwrap();
        assert_eq!(store.last_location(), None);
        for bytes in [&b"/a b/\xff\n"[..], b"/"] {
            let path = PathBuf::from(OsString::from_vec(bytes.to_vec()));
            store.set_last_location(&path).unwrap();
            assert_eq!(store.last_location(), Some(path));
        }
        let file = folder.path().join(LAST_LOCATION);
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(store.abandoned().is_empty());
        for wrong in ["", "a/b"] {
            fs::write(&file, wrong).unwrap();
            assert_eq!(store.last_location(), None);
        }
    }

    #[test]
    fn other_files_are_ignored() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::at(folder.path()).unwrap();
        fs::write(folder.path().join("notes.txt"), "x").unwrap();
        fs::write(folder.path().join("a_1_1.x"), "yoke").unwrap();
        fs::write(folder.path().join(".new-abc"), "x").unwrap();
        assert!(store.abandoned().is_empty());
    }
}
