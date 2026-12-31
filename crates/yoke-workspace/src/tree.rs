//! Listing and changing a workspace's folders.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Folder,
    File,
    /// A link to a folder that holds it, which would never end.
    Loop,
    /// A socket, a broken link and so on, which cannot be opened.
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: OsString,
    pub kind: Kind,
    pub link: bool,
}

/// What a folder holds: folders first, then by name.
pub fn list(folder: &Path) -> io::Result<Vec<Entry>> {
    let real = fs::canonicalize(folder)?;
    let mut entries: Vec<Entry> = fs::read_dir(folder)?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let link = entry.file_type().ok()?.is_symlink();
            let kind = match fs::metadata(entry.path()) {
                Ok(meta) if meta.is_dir() => {
                    let target = || fs::canonicalize(entry.path());
                    if link && target().is_ok_and(|target| real.starts_with(target)) {
                        Kind::Loop
                    } else {
                        Kind::Folder
                    }
                }
                Ok(meta) if meta.is_file() => Kind::File,
                _ => Kind::Other,
            };
            Some(Entry {
                name: entry.file_name(),
                kind,
                link,
            })
        })
        .collect();
    entries.sort_by_cached_key(|e| {
        let name = e.name.to_string_lossy().to_lowercase();
        (e.kind != Kind::Folder, name, e.name.clone())
    });
    Ok(entries)
}

/// Never replaces anything.
pub fn create_file(path: &Path) -> io::Result<()> {
    File::create_new(path).map(drop)
}

/// Never replaces anything.
pub fn create_folder(path: &Path) -> io::Result<()> {
    fs::create_dir(path)
}

/// Where an item really is, with the links on the way to it resolved. If it is
/// a link itself, that is the link and not what it leads to.
pub fn real(path: &Path) -> PathBuf {
    let folder = path.parent().and_then(|folder| folder.canonicalize().ok());
    match (folder, path.file_name()) {
        (Some(folder), Some(name)) => folder.join(name),
        _ => path.to_owned(),
    }
}

/// Why a folder does not move below itself.
pub const INTO_ITSELF: &str = "a folder cannot be moved into itself";

/// Renames or moves. Never replaces anything.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE).map_err(|error| match error {
        Errno::INVAL if real(to).starts_with(real(from)) => io::Error::other(INTO_ITSELF),
        Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP => {
            io::Error::other("this disk cannot rename without the risk of replacing a file")
        }
        // Copying and then deleting could stop halfway.
        Errno::XDEV => io::Error::other("cannot move to another disk"),
        error => error.into(),
    })
}

pub fn trash(path: &Path) -> io::Result<()> {
    // The library needs a parent, and must not follow a link.
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(ErrorKind::InvalidInput.into());
    };
    let path: PathBuf = fs::canonicalize(folder)?.join(name);
    trash::delete(path).map_err(|error| io::Error::other(error.to_string()))
}

/// Cannot be undone.
pub fn delete(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, symlink};

    #[test]
    fn lists_folders_first_and_recognises_loops() {
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        fs::create_dir_all(at("sub/deep")).unwrap();
        fs::create_dir(at("other")).unwrap();
        for name in ["b", "A", ".c"] {
            fs::write(at(name), "").unwrap();
        }
        symlink("../..", at("sub/deep/up")).unwrap();
        symlink("../../other", at("sub/deep/across")).unwrap();
        symlink("nowhere", at("broken")).unwrap();
        let names = |entries: Vec<Entry>| -> Vec<(String, Kind)> {
            let name = |e: Entry| (e.name.into_string().unwrap(), e.kind);
            entries.into_iter().map(name).collect()
        };
        let found = names(list(folder.path()).unwrap());
        let expected = [
            ("other", Kind::Folder),
            ("sub", Kind::Folder),
            (".c", Kind::File),
            ("A", Kind::File),
            ("b", Kind::File),
            ("broken", Kind::Other),
        ];
        assert_eq!(found, expected.map(|(n, k)| (n.to_owned(), k)));
        let found = names(list(&at("sub/deep")).unwrap());
        let expected = [("across", Kind::Folder), ("up", Kind::Loop)];
        assert_eq!(found, expected.map(|(n, k)| (n.to_owned(), k)));
    }

    #[test]
    fn nothing_is_ever_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        fs::write(at("a"), "a").unwrap();
        create_file(&at("b")).unwrap();
        create_folder(&at("c")).unwrap();
        assert!(create_file(&at("a")).is_err());
        assert!(create_folder(&at("c")).is_err());
        for to in ["b", "c"] {
            let error = rename(&at("a"), &at(to)).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::AlreadyExists);
        }
        rename(&at("a"), &at("d")).unwrap();
        assert_eq!(fs::read_to_string(at("d")).unwrap(), "a");
        assert_eq!(fs::read_to_string(at("b")).unwrap(), "");
        symlink("c", at("link")).unwrap();
        for to in ["c/inside", "link/inside"] {
            let error = rename(&at("c"), &at(to)).unwrap_err();
            assert!(error.to_string().contains("into itself"), "{error}");
        }
    }

    #[test]
    fn nothing_is_moved_to_another_disk() {
        let folder = tempfile::tempdir().unwrap();
        // Memory is another disk, where there is one.
        let Ok(other) = tempfile::tempdir_in("/dev/shm") else {
            return;
        };
        let disk = |path: &Path| fs::metadata(path).unwrap().dev();
        if disk(folder.path()) == disk(other.path()) {
            return;
        }
        let from = folder.path().join("a");
        fs::write(&from, "a").unwrap();
        let error = rename(&from, &other.path().join("a")).unwrap_err();
        assert_eq!(error.to_string(), "cannot move to another disk");
        assert_eq!(fs::read_to_string(&from).unwrap(), "a");
        assert!(!other.path().join("a").exists());
    }

    #[test]
    fn deleting_a_link_leaves_its_target() {
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        fs::create_dir(at("real")).unwrap();
        fs::write(at("real/file"), "").unwrap();
        symlink("real", at("link")).unwrap();
        delete(&at("link")).unwrap();
        assert!(at("real/file").exists() && !at("link").exists());
        delete(&at("real")).unwrap();
        assert!(!at("real").exists());
    }
}
