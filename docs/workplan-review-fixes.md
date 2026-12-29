# Workplan: fixes from the code review

A review of the whole code on 29 December 2026, at `564b456`, found seven bugs. This plan fixes them in six pull requests. Each bug was confirmed by reading the code, not by running the editor, so each fix starts with a test that fails.

Line numbers are those of `564b456`. Search for the function name if they have moved.

## Status

| PR | Branch | Fixes | Requirement | Merged |
|---|---|---|---|---|
| 1 | `recover-open-file` | Recover Unsaved Text does nothing for an open file | FILE-9 | #29 |
| 2 | `copy-nothing` | Copying on the empty last line empties the clipboard | EDIT-3 | #30 |
| 3 | `join-pieces` | Text from several cursors is joined wrongly (two bugs) | EDIT-3 | #31 |
| 4 | `find-other-tab` | Find Next can jump in another tab | FIND-2 | #32 |
| 5 | `mouse-side-buttons` | The Back and Forward buttons act as clicks | KEY-3 | #33 |
| 6 | `watch-new-folder` | A folder that is deleted and created again is not watched | FILE-7 | #34 |

Lost text comes first, then wrong text, then the rest. Only PR 3 depends on another: it changes the same function as PR 2.

## Rules

- **One at a time, not stacked.** Start each branch from an up-to-date `main`, and merge it before starting the next.
- **Keep it small.** Fix the bug and nothing else: no new features, settings, dependencies or general hardening. If a fix needs much more code than described here, stop and ask.
- **Test first.** Write the test, see it fail for the expected reason, then fix the bug. If it does not fail, the finding may be wrong: stop and find out before changing anything.
- **Extend a nearby test** where that is enough.
- Each PR also adds any new test to its requirement in [checks.md](checks.md), and puts its own PR number under Merged above.

## Steps for each PR

1. `git switch main && git pull --ff-only && git switch -c BRANCH`
2. Write the failing test, then the fix.
3. Run what CI runs:
   ```
   cargo fmt --all --check
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace --locked
   ```
4. Commit, push and open the PR. Say what was wrong, what changed and what was tested.
5. When the PR exists, put its number in the table above, commit and push.
6. Wait for all three CI jobs: `gh pr checks --watch`. If one fails, fix it in the same PR. Never merge with a failing job.
7. `gh pr merge --merge --delete-branch`, then start again at step 1.

## PR 1: Recover text into a file that is already open

**Bug.** After a crash, open `a.txt` and press `Esc` at the question about its unsaved text. Then run Recover Unsaved Text and choose `a.txt`. Its tab is shown and nothing is restored.

**Cause.** `App::list_copies` (`crates/brk-edit/src/app.rs:883`) uses `Action::OpenFile` for every copy that has a path. For an open file the answer is `Opened::Already`, which only shows the tab.

**Fix.** In `app.rs`:

- `list_copies`: if a document has that path, use `Action::Restore(Some(id), copy)`. Otherwise keep `Action::OpenFile`. Correct the comment there.
- `claimed`: once the document is found, make it the current one and move the focus to the text, as it may be in another tab.

If the open document has newer edits, restoring replaces them. That is one undo step, so nothing is lost, and no extra question is needed.

**Test.** New, beside `abandoned_copies_are_offered_when_their_file_opens`: `a_copy_can_be_restored_after_its_file_is_open`. Use `abandon`, open the file, press `Esc` at the question, go to another tab, then run `Command::Recover` and press `Enter`. The file's tab is in front with the restored text, and `ctrl+z` returns the earlier text.

## PR 2: Do not copy nothing

**Bug.** Copy a paragraph, go to the empty last line and press `Ctrl+C` or `Ctrl+X`. The paragraph is gone from the clipboard, both inside brk-edit and on the desktop.

**Cause.** `Buffer::copy` returns one empty piece there, and `Clipboard::copy` (`crates/brk-edit-tui/src/clipboard.rs:63`) stores and sends it.

**Fix.** Return at the start of `Clipboard::copy` if every piece is empty. `App::paste` has the same check. This one place covers both Copy and Cut.

**Test.** New, beside `pasting_nothing_keeps_the_selection`: `copying_nothing_keeps_the_clipboard`. In a file `one\n`, press `ctrl+a`, `ctrl+c`, `ctrl+end`, `ctrl+c`, `ctrl+x`, `ctrl+v`. The text is `one\none\n`.

## PR 3: Join pieces with the right line endings

**Bugs.** Both happen when text copied at several cursors is pasted at a different number of cursors:

- In a CRLF file, the pieces are joined with LF alone, so the file gets mixed line endings. The specification says that every line end in pasted text becomes the file's own.
- With nothing selected, whole lines are copied. Each piece already ends its line, and joining adds another line end: `one\n` and `two\n` become `one\n\ntwo\n`. Other programs get the blank line too.

**Cause.** `pieces.join("\n")`, in `Buffer::paste` (`crates/brk-edit-core/src/buffer.rs:239`), `Clipboard::copy` and `Clipboard::paste`.

**Fix.**

- Add one public function to `buffer.rs`, `join(pieces: &[String], ending: &str) -> String`. It adds `ending` before a piece only if there is text before it that does not already end with a line feed.
- `Buffer::paste` takes the line ending as a second argument and uses `join`. `App::insert_pieces` already has the ending at hand.
- `Clipboard::copy` and `Clipboard::paste` use `join(…, "\n")`. They must always agree, as `paste` compares the desktop's text with it to see whether another program has copied something since.

**Tests.**

- Extend `copy_takes_the_line_and_paste_gives_each_cursor_its_piece` in `buffer.rs`: whole lines pasted at one cursor get no blank line, and pieces without line ends are joined with the ending that is passed. Update the other calls to `paste` in those tests.
- Extend `copy_and_paste_with_several_cursors` in `app/tests.rs`: in a CRLF file, copy a word at several cursors and paste it at one. Every line still ends with CRLF.

## PR 4: Find Next stays in its tab

**Bug.** In a very large file, press `F3` and change tab before the search ends. The cursor of the other tab jumps to a match there.

**Cause.** `Find::then` says where to go once the matches are known, but not in which document. `App::found` (`crates/brk-edit/src/app/find.rs:294`) takes the change of tab for a change of the text, and searches the new tab. With the find bar open, `refresh_matches` starts that search as well.

**Fix.** Keep the document with the jump: `then: Option<(Id, Then)>`. `search` stores the current document's id, and `go_to_match`, the only place that acts on it, does nothing if the current document is another one.

Do not clear `then` in `App::show` instead. The tab also changes without it, for example in `App::add` when a file opens.

**Test.** New, beside `finds_while_typing_and_steps_through`: `a_search_does_not_move_the_cursor_of_another_tab`. Open two files that both have a match, and search in one so that the pattern is set. Edit it so that the matches must be found again, press `f3`, and change tab before any message is handled. Handle messages until no search is left. The cursor of the second tab has not moved. The test helpers only handle messages when asked, so the test needs no large file.

## PR 5: Ignore the side buttons of a mouse

**Bug.** In a terminal that reports them, the Back button acts as a left click and Forward as a middle click. Back moves the cursor and loses the selection, or opens a file in the tree.

**Cause.** `mouse_event` (`crates/brk-edit-tui/src/input/parser.rs:291`) reads the button from the low two bits. The side buttons are 128 and 129.

**Fix.** Return `None` if `code & 128 != 0`. The sequence is then read and ignored, like other unknown ones.

**Test.** Extend the last part of `pieces_are_never_typed`, on unknown sequences, with a press and a release of button 128.

## PR 6: Watch a folder again after it was deleted

**Bug.** Open `gen/a.rs`, switch to a Git branch without `gen`, and switch back. Later changes to the file by other programs go unnoticed until the tab changes or the file is saved.

**Cause.** The kernel stops watching a deleted folder. `Watch::set` (`crates/brk-edit/src/disk.rs:484`) still has it in `folders`, so it never asks again.

**Fix.**

- `Watch::set`: remove `self.folders.contains(folder) ||`, so that every wanted folder is asked for each time. In `notify` 9, asking again for a watched folder keeps the watch, and a folder that is gone gives an error and leaves the set.
- `App::show`: call `self.watch()` after `self.check(index)`. Changing tabs then repairs the watch.

This costs one system call for each watched folder when the tab changes, on the disk thread. With one tab and nothing else changing, the watch is still not repaired. Saving checks the file in any case, and more than this would need a timer or a watch on the parent folders, which is not worth its code.

**Test.** New, beside `changes_by_other_programs_are_noticed`: `a_folder_that_returns_is_watched_again`. Open `a` and `gen/b`, with `gen/b` in front. Delete `gen` and wait until the tab is marked as deleted. Create both again with other text, change tab and back, and wait for the reload. Clear the notice, write to `gen/b` once more without changing tab, and wait for the second reload.

## Done when

- All six PRs are merged, the table is complete, and CI passes on `main`.
- One check by hand: in a CRLF file, copy whole lines at several cursors and paste them into another desktop program. There are no blank lines between them.

## After this plan

For the next features, investigate a vertical scroll bar on the right of the active tab. It is an idea to look into, not a decision, and it must be worth its code. It is not part of this plan.
