# Changing files from LLM dialogs

For release 0.1. Proposed and built on 29 December 2026. [Section 12](#12-decisions) says what the owner decided. "Today" means the code at `745f0c6`.

## 1. Summary

With [tools](spec-llm-tools.md), a model can list, read and search a project. This adds one more, `edit_file`: the model proposes to replace a piece of a file, the user sees the change, and yoke makes it in a tab if the user agrees. The file on disk does not change until the user saves.

| Wanted | What exists already |
|---|---|
| Changing text as one undo step | `Buffer::replace`, which project replace uses for open files |
| Knowing whether a text has changed meanwhile | The version of a buffer, and the fingerprint of a file |
| Refusing files that are private | `reach`, which all tools share |
| Unsaved text that survives a crash | Recovery copies |
| Asking before something happens | The question about what tools found |

Six points shape the design:

1. **The user's review is the protection.** Tools are safe today because nothing can be changed or run. That ends here: a changed `build.rs`, Makefile or CI workflow runs later, when the user builds or pushes. So the whole change is shown, and nobody can agree to all changes in advance.
2. **Text is changed, not files.** A change is made in a tab and left unsaved. The user can undo it, and saves it.
3. **The model must not forget what it changed.** Today, an exchange that was stopped or failed is not sent again. If that hid a change, the model could make it twice.
4. **The rules for reading must not be changed by writing.** `.gitignore` says what the model may see.
5. **Typing goes on.** Tabs open in the background, and nothing takes the cursor away.
6. **A change that does not fit exactly is refused.** yoke does not guess what the model meant.

**Not included:** creating, deleting, moving and saving files, running programs, and agreeing in advance.

## 2. Requirements

| ID | Requirement |
|---|---|
| TOOL-11 | A model can propose to replace a piece of a file in the project, if the user has allowed changes in that dialog. They are not allowed unless `llm.toml` says so |
| TOOL-12 | Nothing changes before the user agrees, whatever the setting for tools is. All of the change is shown first |
| TOOL-13 | A change is made in a tab, as one undo step for each file, and is left unsaved. The tab in front, the cursor and what is being typed stay as they are |
| TOOL-14 | A change is made only to the text that it was shown for. If that has changed, the change is worked out and shown again, or fails |
| TOOL-15 | All changes of a step are made, or none |
| TOOL-16 | What the tools for reading cannot reach cannot be changed, and neither can the rules that say what that is |
| TOOL-17 | The model is told of every change that was made, also after its exchange was stopped or failed, while tools are on |

These change with it:

- **TOOL-1** said that tools "change nothing". It now says "unless TOOL-11 allows it".
- **Point 4 of the dialog specification** stays true: nothing in a reply is run or written to a file by itself.

## 3. The tool

| Argument | | |
|---|---|---|
| `path` | needed | Relative to the project folder |
| `old_text` | needed | The present text. It must be in the file exactly once |
| `new_text` | needed | What to put in its place. Empty to delete |

**Why this form.** The others fail in worse ways:

| Form | Problem |
|---|---|
| Line numbers | A number that is wrong, or old, changes the wrong place without an error |
| A unified diff | Models often count its lines wrongly |
| The whole file | Costs much, and small models lose parts of it |

**Finding the text**

- **Line ends do not count.** `read_file` does not show them, so the model cannot know them. `old_text` matches LF and CRLF alike, and every line end in `new_text` becomes the one that the file uses most, as when pasting.
- **Everything else counts,** also spaces at the end of a line. There is no approximate search.
- **Matches that overlap count** as several.
- **Several calls for one file** build on each other, in order. Reading and searching in the same step still see the text from before it, as today.

**What the model gets**

| Case | Result |
|---|---|
| Made | `changed src/disk.rs at line 212, in the editor. It is not saved yet, and the user may still change it` |
| Refused | `error: the user refused` |
| Not there | `error: old_text is not in src/disk.rs. Read the file again, and copy the text exactly, without the line numbers` |
| Several times | `error: old_text is in src/disk.rs 3 times, at line 4, 90, 212. Add the lines around it`, with at most 10 lines |
| Both texts are the same | `error: old_text and new_text are the same` |
| `old_text` is empty | `error: old_text is missing` |
| The file was changed while the user was asked, and the change does not fit any more | `error: the file has changed meanwhile. Read it again` |
| Another change of the step failed | `error: not made, as another change in this step failed` |
| Not possible: section 4 | `error: src/x.rs cannot be changed`, or, if the model may not know of it, `error: there is no file src/x.rs in the project` |

For the other arguments, an empty text means that they are missing. For `new_text`, only its absence does.

**Size.** Each text is at most 16,000 characters. A file of more than 10 MB cannot be changed.

## 4. What can be changed

The rules for reading apply first: inside the project after links are resolved, not ignored by Git, not in `.git`, and not yoke's own. A file must also be:

| Rule | Why |
|---|---|
| Not a `.gitignore`, in any folder | It says what the tools may read. A harmless-looking change, once saved, could show the model an `.env` |
| Text in valid UTF-8 | As for the user, who must accept a loss before editing such a file |
| Writable by the user | Otherwise the change could never be saved |
| Without unsaved text from an earlier session | Opening it would raise a question about that text. The user has to open the file and answer first. The row says so |

There is no list of files that are dangerous because something runs them. As with names that look secret, it would never be complete, and would seem to promise that it is.

### What a misled model can do

A file from elsewhere may tell the model to plant something. It can then propose a change, with a good explanation. What stands against that:

- The change is shown as it is, not as the model describes it, and with the real path of the file.
- Control characters and invisible ones that stand alone are shown as symbols, as everywhere in yoke. Letters that look like others are not marked.
- Nothing reaches the disk without the user saving.

**What remains:** a user who agrees without reading. And Save All, or saving when quitting, writes the change without showing it again.

### Errors can tell something

`old_text is not in the file` answers a question about the file. A model could find out a text piece by piece without the user agreeing to send anything. A step in which every call failed used to be sent without asking, as errors contain only what the model said itself. That was not exact:

- An error that depends on the contents of a file counts as something found. With `ask`, it is sent only if the user agrees.
- This also applies to errors of `read_file`: how many lines a file has, that it is binary, and that it is too large. They were sent without asking before.

## 5. A step with changes

```
calls ─► run on a copy ─► something found, and tools are "ask"?  ─► ask about sending
                                                                         │
      next request ◄─ write the step ◄─ make the changes ◄─ ask about the changes
```

1. The calls run on a thread, on the text of the tabs or of the disk. For `edit_file`, that means finding the place and working out the change. Nothing is changed yet.
2. If one change of a step fails, none of them is offered, and each gets an error.
3. The question about sending comes first, if there is one. Refusing it does not refuse the changes.
4. The question about the changes comes next.
5. If the user agrees, files that are not open are loaded on another thread. When all of them are there, and nothing has changed, all changes are made at once.
6. The step is written to the dialog's file, and the next request goes out.

**Changes are made last.** Until now, all results of a step can still become an error: when tools are turned off, or when the context is nearly full. After a change was made, that would tell the model something false. So the size of the step is checked before the question, and nothing can come between making the changes and writing the step.

**If the text has changed** while the question was open, because the user went on typing or another program wrote the file, the change is worked out again. If it still fits, it is shown and asked about again. If not, the model gets an error that says nothing about the new text.

**A step that would be the 21st** is not run, as today, so no change is offered.

**Opening in the background.** Opening a file otherwise holds back what is typed, brings its tab to the front and may ask about unsaved text. Here, the file gets a tab after the others and nothing else happens. The cursor in it is at the change. If the user opens the same file at that moment, there is still only one tab.

### Stopping, and failures

| When | What happens |
|---|---|
| `Esc` before the answer | As today. Nothing has changed |
| `Esc` while files are loaded | Nothing changes, and no tab is opened |
| Stopped, or failed, after a change | The change stays, and can be undone. The exchange **is sent** with the next question, up to its last step. The row says `[stopped: its changes were made, and it is part of what is sent next]` |

The last row is new, and necessary. The question goes back to the box, so the likely next key is `Enter`. Without the earlier steps, the model would start again, and *exactly once* does not always stop it: to insert a line, `old_text` is a line that is still there afterwards. The line would be inserted twice.

With tools off, steps are not sent, as today. The model then cannot change anything either.

A question then follows a result directly, without a reply between them. Section 9 says what the servers make of that.

## 6. The tab

```
 DeepSeek (remote, tools: on, edits)  waiting for you 0:07  deepseek-flash
 deepseek-flash
   The lock should not wait.
   ▾ edit_file src/disk.rs, line 212
       src/disk.rs:212
         fn save(&self) -> io::Result<()> {
       -     let lock = file.lock()?;
       +     let lock = file.try_lock()?;
 ──────────────────────────────────────────────────
 Make 1 change in src/disk.rs?  [c] Change  [r] Refuse  [Esc] Look first
```

- **The change is open** while yoke waits for the answer, and folds afterwards. Other rows start folded, as today.
- **All of it is shown,** with two lines before and after. Equal lines at the start and end of the two texts are left out. Nothing is cut, however long it is.
- **Changes in spaces** can be seen: those at the end of a changed line are shown as `·`, and tabs as `→`.
- **Themes** get two more styles, for lines that were removed and added. The marks `-` and `+` are always there, as colours alone are not enough.
- **The path is the real one,** after links. In the unfolded row it is a link that goes to the place, by mouse or keyboard. `Enter` on the row itself still folds it.
- **The header** says `edits` if they are allowed.

**The question**

| Answer | What happens |
|---|---|
| `c` Change | All changes of the step are made |
| `r` Refuse | None is. The model may try something else |
| `Esc` Look first | As for sending: the question closes, `Enter` in the box asks again, and a second `Esc` stops the exchange |

There is no `Always`. The question has other keys than the one about sending, so that a habit does not answer it. It follows the same rules: only while the dialog is in front, and not until no key has come for half a second.

For several files it says `Make 3 changes in 2 files?`.

**Undoing.** `Ctrl+Z` in each tab. There is no single undo for several files, as after replacing in a project. The model is not told, which is why its result says that the user may change the text. If it goes on from old text, `old_text` does not fit.

**Command**

| Command | Default key | |
|---|---|---|
| Allow or Stop LLM Edits | | For this dialog. If tools are off, it says `turn on tools first` |

Stopping counts as Refuse if yoke is waiting for an answer about changes.

## 7. Settings

In `llm.toml`, for each server:

```toml
# Whether the model may also propose changes to files. Each is shown first,
# and made only if you agree. off or ask
edits = "off"
```

- It is not part of `tools`, because somebody who allowed reading has not agreed to changes, and because models with fewer tools choose better.
- There is no `on`.
- It has an effect only if `tools` is `ask` or `on`.
- A dialog that is opened again has the setting it had. Each change is asked about anyway.
- Changing the setting changes the list of tools, so DeepSeek's cache does not know the next request. That happens once.

## 8. Structure

| Where | Change |
|---|---|
| `yoke/src/tools.rs` | The fourth tool, listed only if edits are allowed. It works out a `Change`, and still changes nothing |
| `yoke-project` | Whether a file is writable, beside `save`, which needs this too |
| `yoke/src/tools/edit.rs` (new) | Finding the place, the lines to show, and several changes as one replacement |
| `yoke/src/app/dialog/edits.rs` (new) | The question, checking versions, making the changes |
| `yoke/src/app/dialog/steps.rs` | The order of the two questions. When a step may be sent without asking |
| `yoke/src/app/dialog.rs` | Which exchanges are sent. Rows with changes |
| `yoke-tui/src/dialog.rs`, `theme.rs` | Removed and added lines |
| `yoke/src/llm.rs` | The setting, and changes for `--ask` |

```rust
pub struct Change {
    pub path: PathBuf,           // the real one
    pub seen: Seen,              // the text it was worked out for
    pub line: usize,
    pub shown: Vec<String>,      // for the user
    pub place: Range<usize>,     // characters
    pub new: String,             // with the line ends of the file
    pub text: Rope,              // all of the file afterwards
}

pub enum Seen { Open { id: u64, version: u64 }, Disk(Fingerprint) }
```

**The dialog's file.** The call has the texts already, and its result says whether the change was made, so a step needs nothing new. The question's line gets `edits`. The format stays at version 2, as no release has it yet.

**`--ask SERVER FOLDER --edits`** prints each change, and makes it in memory only: later calls see it, the disk does not. There is no question.

There is no new dependency. The program may be 10 MB, and has 9.0.

## 9. Trying it first

Whether models can copy a text exactly decides whether this is worth building, and most of all for a small local one. So `--ask` comes first, and is tried with both servers on a small made-up project with known answers: changing a line, inserting, deleting, a line that occurs several times, a file with CRLF, tabs, and changes in two files.

For each server, at least 20 tasks. Recorded are how many changes fit at the first try, how many after an error, how many had the right effect, and how many steps they took.

**The limit:** at least 80% with the right effect. If the local model stays below that, the form in section 3 is reconsidered before anything else is built.

**Result:** DeepSeek got 20 of 20 right, and the local model 19 of 20. [checks.md](../checks.md#results-on-29-december-2026-1) has the details.

Also tried here: a question that directly follows a result (section 5). Both servers accept it. DeepSeek saw that the change was made. The local model often proposed the same change again, in 2 of 3 tries, and a note that the change was made did not reliably prevent it. So there is no such note. The user sees the change again, and can refuse it.

## 10. Tests

CI never uses the network or a key, as before.

- **Finding:** each row of the table in section 3; LF, CRLF and mixed files; tabs; wide characters; the start and the end of a file, with and without a last line end; overlapping matches; two calls for one file, also where the second needs the first
- **Reach:** everything that the tests for reading try; `.gitignore` in the project and in a folder, and through a link; files that are read-only, binary, not UTF-8, too large, or have unsaved text from earlier
- **Consent:** nothing changes before the answer, with `ask` and with `on`; an error about the contents is not sent before the user agrees
- **Making changes:** a file in front, in another tab and not open; one undo step; not saved; the tab in front, the cursor and typing stay as they are; all or none when one of two files has changed
- **Meanwhile:** typing in the file while the question is open; another program writes it; its tab is closed; the user opens it
- **Never false:** turning tools or edits off, and a context that is nearly full, at each point of a step
- **After stopping:** the exact next request after an exchange that was stopped, and one that failed, with a change in it; the same after opening the dialog again
- **The screen:** a long change; only spaces changed; a narrow window; a path with control characters
- **Recovery:** the change is in the recovery copy after a crash

With the real servers, in the tab: agreeing, refusing, typing while the question is open, and stopping after a change and then sending the question again.

## 11. Order of work

One pull request at a time, each merged before the next begins.

| PR | What | Done when |
|---|---|---|
| 1 | `edit_file` in `tools.rs`, and `--ask` with `--edits` | Section 9 is done, and its results are in [checks.md](../checks.md) |
| 2 | Errors that tell something; exchanges with changes are sent again | The tests for each pass. The model still cannot change anything in the editor |
| 3 | The rows, the question, making the changes, the setting and the command | TOOL-11 to TOOL-17, with both servers |
| 4 | README, the changes to the other two specifications, and the checks by hand | [checks.md](../checks.md) has a row for each requirement |

## 12. Decisions

The owner decided on 29 December 2026.

| | Question | Decision |
|---|---|---|
| 1 | In release 0.1, or after it? | **In 0.1.** The release does not have to come first |
| 2 | Its own setting? | **Yes, and off at first** |
| 3 | Creating files? | **In a second version.** It is often needed, for tests and modules. But Git's rules are only checked for files that exist, and the tools do not see a tab without a file |
| 4 | Deleting, moving, saving, running? | **No** |
| 5 | Agree to each change, or to all of a step? | **To all of a step.** They often depend on each other. A part can be undone in its tab |

The details in the other sections are recommendations.
