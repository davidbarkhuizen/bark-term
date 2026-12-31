//! Which files are not worth opening again at the next start.

use std::env;
use std::path::{Path, PathBuf};

/// The folders of temporary files, with links followed.
pub fn temporary_folders() -> Vec<PathBuf> {
    let given = env::var_os("TMPDIR").map(PathBuf::from);
    let folders = given.into_iter().chain(["/tmp".into(), "/var/tmp".into()]);
    folders.filter_map(|f| f.canonicalize().ok()).collect()
}

/// Whether another program probably gave this file to an editor for a moment,
/// such as the message of a commit.
pub fn is_passing(path: &Path, temporary: &[PathBuf]) -> bool {
    let mut folders = path.ancestors().skip(1);
    folders.any(|f| f.ends_with(".git")) || temporary.iter().any(|t| path.starts_with(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_that_others_hand_over_are_passing() {
        let temporary = [PathBuf::from("/tmp")];
        for (path, passing) in [
            ("/a/.git/COMMIT_EDITMSG", true),
            ("/a/.git/worktrees/b/COMMIT_EDITMSG", true),
            ("/tmp/crontab.x/crontab", true),
            ("/a/.gitignore", false),
            ("/a/.git", false),
            ("/a/.github/b", false),
            ("/a/tmp/b", false),
            ("/tmpb", false),
        ] {
            assert_eq!(is_passing(Path::new(path), &temporary), passing, "{path}");
        }
    }
}
