use super::*;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;

struct Project(tempfile::TempDir);

impl Project {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Self(folder)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().canonicalize().unwrap().join(name)
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }
}

struct Found {
    files: Vec<FileMatches>,
    incomplete: Vec<(PathBuf, String)>,
}

fn search(
    project: &Project,
    query: &Query,
    template: Option<&str>,
    open: HashMap<PathBuf, OpenText>,
) -> Found {
    let events = Mutex::new(Vec::new());
    let folder = project.path("");
    Search {
        folder: &folder,
        query,
        template,
        open,
        cancel: &AtomicBool::new(false),
    }
    .run(|event| events.lock().unwrap().push(event));
    let mut found = Found {
        files: Vec::new(),
        incomplete: Vec::new(),
    };
    for event in events.into_inner().unwrap() {
        match event {
            SearchEvent::File(file) => found.files.push(file),
            SearchEvent::Finished { incomplete, .. } => found.incomplete = incomplete,
        }
    }
    found.files.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

fn names(project: &Project, found: &Found) -> Vec<String> {
    let root = project.path("");
    let name = |f: &FileMatches| f.path.strip_prefix(&root).unwrap().display().to_string();
    found.files.iter().map(name).collect()
}

fn query(pattern: &str) -> Query {
    Query::new(pattern, true, true, false).unwrap()
}

#[test]
fn searches_what_git_would_track() {
    let project = Project::new(&[
        ("a.txt", b"needle"),
        (".hidden/b.txt", b"needle"),
        ("ignored.log", b"needle"),
        ("sub/.git", b"needle"),
        ("sub/c.txt", b"x\nneedle and needle"),
        ("binary", b"needle\0"),
        ("latin", b"needle \xe9"),
        (".gitignore", b"*.log\n"),
        (".ignore", b"*.txt\n"),
    ]);
    symlink("a.txt", project.path("link.txt")).unwrap();
    symlink(".", project.path("loop")).unwrap();
    let git = Command::new("git")
        .arg("init")
        .arg("-q")
        .arg(project.path(""))
        .status();
    if !git.is_ok_and(|status| status.success()) {
        return;
    }
    fs::write(project.path(".git/x"), "needle").unwrap();
    let found = search(&project, &query("needle"), None, HashMap::new());
    assert_eq!(
        names(&project, &found),
        [".hidden/b.txt", "a.txt", "latin", "sub/c.txt"]
    );
    assert_eq!(found.incomplete.len(), 1);
    assert!(found.incomplete[0].0.ends_with("latin"));
    let lines: Vec<_> = found.files[3]
        .matches
        .iter()
        .map(|m| (m.line, m.range.clone()))
        .collect();
    assert_eq!(lines, [(1, 0..6), (1, 11..17)]);
}

#[test]
fn open_buffers_are_searched_instead_of_their_files() {
    let project = Project::new(&[("a", b"on disk"), ("b", b"\xef\xbb\xbfword\n")]);
    let open = |text: &str| OpenText {
        text: Rope::from_str(text),
        id: 7,
        version: 3,
        lossy: false,
    };
    let long = format!("é{}\n\tword é\n", "x".repeat(5_000));
    let buffers = HashMap::from([
        (project.path("a"), open(&long)),
        (project.path("new"), open("word")),
    ]);
    let found = search(&project, &query("^\\s*word|disk"), None, buffers);
    assert_eq!(names(&project, &found), ["a", "b", "new"]);
    assert_eq!(found.files[0].open, Some((7, 3)));
    let first = &found.files[0].matches[0];
    assert_eq!((first.line, first.range.clone()), (1, 0..5));
    assert_eq!(first.excerpt, "\tword é");
    // The byte-order mark is not part of the text.
    assert_eq!(found.files[1].matches[0].range, 0..4);
}

#[test]
fn excerpts_show_the_match() {
    let long = "é".repeat(1_000) + "needle" + &"日本".repeat(1_000);
    let project = Project::new(&[("a", b"   fn needle()\r\n"), ("b", long.as_bytes())]);
    let found = search(&project, &query("needle"), Some("pin"), HashMap::new());
    for file in &found.files {
        let m = &file.matches[0];
        assert_eq!(&m.excerpt[m.shown.clone()], "needle");
        assert_eq!(m.replacement.as_deref(), Some("pin"));
        assert!(m.excerpt.len() <= EXCERPT && !m.excerpt.contains('\u{fffd}'));
    }
    assert_eq!(found.files[0].matches[0].excerpt, "fn needle()");
}

fn plan(found: Found) -> Vec<Replace> {
    let plan = |f: FileMatches| Replace {
        path: f.path,
        print: f.print,
        excluded: HashSet::new(),
    };
    found.files.into_iter().map(plan).collect()
}

#[test]
fn replaces_safely_and_reports() {
    let project = Project::new(&[
        ("a", b"\xef\xbb\xbfone two\r\ntwo one\nx"),
        ("changed", b"one two"),
        ("latin", b"one two \xe9"),
        ("locked", b"one two"),
        ("gone", b"one two"),
        ("unrelated", b"three"),
    ]);
    let query = query(r"(one|two) (\w+)");
    let mut files = plan(search(&project, &query, Some(""), HashMap::new()));
    assert_eq!(files.len(), 5);
    files[0].excluded.insert(1);
    fs::write(project.path("changed"), "one two!").unwrap();
    fs::set_permissions(project.path("locked"), fs::Permissions::from_mode(0o444)).unwrap();
    fs::remove_file(project.path("gone")).unwrap();
    let report = replace_files(files, &query, "$2 $1", None);
    assert_eq!(project.read("a"), "\u{feff}two one\r\ntwo one\nx");
    assert_eq!(project.read("changed"), "one two!");
    assert_eq!(fs::read(project.path("latin")).unwrap(), b"one two \xe9");
    assert!(!project.path("gone").exists());
    let reason = |name: &str| {
        let all = report.skipped.iter().chain(&report.failed);
        all.into_iter()
            .find(|(p, _)| p.ends_with(name))
            .map(|(_, why)| &**why)
    };
    assert_eq!(reason("changed"), Some("changed since the search"));
    assert_eq!(reason("gone"), Some("changed since the search"));
    assert_eq!(reason("latin"), Some("not valid UTF-8"));
    if !rustix::process::geteuid().is_root() {
        assert_eq!(reason("locked"), Some("read-only"));
        assert_eq!(report.changed, [(project.path("a"), 1)]);
    }
}

#[test]
fn a_cancelled_search_reports_nothing() {
    let project = Project::new(&[("a", b"needle")]);
    let count = AtomicUsize::new(0);
    Search {
        folder: &project.path(""),
        query: &query("needle"),
        template: None,
        open: HashMap::new(),
        cancel: &AtomicBool::new(true),
    }
    .run(|_| {
        count.fetch_add(1, Ordering::Relaxed);
    });
    assert_eq!(count.into_inner(), 0);
}

#[test]
fn a_file_too_large_to_open_is_not_searched_either() {
    let folder = tempfile::tempdir().unwrap();
    let large = std::fs::File::create(folder.path().join("large")).unwrap();
    large.set_len(crate::LARGEST + 1).unwrap();
    let query = Query::new("x", false, true, false).unwrap();
    let reasons = Mutex::new(Vec::new());
    let search = Search {
        folder: folder.path(),
        query: &query,
        template: None,
        open: HashMap::new(),
        cancel: &AtomicBool::new(false),
    };
    search.run(|event| {
        if let SearchEvent::Finished { incomplete, .. } = event {
            reasons.lock().unwrap().extend(incomplete);
        }
    });
    let reasons = reasons.into_inner().unwrap();
    assert_eq!(reasons.len(), 1);
    assert_eq!(reasons[0].1, "larger than 100 MB");
}
