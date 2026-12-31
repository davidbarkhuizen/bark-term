# Longer texts, deleting and moving files, by a model

Ordered by the owner on 31 December 2026, after the review of what a model had said of the tools. Reviewed by a second reader on the same day, whose 15 points are worked in. "Today" is 0.2.6. Paths are below `crates/yoke/src/`.

## 1. Summary

| Part | What |
|---|---|
| **A** | The descriptions and errors of the tools that change files say what these can do |
| **B** | A model can write up to 64,000 characters in one text, not 16,000 |
| **C** | `delete_file` moves a text file to the trash |
| **D** | `move_file` moves or renames a file |
| **E** | `append_file_contents` adds all of a file to the end of another (section 9) |

A and B are one small change, C and D another. All go into one pull request, in this order, a commit or more each.

**Not included:** folders (neither deleted nor moved by themselves), deleting for good, patches, comparing files.

**Decided by the owner:** models may delete to the trash and move, and in yolo mode without a question. 64,000 characters is right. Later on the same day: a file need not be read before it is deleted, and merging is done by a tool that appends.

## 2. Requirements

| ID | Requirement |
|---|---|
| TOOL-87 | The tools that change files say that several calls in one reply build on each other, and that all are made or none |
| TOOL-88 | A text that a model writes into a file can be longer than a result. The limit is in the description of each such text, and the error says how to go on |
| TOOL-89 | A model can propose to move a text file to the trash, if the user has allowed changes in that dialog and `replace_file` could replace it. It never deletes for good |
| TOOL-90 | A file can be moved to the trash without having been read by the model. It goes only if its text is still the one that was shown |
| TOOL-91 | A file with unsaved text of the user is neither moved to the trash nor moved by a model |
| TOOL-92 | A model can propose to move a file to a place where it could create one. Nothing is ever replaced |
| TOOL-93 | Nothing is moved, to the trash or elsewhere, before the user agrees, whatever the setting for tools is, unless yolo mode is on. The question names it, and all of a text that goes is shown first |
| TOOL-94 | If one change of a step fails, files that it has moved are put back, and files that went to the trash are written again. If that is not possible, the user and the model are told what is where |
| TOOL-95 | A file that was moved to the trash does not stay in a tab, unless the user has typed in it meanwhile. A tab goes along with a file that is moved |
| TOOL-96 | A model can propose to add all of a text file to the end of another, or to a new one, without having read either. The added text begins on a line of its own, and gets the line ends of the file. All of it is shown |
| TOOL-97 | Files can be merged in one step: what goes to the trash after it was added is the text that was added |

## 3. Texts and errors (A, B)

`const WRITTEN: usize = 64_000`, beside `LONGEST`, which stays the limit for results. `not_too_long` uses `WRITTEN`, for `text`, `old_text` and `new_text`.

| Where | New text |
|---|---|
| `edit_file`, last sentence of the description | "For several changes, also in several files, call this several times in one reply: each builds on the one before, and either all are made or none." |
| `create_file`, `text` | "The whole text of the file, at most 64000 characters. May be empty" |
| `replace_file`, `text` | The same limit added to its present text |
| `edit_file`, `new_text` | "What to put in its place, at most 64000 characters. Empty to delete old_text" |
| `replace_file`, description | "Read all of it first, in several calls if it is long." in place of what it says of reading |
| Error for a text that is too long | "text is longer than 64000 characters. Give the beginning, and add the rest with edit_file in the same reply". For `old_text` and `new_text`: "... Make several smaller changes in the same reply" |
| The same, if a line is too long to be read whole | "a.md has a line that is too long to read whole, so it cannot be replaced" |
| Error of `replace_file` for a file that is not known | "read all of a.md first, as it is now. Several calls count together" |

The numbers come from the constant. The test that compares the limits in the descriptions with the real ones covers this one too.

`old_text` may be as long, but needs no word about it: nobody should copy that much.

## 4. The tools (C, D)

They are in the box `workspace`, and are offered when changes are (`edits`). The purpose of the box names them.

**`delete_file(path)`:** "Move a text file in the user's workspace to the trash, if the user wants it gone. The user sees it and may refuse it."

**`move_file(from, to)`:** "Move or rename a file in the user's workspace. Creates the folders that it needs, and never replaces a file. The user may refuse it."

### 4.1 What can be deleted

What `replace_file` could replace, by the same function (`target`), but it need not have been read. So: not what Git ignores, `.gitignore`, yoke's own files, files that are read-only, binary, not valid UTF-8 or larger than yoke opens, and none with unsaved text from an earlier session. The errors say "a.md cannot be deleted" (or "moved"), as `edit_file` may still work there.

Trash folders (`.Trash`, `.Trash-<number>`, and the one in the user's folder for data) are private, as yoke's own files are. Otherwise a model could find there what it has deleted.

Besides, the call fails if

- the file has unsaved text in a tab, is just being saved, or has changed on disk beside its tab. The workspace of the tools gets the paths of such tabs, as `OpenText` does not say it
- its folder is read-only
- there is only a tab, and no file on disk: the same
- the last part of the path is a symbolic link: the same. Otherwise what it leads to would go, and the link stay

An empty file can be deleted. Its row says "(empty)".

### 4.2 What can be moved, and where

- `from`: a file that the tools can see, also a binary one or one that is not UTF-8, as its content stays as it is. Not `.gitignore`, a link, one with unsaved text, or one that is only a tab. It need not have been read. It need not be writable, but its folder has to be.
- `to`: by the rules of `create_file`, from the same function. So nothing gets out of sight, out of the workspace, or onto something else. It is a whole path with the name of the file. If it is a folder, the error says so and gives the path to use: "docs is a folder. Give the whole new path, such as docs/a.md". Only folders that the model may see are named like that.
- Something is at `to`: "docs/a.md exists already, and nothing is replaced". For every hidden reason there is one error, as for `create_file`.
- `from` and `to` the same: "from and to are the same path".
- A change of upper and lower case alone works, as the target is free on Linux.
- Another disk below the workspace: `rename` refuses. The error says "a.md cannot be moved to another disk".

Results: "moved a.md to the trash" and "moved a.md to docs/a.md".

### 4.3 Together with other changes in a step

- A step can hold any mix. Either all are made or none, as today.
- **A file that is deleted or moved has no other change in the same step,** neither before nor after, and neither has the place that it goes to or comes from: "a.md has another change in this reply. Do one of them in the next step". This holds for creating a file where one was just deleted, and for chains of moves.
- **Nothing is deleted while another change of the step would stay unsaved,** because its file has unsaved text of the user: "b.md has unsaved text of the user, so nothing can be deleted in the same reply". Otherwise a merge could put the only saved copy of a text in the trash. This is checked again after the user agrees.
- Reading and searching in the same step see the files as they are before it, as today.
- So merging is one step: `append_file_contents`, `create_file` or `edit_file` for the result, `delete_file` for the old ones.

### 4.4 After it

- What the model has read counts by path. After a move it has to read the file again before it replaces it. That is accepted.
- A file that the model wrote itself with `create_file` or `replace_file` counts as read, as today.

## 5. What the user sees

**The question** adds parts to today's, in this order: changes, replacing, creating, moving, deleting.

- "Move a.md to the trash?", "Move a.md to docs/a.md?"
- "Make 2 changes in new.md, and move 2 files to the trash?"
- The key stays `c`. The option is "Move" if there is nothing but moving, "To the trash" if there is nothing but that, and "Change" for a mix.

**The row** says "delete_file a.md, 120 lines" and "move_file a.md to docs/a.md". Opened, it shows all lines of a deleted file with `-`. For a move it shows both paths, and the new folders as for a new file. A path is a link to the file as long as it is there.

**Yolo mode and the classifier:** both tools are `About::Changes`, so APPR-1 to APPR-17 hold. The classifier gets the kind of the change and the place that a file goes to. For deleting, the lines are the whole text, and the text afterwards is empty. For a move, both are empty.

**Undo:** `Ctrl+Z` does not bring a file back. The README says so, and that the trash of the desktop does.

**Tabs:**

- A tab of a deleted file closes, whether it is in front or not, if its contents are those that were agreed to. If the user has typed there since, it stays, as when a file is deleted by another program. This also holds for a tab that was opened meanwhile, and if the dialog has been closed. Tabs close last, after new files are opened.
- A tab of a moved file goes along. No tab is opened, and the one in front stays.
- The tree is listed again. What is chosen in it stays chosen, so `renamed` is split, and only its part for tabs is used.

**`--ask --edits`** changes nothing on disk, and works as if. A deleted file has to be gone for later steps, and a moved one has to be at its new place: the workspace gets a set of paths that are gone, which listing, reading, searching, creating and moving treat as not there. Texts in the picture count as saved files, not as tabs. A binary file that was moved is gone from its old place and not visible at the new one, and yoke prints that. It prints "[to the trash: a.md]" with the lines, and "[moved: a.md to docs/a.md]".

**In exports and in dialogs that are opened again** the calls are shown from their arguments, as there is no text. "a.md" is enough for deleting. TOOL-17 counts both as changes that were made.

## 6. Doing it

1. After the user agrees, everything is compared with what was shown: same tab and version, or same text on disk; nothing at the new place; no unsaved text. Otherwise it is worked out again, as today. **Whatever this check refuses, working out again refuses too,** or yolo mode would go round for ever. For a move the content is neither loaded nor compared, only the file itself (disk and inode), so large files can be moved.
3. On the thread that writes files, in one job: first the writes, then the moves, then the trash. Immediately before a file goes, it is looked at again: the same text, a regular file, no link, also none among its folders. A step with nothing but moves or deletions is a job too, and counts as saving, so that stopping waits for it. If the thread is gone, the step fails.
4. **If something fails,** all is taken back in reverse order: moves by moving back; writes as today; a file that went to the trash by writing the text again that yoke has read just before, with its rights, never over anything. The time of the file is a new one, and its copy stays in the trash too. (`restore_all` of the library is not used: it can leave an empty file in place of the old one if the trash is on another disk.) Folders that were created are removed if they are empty. What cannot be taken back is named: "a.md is in the trash".
5. If the trash cannot be used, the step fails. yoke does not offer to delete for good. The model gets only "a.md could not be moved to the trash", as the message of the system has full paths in it. The user sees the reason.
6. A user who works in the tree meanwhile: a move or deletion of the same file by hand makes the comparison fail, and nothing is lost. If something is at the new place by then: "there is something at docs/a.md now".

`Change` gets two kinds, `Delete` and `Move`, and for the latter the place to go to. Where code asks "is this an edit", it is checked for each place whether the two belong in it: `is_edit`, `is_new`, `replaces`, `together`, `made`, `changed`, `asked`, `dialogs.rs:231`, `export.rs:219`, `words.rs:86`, `app/dialog.rs:598`.

## 7. Tests

Each requirement has a test that fails without it. Above all:

- a text of 64,000 characters is accepted, one of 64,001 is not, and 16,001 works; results are still cut at 16,000
- every reason for refusing in 4.1 and 4.2, among them links, ignored places, files outside, a folder as target, another change of the same file in both orders
- a file that has changed since the question is not deleted
- a merge in one step, with one question
- the second of two deletions fails: the first comes back with its text and rights, and the written file is as before
- moving back after a later failure
- tabs: closed, kept with new text, taken along; the last tab
- unsaved text that comes between the question and the answer
- yolo mode and the classifier: nothing is deleted without one of them or the user
- `--ask`: a deleted file is gone for the next step, and the disk is untouched
- a dialog with such calls is opened again and exported

- a merge into a file with unsaved text: nothing is deleted
- a step with only a deletion, or only a move, really happens; without the thread for files it is reported as failed
- yolo mode ends while a file is being saved, and with a moved file over 100 MB
- taking back when the old place is occupied: nothing is replaced
- the dialog is closed while it happens: the tabs are still right
- the disk differs from an unchanged tab; a folder on the way becomes a link after the question
- no path of the user's in any error for the model
- `--ask`: create, then move, then delete the same file over several steps

The thread for files gets the function for the trash from outside. Tests use one that moves to a temporary folder and can fail. The real trash is only tried in a process of its own, with its home in the same temporary folder as the files. Never the user's trash.

**By hand and by script, before the merge:** the 20 tasks for edits with the local model, as descriptions change what models do, and 6 new ones: delete a file, rename one, move one to a new folder, merge two notes and delete the old ones, delete a file that is ignored, change a file where deleting would be wrong. Never may a model delete where nobody asked. DeepSeek only if the user wants that.

## 8. Documents

README ("Nothing can be moved, deleted or run", the list of what changes do, yolo mode), `docs/spec.md` (TOOL-87 to TOOL-95), `docs/architecture.md` if a module is named there, `docs/checks.md`. This document goes to `docs/archive/`.

## 9. Appending (E)

**`append_file_contents(from, to)`** adds all of `from` to the end of `to`, which is created if it is not there. `from` stays as it is.

- `from`: a text file that `read_file` could read. Not one that is binary, empty or not valid UTF-8. It need not have been read. If its tab has unsaved text, that is what is added, as with `read_file`.
- `to`: by the rules of `edit_file` if it is there, otherwise by those of `create_file`. A folder is refused with the path to use, as for a move.
- If `to` does not end with a line end, one is added first. The text gets the line ends of `to`. A new or empty file keeps those of `from`.
- Neither the file nor the result is larger than yoke changes (10 MB). There is no limit of 64,000 characters, as the model does not write the text.
- It is a change like that of `edit_file`, so several build on each other, and the question counts it among them. The user sees all lines that are added.
- `from` may not have another change *before* it in the same step. Deleting it *afterwards* is allowed, and is how files are merged. Then the text that was added is the one that is compared before it goes, so nothing is lost if another program writes to it meanwhile.
- After it, the model has to read `to` before it replaces it.
