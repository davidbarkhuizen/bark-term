# Opening the last location again

Agreed on 31 December 2026, and built. "Today" means the code at `df340ff`, and all paths and lines are from there.

**[O]** was ordered by the owner. **[V]** was read in the code. **[R]** was read elsewhere, with a link at the end. **[A]** is assumed, and was not tried. What has no mark was proposed here, and agreed.

## 1. Summary

yoke remembers the workspace (folder) or file that was opened last. When it is started without a file or folder, it opens that again [O].

| Start | Today | Then |
|---|---|---|
| `yoke` | An empty file | The last location, or an empty file if there is none |
| `yoke FILE`, `yoke FOLDER` | Opens it | The same, and remembers it |
| The icon among the apps | An empty file | The last location. The launcher runs `yoke --` without a path [V, `launcher.rs`] |

Four points shape the design:

1. **There is one location: a folder or a file.** Not a list, and not a session with tabs and cursors.
2. **A file that is opened in a workspace must not take the place of the workspace.** Otherwise a click in the tree would lose the folder for the next start.
3. **yoke is also `$EDITOR` (FILE-10).** After `git commit`, the last file opened is `.git/COMMIT_EDITMSG`. Nobody wants that back.
4. **`yoke` alone becomes a start that opens something.** What it says at the start today, above all that there is unsaved text to recover, must not get lost.

## 2. Requirements

| ID | Requirement |
|---|---|
| LAST-1 | yoke remembers the last location: the workspace that is open, or if none is, the file that was opened last |
| LAST-2 | Started without a file or folder, yoke opens the last location. With one, it opens only what was given |
| LAST-3 | Files that other programs give to an editor for a moment, and yoke's own settings, are not remembered |
| LAST-4 | If the last location is not there any more or cannot be opened, yoke starts with an empty file and says why. It never creates the file or folder anew |
| LAST-5 | Opening the last location hides no other message of the start |
| LAST-6 | The location is kept with yoke's state, readable only by the user, and never in the settings |

`LAST-` is not in use yet [V].

## 3. What is remembered

**The rule for LAST-1:**

| Event | Remembered |
|---|---|
| A folder is opened: command line, or `Ctrl+O` | The folder |
| A file is opened while no workspace is open | The file |
| A file is opened while a workspace is open, in it or elsewhere | Nothing new: the workspace stays |
| A new file, or an untitled one, is saved while no workspace is open | The file, from then on. Saving a file that existed changes nothing, as another yoke may have opened something since |
| Save As while no workspace is open | The new path |
| A path that does not exist is opened, and never saved | Nothing |
| Another tab is chosen, or a tab is closed | Nothing |
| A file could not be opened, or the user refuses a binary one | Nothing |
| An LLM dialog is opened, or one is exported | Nothing |
| `--ask`, `--search`, `--check` | Nothing |

**With several paths** on the command line, the same rule holds as each is opened. `yoke a b` remembers `b`. `yoke a FOLDER b` remembers the folder.

**Why a file outside the workspace does not count either.** Looking into `~/.bashrc` while working on a project is common, and the project is still what the user works on. There is no command to close a workspace [V], so the rule is easy to say: *a workspace, once open, is the location.*

**What is left out (LAST-3).** This holds for files, not for folders:

| Left out | Because of |
|---|---|
| Files below a folder called `.git` | `git commit`, `git rebase -i`, `git tag -a`, also in worktrees and submodules |
| Files below `$TMPDIR`, `/tmp` and `/var/tmp` | `crontab -e`, `sudoedit`, and other programs that hand over a temporary file [A] |
| `settings.toml`, `keys.toml`, `llm.toml` and the themes | They are opened from the palette to change one thing. `config_file` in `app/settings.rs` knows them [V] |

A folder in `/tmp` that is opened as a workspace is remembered, as the user chose it.

*Not possible:* telling in general whether another program started yoke. A parent that is not a shell can also be a file manager or tmux.

**When it is written.** As soon as the location is open, and not at the end. So it survives a crash, a closed terminal and a lost connection.

**Several running yokes.** The last one to open something wins. Quitting writes nothing, so an older window cannot take it back.

## 4. The start without a path

1. yoke reads the last location. If there is none, it starts with an empty file, as today.
2. It opens the location in the way in which it opens a path from the command line. So everything there holds here too:

| | |
|---|---|
| A folder | The tree is shown and has the focus, beside an empty file, as with `yoke FOLDER` |
| A file | Its tab takes the place of the empty one. Unsaved text from a crash is offered (FILE-9) |
| A file that looks binary | yoke asks again before opening it |
| Keys typed meanwhile | Are held until it is open, then used [V, `Wait::Open`] |
| A slow or dead network folder | The screen is there at once, as opening is done on another thread. `Esc` stops waiting, and leaves an empty file [V, `app.rs` 1459] |

3. An empty file is one key away: `Ctrl+N`.

**What does not come back:** other tabs, the cursor, open folders in the tree, the preview, searches and dialogs. Dialogs have **Open LLM Dialog**. The width of the pane is the usual one again at the next start, as TREE-11 says.

**If it cannot be opened (LAST-4):**

| Case | Outcome |
|---|---|
| The file or folder is gone | An empty file, and `cannot open ~/notes.txt: it is not there any more` |
| No permission, or an error of the disk | An empty file, and the reason |
| The folder is there, but cannot be listed | As with `yoke FOLDER` today: an empty tree, and the reason |
| The record is damaged | As if there were none, without a message |

- yoke does not open the folder above instead. That could be the whole home folder.
- **The record stays.** A disk that is not mounted today can be there tomorrow. The next location that is opened replaces it.
- A missing path needs a check of its own: today, opening a path that does not exist gives an empty buffer with that name (FILE-2), and saving would create it.

**Messages (LAST-5).** At the start, the status bar can say that there is unsaved text to recover, that settings are not valid, or that no recovery copies can be kept. Opening a folder replaces any such message today by `opened FOLDER` [V, `open_folder` in `app/tree.rs`]. With `yoke FOLDER` that is so already. With this feature it would happen at every plain `yoke`, which is how somebody starts again after a crash. So:

- `opened FOLDER` appears only if there is no other message. This is also right for `yoke FOLDER` at the start, and mends it there. For a folder opened later with `Ctrl+O`, the message appears as today.
- The search for recovery copies is asked for before the first path is opened, on the same thread [V, `App::new`], so its message is there first.
- If the location cannot be opened and there is another message, the other message stays. The empty file shows that nothing was opened.

## 5. Where it is kept

`$XDG_STATE_HOME/yoke/last-location`, by default `~/.local/state/yoke/last-location`.

| | |
|---|---|
| **Content** | The full path, as its bytes, and nothing else. A path need not be UTF-8, and can have a line end in it. Whether it is a file or a folder is seen when it is opened |
| **Path** | With links followed, as yoke names open files (FILE-13) [V, `resolve`] |
| **Not valid** | Empty, or not a full path |
| **Rights** | `0600`, in a folder with `0700` [V, `Store::at`] |
| **Writing** | To a temporary file in the same folder, then renamed. So two yokes cannot mix their paths. It is not flushed to disk: a power cut may lose it, and that does no harm |
| **If writing fails** | No message. The next start opens what was remembered before |

**Why there.** The XDG specification has this folder for state that lasts between starts, and names recently used files as an example [R]. yoke keeps recovery copies and dialogs there already.

**Why not in the settings.** Every running yoke follows `settings.toml` (CONF-9), people copy it to other computers and into Git, and it says what the user wants, not what they did.

**Side effects:**

- **Older versions** ignore the file: a recovery copy has a dot in its name, and this has none [V, `Store::abandoned`].
- **Models** cannot read it, as the whole folder is private [V, `llm::private`].
- **Over SSH,** the location is that of the machine on which yoke runs.
- **Forgetting it:** delete the file. There is no command.

## 6. Changes in the code

| File | Change |
|---|---|
| `yoke-workspace/src/recovery.rs` | `Store::last_location()` and `Store::set_last_location(&Path)` |
| `yoke/src/main.rs` | `USAGE`: `yoke` opens the last file or workspace again |
| `yoke/src/last.rs` | New: the folders for temporary files, and which files are left out |
| `yoke/src/disk.rs` | `Job::Remember(PathBuf)`, on the thread for files. `Job::Open` gets `must_exist`: if nothing is there, the answer is `Opened::Failed` |
| `yoke/src/app.rs` | `App::new` reads the last location if there are no paths. `Setup` gets the folders for temporary files. `remember_file` holds the rule of section 3, and is called in `opened` and `saved`. `close` waits for a location on its way, as it does for a setting |
| `yoke/src/app/tree.rs` | `open_folder` remembers the folder, and keeps a message of the start |

- **The last location is not simply put into `paths`.** It must exist, and what was typed need not.
- **Reading the record** is one small local file, read before the first screen like the settings. The location itself is only touched on the other thread, as it may be on a network.
- **`remember` for a file:** no workspace is open, the file exists, it is none of yoke's own, and it is not left out by section 3. This part is a plain function of the path and the temporary folders, so that it can be tested alone. The tests of `App` work in `/tmp`, so they must give other temporary folders, or nothing would be remembered there.
- No new dependency. The program had 9.2 MB when last measured, of 10 allowed.

## 7. Tests

**`yoke-workspace`:** a path comes back the same, also with a line end and with bytes that are not UTF-8; the file has `0600`; an empty and a relative one count as none; it is not taken for a recovery copy.

**`App`, with two starts on the same state folder:**

| Test | Requirement |
|---|---|
| A folder, and a file, is opened again | LAST-1, LAST-2 |
| A file opened from the tree, and one outside, leaves the workspace remembered | LAST-1 |
| Of two files, the last is remembered; with a folder between them, the folder | LAST-1 |
| A new file counts once it is saved, and Save As counts | LAST-1 |
| With a path, the last location is not opened | LAST-2 |
| `.git/COMMIT_EDITMSG`, a temporary file and `settings.toml` leave the record as it was | LAST-3 |
| A file and a folder that are gone give an empty, untitled file and the message, and the record stays | LAST-4 |
| With a recovery copy, its message is there after the workspace has opened again | LAST-5 |

**The real program,** in `tests/terminal.rs`: open a file, quit at once, start without a path: the file is there. The same with `--` alone, as from the launcher.

Today's tests that start without a path have opened nothing before in the same state folder, so they still begin with an empty file [V].

**By hand:** `EDITOR=yoke git commit`, then `yoke`: the workspace from before opens. Start from the icon. The start with a last location stays under the target of 50 ms.

## 8. Documents and release

- `docs/spec.md`: a section "The last location" with the requirements, and a word in FILE-2
- `docs/checks.md`: a row for each requirement
- `README.md`: the line `yoke  # start with an empty file`, and one sentence on what is remembered and where
- This document goes to the archive once it is built
- It is a feature, so the next version is **0.5.0**

## 9. How others do it

| Program | Without a path | Choice |
|---|---|---|
| Zed | All workspaces of the last session. Before, only the last workspace | `restore_on_startup`: `last_session`, `last_workspace` or `none` [R] |
| VS Code | Windows from before | `window.restoreWindows`, with `none` to turn it off [R] |

What is proposed here is nearest to Zed's `last_workspace`. Both programs can turn it off, and Zed added `none` after it had the feature.

## 10. Decisions

The owner agreed to all of these on 31 December 2026.

| # | Question | Decided |
|---|---|---|
| 1 | With a workspace open, does a file that is opened take its place as the last location? | **No.** Taken word for word, "the last workspace or file" would be that file, and the next start would come without the workspace |
| 2 | Leave out files of `git commit` and temporary files? | **Yes.** Otherwise each commit replaces the location |
| 3 | A setting to turn it off? | **Not at first.** `Ctrl+N` gives an empty file. It can be added later without breaking anything |
| 4 | Bring back all tabs and cursors as well? | **No.** It was not asked for, and is a feature of its own |

## Sources

- [XDG Base Directory Specification](https://specifications.freedesktop.org/basedir/latest/). Its words on recently used files were read as quoted in [a bug report of GNU](https://bugs.gnu.org/db/61/61809.html)
- Zed: [workspace persistence](https://zed.dev/docs/workspace-persistence), [`none` added](https://git.secluded.site/zed/commit/2f616fe8eb455248d05e7cba9ae30a4c5f13270c), [`last_session` added](https://git.secluded.site/zed/commit/17ef9a367ff036b9f156ad4b0329c744c10ec6f5). Read as search results, not in full
- VS Code: [a report on `none`](https://qiita.com/koin3z/items/75902d0032c9215dfa29), also read as a search result. The official list of values was not checked
