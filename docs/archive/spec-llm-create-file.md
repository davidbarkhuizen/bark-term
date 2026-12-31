# Creating and replacing files from LLM dialogs

Decided by the owner on 30 December 2026, for v0.2. Built on 31 December 2026. "Today" means the code at `0caf12b`. It says *workspace* for what was called a project then: see [the change](spec-workspace.md).

**[V]** was read in the code. **[T]** was tried.

## 1. Summary

A model can propose to change a file with `edit_file`, but not to add one. It needs that for tests and modules. [Edits](spec-llm-edits.md#12-decisions) left it for a second version, for two reasons, and this document has an answer to each.

This document describes what happens when the user is asked. What is different in yolo mode is in [the specification for approval](spec-llm-approval.md#4-yolo-mode).

| Problem | Answer |
|---|---|
| Git's rules are only checked for files that exist | A check that works for any path: [section 5](#5-gits-rules-for-a-file-that-is-not-there) |
| The tools do not see a tab without a file | They do from now on, by the same rules as for files: [section 6](#6-seeing-files-that-are-not-saved) |

The new tool, `create_file`, works like `edit_file`: the model proposes, the user sees all of it, and if they agree, the file is **written to disk at once**, and opens in a tab in front.

A second new tool, `replace_file`, replaces the whole text of a file that exists: [section 9](#9-replacing-a-whole-file). So each tool has one job: `create_file` adds a file, `edit_file` changes a piece of one, and `replace_file` changes all of one.

**All three save once the user has agreed.** For `edit_file` that is new: today its changes are left unsaved.

**Not included:** creating empty folders, deleting, moving, and agreeing in advance.

## 2. Requirements

| ID | Requirement |
|---|---|
| TOOL-45 | A model can propose a new text file in the workspace, if the user has allowed changes in that dialog |
| TOOL-46 | Nothing is created before the user agrees, whatever the setting for tools is, unless yolo mode is on. The path and all of the text are shown first |
| TOOL-47 | Once the user agrees, the file is written to disk with the folders that it needs, and its tab comes to the front, unless yolo mode is on |
| TOOL-48 | `create_file` never replaces anything that exists, neither on disk nor in a tab |
| TOOL-49 | A file that the tools could not read if it existed cannot be created, above all one that Git ignores. Neither can one that says what they may read |
| TOOL-50 | The tools see a file that is only in a tab as they would if it were saved |
| TOOL-51 | Saving a new file in the workspace creates the folders that it needs |
| TOOL-52 | A model can propose to replace the whole text of a file that exists, if the user has allowed changes in that dialog and `edit_file` could change that file |
| TOOL-53 | Nothing is replaced before the user agrees, whatever the setting for tools is, unless yolo mode is on. The difference between the old and the new text is shown first |
| TOOL-54 | Only a file that the model has read in full in that dialog can be replaced, and only if its text is still the same |
| TOOL-55 | Once the user agrees, the text is replaced in the tab as one undo step, and saved |
| TOOL-56 | Once the user agrees, a change from `edit_file` is saved too. Only a file with unsaved text of the user is changed and not saved |

TOOL-12 and TOOL-14 to TOOL-17 hold for new files too. TOOL-13 holds only for `edit_file`, and no longer says that a change is left unsaved: TOOL-56 replaces that. TOOL-14 to TOOL-17 hold for replacing too. TOOL-11 is extended by TOOL-45 and TOOL-52.

## 3. The tool

```json
{"type": "function", "function": {
  "name": "create_file",
  "description": "Create a text file in the user's workspace. The user sees it and may refuse it. Folders that are missing are created with it. To change a file that exists, use edit_file or replace_file.",
  "parameters": {"type": "object",
    "properties": {
      "path": {"type": "string", "description": "Relative to the workspace folder, such as src/main.rs"},
      "text": {"type": "string", "description": "The whole text of the file. May be empty"}},
    "required": ["path", "text"]}}}
```

- **It is a tool of its own,** and not `edit_file` with an empty `old_text`. An empty `old_text` is a common mistake, and gets an error today. It should not begin to create files.
- **It is in the toolbox `workspace`,** and there only if changes are allowed (`edits = "ask"`), like `edit_file`. There is no new setting: each file is asked about anyway. The box's line for the model becomes "List, read, search, change, create and replace files in the user's workspace".
- **It is the same for every server.**

**The text**

- It is taken as it is. yoke adds no line end at the end. CRLF becomes LF, as for any new file.
- At most 16,000 characters, as for `edit_file`. For a longer file, the model creates the beginning and adds to it with `edit_file`, also in the same step.
- An empty text is allowed, as for `__init__.py`. A missing `text` is an error.

**What the model gets**

| Case | Result |
|---|---|
| Made | `created tests/disk.rs` |
| Refused | `error: the user refused` |
| It exists, and the model may see it | `error: src/disk.rs exists already. Use edit_file or replace_file to change it` |
| It may not be created: section 4 | `error: config/.env cannot be created` |
| `text` is missing | `error: text is missing` |
| Too long | `error: text is longer than 16000 characters` |
| Something appeared there while the user was asked | `error: there is a file now. Read it first`. If a folder has become a link, the place is judged again: the user sees where it leads, or it cannot be created |
| Writing failed | `error: tests/disk.rs could not be written: permission denied` |
| Another change of the step failed | `error: not made, as another change in this step failed` |

`cannot be created` is the same for every reason, and also if there is a hidden file at that place. So the model cannot use it to find out what is there. The row tells the user the reason. It counts as an error that tells something, so with `ask` it is sent only if the user agrees.

## 4. Where a file can be created

| Rule | Why |
|---|---|
| Below the root, after links are resolved. The nearest folder that exists is resolved, and must be in the workspace | A link could lead out of it |
| No `..` in the part of the path that does not exist yet | It cannot be resolved |
| Not ignored by Git, and not in `.git`, also where there is no `.git` yet | As for reading. A new `.git/config` could also make Git run a program |
| Not yoke's own files | As for reading |
| Not named `.gitignore`, in any folder | It says what the tools may read. A new one in a lower folder can lift the rules of those above it |
| Nothing at that place: no file, folder or link, also not a link that leads nowhere | TOOL-48 |
| No tab for that path, and no unsaved text for it from an earlier session | As above. The user has to answer first what is to become of that text |
| The nearest folder that exists is writable, and is a folder | Otherwise it cannot be written |
| No control characters in the path, and no part of it longer than 255 bytes | Such a name is a mistake or a trick |

As with edits, there is no list of names that are dangerous because something runs them. This matters more here: tools pick up some files merely because they are there, such as `build.rs`, `conftest.py` or a workflow for CI. The path is therefore shown first, and in the question. **What remains** is a user who agrees without reading. The file is then on disk at once.

## 5. Git's rules for a file that is not there

Today, yoke finds out whether a file is ignored by going through the folder and seeing whether the file turns up [V]. A file that is not there never does.

**The library can do it.** `ignore`, which yoke has already, can check a single path since a recent version: `WalkBuilder::build_matchers` in 0.4.35, the version in `Cargo.lock` [V]. It is made from the same settings as going through the folder, so both follow the same rules: every `.gitignore` from the file's folder up to the top of the repository, `.git/info/exclude`, and the user's own file for all repositories. If a folder is ignored, so is all that is in it.

It was tried with 12 paths that did not exist, some in folders that did not exist either, in a workspace below the top of its repository. It gave the same answer as `git check-ignore` for all of them [T]. The rules were for names, for folders, with `/` at the start, lifted again with `!`, and in `.git/info/exclude`. The user's own file for all repositories was not tried.

What yoke has to add:

- **`.git`** is not covered by the check, as Git does not call it ignored [T]. yoke leaves it out by a filter of its own, which holds only when going through a folder [V]. So the rule in section 4 is checked separately.
- **`..` and absolute paths** count as not ignored [V]. They must be refused or resolved before.
- **If a file with rules cannot be read,** the path counts as ignored. For creating, refusing is the safe side. The library does not report such a file, and takes it for one without rules [T], so yoke looks for itself. Going through a folder still does as the library does.
- **A new check for each step,** as it keeps the rules that it has read [V].

Outside a repository nothing is ignored, as today [T], and yoke says so. A `.gitignore` with unsaved changes in a tab counts as it is on disk, as today.

**Two ways to answer one question could still disagree,** and then a model could create what it may not see. So a test compares them: for every file in a set of folders with difficult rules, the check must say what going through the folder says. That includes `**`, a repository inside the workspace, and links.

## 6. Seeing files that are not saved

A file from `create_file` is on disk, so the tools see it like any other. But a tab can have a path and no file, for example when the user has not saved it yet. Today a model is told that there is no such file, and could then try to create it.

- `list_files`, `read_file`, `search_files` and `edit_file` include tabs that have a path in the workspace but no file on disk, if section 5 allows that path.
- **It holds for all such tabs,** also those that the user opened, and those whose file was deleted. Their text was not reachable before. It now follows the same rule as unsaved text in other tabs, which the tools see already.
- Tabs without a path stay unknown to the tools.
- If the user closes the tab without saving, the file is gone, and the model is told `there is no file …`.

**In one step,** an `edit_file` for a file that an earlier call creates builds on it, and the file is written once, with the result. The other tools see the state from before the step, as today. So `create_file` and `read_file` for the same path in one step gives an error for the second.

## 7. In the tab

```
   ▾ create_file tests/disk.rs, 12 lines
       tests/disk.rs (new)
       + use yoke::disk;
       +
       + #[test]
       + fn a_lock_does_not_wait() {
         …
 ──────────────────────────────────────────────────
 Create tests/disk.rs?  [c] Create  [r] Refuse  [Esc] Look first
```

(The `…` is only in this document. yoke shows every line.)

- The row looks and folds as for a change. Tabs, spaces at the end and control characters are shown in the same way.
- Folders that would be new are named below the path: `with the new folder tests/`.
- An empty file says `(empty)`.
- For several files: `Create 2 files?`. Together with changes: `Make 3 changes in 2 files, and create 1 file?`, with `[c] Change`. As today, one answer is for all of the step. A change to a file that the same step creates is part of creating it.

**When the user agrees**

1. On another thread, yoke looks again whether each place is free. In the main thread, whether a tab has the path.
2. If something is there now, nothing of the step is made, and the model gets the error in section 3.
3. The missing folders are made and the files are written, in a way that fails if a file has appeared there meanwhile.
4. If one cannot be written, the files and folders that this step has made are removed again, files that it has replaced get their old text back, and nothing else of the step is made. A folder that has something else in it by then stays. The model and the user are told why.
5. The changes of the step are made in their tabs, each file as one undo step, and saved. They belong to the same step: if one cannot be saved, 4 holds for all of it, and the tabs get their old text back too. **A file with unsaved text of the user is changed in its tab, but not saved,** as that text is theirs to save. The question says so before, and the model is told that the file is not saved yet.
6. The new file opens in a tab, saved, and comes to the front with the cursor at its beginning. If the step creates several, that is the first of them.

`Ctrl+Z` in the new tab empties the text, but does not delete the file. That is up to the user.

If the exchange is stopped or fails afterwards, the file stays and the exchange is sent with the next question, as for changes (TOOL-17).

## 8. Saving

- **Folders.** Saving fails today if the folder is missing. From now on, saving a file that is not there yet creates the folders that it needs, if its path is in the workspace. This also holds for tabs that the user opened. `create_file` makes folders with the same code. Outside the workspace, saving fails as today.
- **If the path has come to lead elsewhere,** because a folder on the way was replaced by a link, it is not saved, and yoke says why.
- **If something was created there meanwhile,** saving already refuses to replace it, and asks [V].
- **Recovery.** A tab without a file has a recovery copy with its path, like any other.

## 9. Replacing a whole file

```json
{"type": "function", "function": {
  "name": "replace_file",
  "description": "Replace the whole text of a file in the user's workspace. Read all of the file first. The user sees the difference and may refuse it. For a small change, use edit_file. For a new file, use create_file.",
  "parameters": {"type": "object",
    "properties": {
      "path": {"type": "string", "description": "Relative to the workspace folder, such as src/main.rs"},
      "text": {"type": "string", "description": "The whole new text of the file"}},
    "required": ["path", "text"]}}}
```

- **It reaches what `edit_file` reaches,** and nothing more: not what Git ignores, nor `.git`, `.gitignore` or yoke's own files. It is in the toolbox `workspace` when changes are allowed, without a setting of its own.
- **The model must have read all of the file** in this dialog, in one or several calls, and the text must be what it read. Otherwise it could drop parts that it never saw. Text that the model wrote itself counts as read.
- **The text** is at most 16,000 characters, as for `create_file`. A longer file can only be changed with `edit_file`. Line ends stay as they are in the file. An empty text is allowed.

**What the model gets**

| Case | Result |
|---|---|
| Replaced | `replaced the text of src/disk.rs, and saved it` |
| Refused | `error: the user refused` |
| There is no such file, or the model may not see it | As for `edit_file` |
| Not read in full, or changed since | `error: read all of src/disk.rs first` |
| The text is the same | `error: src/disk.rs has this text already` |
| Missing or too long, writing failed, or another change failed | As in section 3 |

**In the tab,** the row shows the difference, line by line, with every line that goes and every line that comes. The question is `Replace src/disk.rs?`, with `[c] Replace  [r] Refuse  [Esc] Look first`. If the file has unsaved text of the user, the question says so, as that is replaced too.

**When the user agrees,** it goes as in section 7, together with everything else in the step. The text is replaced in the file's tab as one undo step, and saved, also if there was unsaved text of the user, as they have agreed to that. The tab opens behind, as for a change. `Ctrl+Z` brings the old text back while the tab is open, and the user has to save it again. After that, only Git can, if the file was committed.

**yoke keeps no versions of its own.** Whoever wants to go back to an earlier text should use a Git repository as the workspace, and commit before letting a model work. yoke recommends that, and the README says so. It is not required.

**In yolo mode** it is replaced and saved without a question. A file with unsaved text of the user is replaced in the tab, but not saved, as for a change.

**In one step,** an `edit_file` after a `replace_file` for the same file builds on it, and is saved with it. A `replace_file` after an `edit_file` for the same file fails, as the model has not read what came of the change.

## 10. Structure

| Where | Change |
|---|---|
| `yoke-workspace/src/search.rs` | The check for a path, beside `files` |
| `yoke-workspace/src/file.rs` | Creating folders when saving, writing a file only if there is none, and undoing what a failed step made or replaced |
| `yoke/src/tools.rs` | Both tools, and what the model has read in full. `reach`, `list`, `text` and `search` include tabs without a file |
| `yoke/src/tools/edit.rs` | `Seen::New`, a `Change` that is all new, and one that replaces everything |
| `yoke/src/app/dialog/edits.rs` | The question, looking again, writing, and opening the tab in front |
| `yoke/src/llm.rs` | `--ask … --edits` prints a new or replaced file, and keeps it in memory for later calls. It writes nothing to disk |

Dialog files need nothing new: the call has the path and text, and the result says what came of it. There is no new dependency, but `ignore` must be at least 0.4.35.

## 11. Trying it first

As for edits, with `--ask` and before anything is built in the editor. At least 20 tasks for each server, on a small made-up workspace: a test for a module, a new module together with the line that declares it, a file in a new folder, an empty file, a file of more than 16,000 characters, a file that exists already, one that is ignored, and a short file to be rewritten completely.

Recorded are how many had the right effect, how many steps they took, and **how often a model uses `create_file` or `replace_file` where `edit_file` is right**. More tools for writing could make the choice worse, so the 20 tasks for edits are repeated with all three.

**The limit:** at least 80% with the right effect for the new tasks, and no fewer than before for the old ones.

## 12. Tests

- **Each row** of the tables in sections 3, 4 and 9
- **Git's rules:** the comparison in section 5; outside a repository; a file with rules that cannot be read
- **Hidden files:** the answer for an ignored path is the same whether or not there is a file
- **Consent:** nothing on disk, folders included, and no tab before the answer, with `ask` and with `on`
- **Meanwhile:** while the question is open, the file is created by another program, the user opens a tab for the path, or a folder becomes a link
- **One step:** create and edit; two creates for one path, where the second fails and so neither is made; a create and a change that fails
- **Seeing:** each tool on a tab without a file; one that is ignored; after closing it
- **Writing:** one and several missing folders, no permission, a full disk, and a second file that fails, after which nothing of the step is left
- **The tab:** it is in front and saved, also for an empty file; the first of several; undo leaves the file on disk
- **Saving:** one and several missing folders, no permission, outside the workspace
- **Replacing:** a file read in part, read in several calls, or changed since; line ends; unsaved text of the user; undo; with an edit in the same step, in both orders; a step that fails afterwards, after which the old text is back
- **Changes from `edit_file`:** saved after the answer and not before; unsaved text of the user stays unsaved; a change that cannot be saved; what the model is told each time
- **After stopping:** the next request has the exchange
- **Yolo mode:** the file and its folders are on disk without a question, and each rule in section 4 still refuses

## 13. Order of work

After the [change to *workspace*](spec-workspace.md) and [the one place for approval](spec-llm-approval.md), which also says what yolo mode does here. One pull request at a time.

| PR | What | Done when |
|---|---|---|
| 1 | The check for a path, and tabs without a file in the four tools | TOOL-50, and the comparison in section 5 passes |
| 2 | `create_file` in `tools.rs`, and in `--ask` | Section 11 is done, and its results are in [checks.md](../checks.md). The editor does not offer the tool yet |
| 3 | The row, the question, the tab, and saving with folders | TOOL-45 to TOOL-51, with both servers |
| 4 | `replace_file`, in `--ask` first and then in the editor | TOOL-52 to TOOL-55, with both servers, and section 11 is done for it |
| 5 | `edit_file` saves once the user has agreed | TOOL-56, and TOOL-13 is changed in the specification for v0.1 and in [checks.md](../checks.md) |
| 6 | README, which says today that nothing can be created, and is to recommend a Git repository as the workspace, the specification and the checks | [checks.md](../checks.md) has a row for each requirement |

## 14. Decisions

All decided by the owner on 30 December 2026.

| | Question | Decision |
|---|---|---|
| 1 | A tab that is not saved, or a file on disk at once? | **On disk at once,** when the user has agreed, so that a compiler sees it. |
| 2 | Its own setting? | **No.** It goes with `edits` |
| 3 | May saving create missing folders, also for the user's own tabs? | **Yes, in the workspace.** The price: a mistyped folder is created, and no longer an error |
| 4 | May the tools see the user's own tabs that have a path but no file? | **Yes,** by the same rules as other unsaved text |
| 5 | May `create_file` replace a file that exists, if the user agrees? | **No, never.** That is what `edit_file` and `replace_file` are for |
| 6 | Does the tab of a new file come to the front? | **Yes.** Not in yolo mode, where the user has not just agreed and may be typing |
| 7 | A tool to replace a whole file? | **Yes,** `replace_file`, in addition to the other two |
| 8 | Is a replacement saved at once? | **Yes,** when the user has agreed, and without a question in yolo mode |
| 9 | Does yoke keep earlier versions of files? | **No.** For that, a Git repository as the workspace is recommended |
| 10 | Does `edit_file` save too, once the user has agreed? | **Yes,** like the other two, except in a file with unsaved text of the user |
