# Project pane: context menu and moving files

Agreed on 28 December 2026, for release 0.1, and built. The requirements are in section 4.5 of [the v0.1 specification](../spec-v0.1.md); this document has the details and the reasons. The edge of the pane, which can be moved, has [a specification of its own](spec-project-pane-edge.md).

## 1. Summary

Both features are possible in Ptyxis and in tmux, with no new dependency and no change to the terminal set-up.

| Wanted | Possible? | What exists already |
|---|---|---|
| Right-click for a context menu, with New Folder | Yes | Right-clicks reach yoke and are decoded, then ignored. New File, New Folder, Rename and Delete exist as palette commands |
| Drag a file from one folder to another | Yes | Drags are decoded. Renaming already moves a path without ever replacing anything, and updates open tabs |

Three points shape the design:

1. **A click in the tree must act when the button is released, not when it is pressed.** Today, pressing on a file opens it, so every drag would open the file first.
2. **In tmux, a drag can end without yoke being told.** This happens when the button is released over another pane.
3. **One row is a small target.** A slip of one row while clicking could move a file into the folder next to it, and there is no undo for moves. A drop therefore asks before moving.

## 2. Requirements

TREE-7 is the context menu, TREE-8 is dragging, and TREE-9 is the Move command.

TREE-9 was not asked for. It is here because KEY-3 says that every mouse action has a keyboard equivalent. The menu needs no equivalent of its own, as everything in it is in the palette.

TREE-4 also says that a move, like a create or rename, never replaces an existing item.

## 3. Context menu (TREE-7)

### Contents

| Right-click on | Menu |
|---|---|
| A folder | New File, New Folder, Copy File Path, Copy Relative File Path, Rename, Move, Delete |
| A file, or anything else listed | The same |
| Empty space below the list | New File, New Folder |

New items go in the folder that was clicked, in the folder that holds the clicked file, or in the project folder for empty space. The name prompt already says where: `New folder in ~/project/src`.

The two that copy (TREE-10) were added on 29 December 2026. The relative path starts at the project folder. A path that is not valid UTF-8 is refused, as the clipboard would get a different name.

### Behaviour

- The menu opens when the right button is pressed. The clicked row becomes the chosen row, and the pane takes the focus. The row is not opened or expanded.
- A left click on an item runs it. A click anywhere else closes the menu and does nothing more, so it cannot also open a file.
- `Up`, `Down` and `Enter` also work. `Esc` closes the menu. Other keys are ignored.
- Another right-click in the pane moves the menu there.
- The mouse wheel does nothing while the menu is open.
- If the window is resized, the menu is placed again so that it fits.
- Each action continues as it does today: a name prompt for New File, New Folder and Rename, and a question for Delete.

### Appearance

The menu is a box over the pane and, if necessary, the text. Its corner is just below the pointer, so that the clicked row stays in sight. It opens upwards if there is no room below, and shifts left if there is no room to the right. The chosen item has both the `>` mark and the `chosen` style, because colour must not be the only signal.

```
 ▾ src             │  12 fn main() {
     app.rs        │  13     let x = 1;
>    draw.rs       │  14 }
       ┌─────────────────────────┐
       │>New File                │
       │ New Folder              │
       │ Copy File Path          │
       │ Copy Relative File Path │
       │ Rename                  │
       │ Move                    │
       │ Delete                  │
       └─────────────────────────┘
```

### The target must not shift

The tree can change while the menu is open, for example during a build. The menu must remember the **path** that was clicked, not its row number. Today's commands act on whichever row is chosen when they run. If the clicked file vanished, that would be a different file, and the action could be Delete.

## 4. Drag and drop (TREE-8)

### Steps

1. **Press** the left button on a row: the row is chosen, and its path is remembered. Nothing opens.
2. **Release** on the same row, without having left it: the file opens, or the folder expands or collapses. This is an ordinary click.
3. **Move** to another row with the button held: a drag begins. The status bar shows `move draw.rs to src/app`, or why it cannot be moved there.
4. **Release** on a valid target: yoke asks `Move src/draw.rs to src/app?  [m] Move  [Esc] Cancel`.
5. Afterwards the status bar says `moved draw.rs to src/app`.

Returning to the starting row and releasing there cancels the drag; it does not count as a click.

### Where a drop goes

| Released on | Goes to |
|---|---|
| A folder, open or closed | That folder |
| A file | The folder that holds the file |
| Empty space below the list | The project folder |
| The text, tabs, results or status bar | Nowhere: cancelled |

The whole target folder is marked by its own row, with a `+` in the mark column and the `chosen` style. For the project folder, which has no row, the status bar alone shows the target.

If a project's top level holds only folders, and the list fills the pane, there is nowhere to drop for the project folder. The Move command covers this case.

### Refused, with a reason

- Into the folder it is already in. This does nothing.
- A folder into itself or a folder inside it.
- Onto a link that leads back to a folder above it (`Kind::Loop`), or into a target that is no longer there.
- While a file being moved is still being saved. This is the same check that renaming has.

### Long lists

While a drag is held at the top or bottom row of the pane, the list scrolls by one row about every 100 ms. The terminal sends nothing while the pointer is still, so this needs a timer. The app's existing deadline mechanism supports that, and it costs nothing when no drag is in progress. The wheel also scrolls during a drag.

Scrolling currently works by moving the chosen row, because drawing always keeps that row visible. During a drag, the list must scroll without changing the choice.

Closed folders do not open by themselves when the pointer rests on them. A file can be dropped on a closed folder; to reach a folder inside it, open it first or use the Move command.

### When a drag is cancelled

- `Esc`, or any other key. The key does nothing else.
- A mouse movement with no button held, or a new press. Either means that the release was missed, as happens in tmux.
- The tree is hidden, another project is opened, a prompt appears, or the dragged item is no longer listed.

## 5. Move command (TREE-9)

**Project Tree: Move** is in the palette and the context menu, with no default shortcut. In `keys.toml` it is `tree-move`.

It asks `Move draw.rs to folder:`, starting with the current folder's path. `Tab` completes folder names only. `Enter` moves without a further question, since the destination was typed on purpose.

The destination must be an existing folder inside the project, after links are resolved. Folders are not created, and the name does not change; use New Folder and Rename for those.

## 6. What a move does

A move is the existing rename, with a different parent folder. It uses `renameat2` with `RENAME_NOREPLACE`, so it is one step, and never replaces anything.

| Case | Result |
|---|---|
| The name is taken in the destination | Refused: `src/app/draw.rs already exists` |
| No permission | Refused, with the system's message |
| The destination is on another disk (`EXDEV`) | Refused: `cannot move to another disk`. Copying and then deleting could stop halfway, so it is not attempted |
| The disk cannot rename without the risk of replacing | Refused, as for renaming now |
| Open tabs, including those inside a moved folder | Keep their text, unsaved changes and undo history, and follow the new path |
| Recovery copies | Rewritten with the new path, as for renaming now |
| A symbolic link | The link itself moves, not its target. A relative link may stop working, as with `mv` |
| A drop on a linked folder | Goes to the folder the link points to, even outside the project. The question shows the real path |

After a move, both the old and the new parent folder are listed again. The moved item becomes the chosen row if its new folder is open. If that folder is closed, it stays closed, the folder is chosen instead, and no later selection is left pending.

Files that refer to the moved file, such as `mod` lines or Markdown links, are not changed.

## 7. Existing bug to fix first

**Renaming a file inside a linked folder leaves its tab on the old path.** I confirmed this with a test in a separate copy of the code: with `link → real`, opening `link/a.txt` and renaming it to `b.txt` leaves the tab on `real/a.txt`, which no longer exists.

The tab holds the real path, but the tree passes the path through the link, so the two never match. The check for a save in progress and the marking of tabs after a delete compare the same paths, and fail in the same way. Moving would inherit these faults, and is more likely to meet them.

The fix is to resolve the parent folder of both paths, but not the item itself, before comparing them with open tabs.

A smaller fault nearby: moving a folder into itself through a link gives `EINVAL`, which is currently reported as "this disk cannot rename without the risk of replacing a file". Resolving the paths first fixes this as well.

## 8. Changes to the code

| File | Change |
|---|---|
| `yoke/src/app.rs` | `mouse_in_panel`: act on release in the tree, and handle right-press and drag. `mouse`: pass clicks to an open menu instead of ignoring them. `deadline` and `tick`: scrolling during a drag. `prompt_key` and `accept`: the menu and the Move prompt |
| `yoke/src/app/tree.rs` | Drag state (source path, target, whether the pointer has left the row). Commands take an explicit target path. `tree_changed` lists both parents. The fix in section 7 |
| `yoke/src/prompt.rs` | A `Menu` prompt (position, items, chosen item) and a `Move` prompt with a `PathField`. Actions that carry a path |
| `yoke/src/draw.rs` | Draw the menu and the drop target, and report the menu's place for the mouse. Scroll separately from the chosen row during a drag |
| `yoke/src/command.rs` | `TreeMove` |
| `yoke/src/disk.rs` | Completion that offers folders only. `TreeJob::Rename` is reused |
| `yoke-project/src/tree.rs` | A clear message for `EXDEV` |
| `README.md`, `docs/spec-v0.1.md`, `docs/checks.md` | The new actions, requirements, tests and checks by hand |

The input parser and the terminal set-up do not change. The search results panel keeps acting on press.

## 9. Tests

Automated, using the existing `project` helper and simulated mouse events:

- **Menu:** each item acts on the clicked path; empty space means the project folder; a click outside only closes it; the menu fits at every edge of an 80×24 window; the clicked file vanishing while the menu is open never affects another file.
- **Click:** press and release opens a file; press alone does not. `the_mouse_uses_the_tree_and_the_results` needs a release added.
- **Drag:** onto a folder, a file and empty space; every refusal in section 4; leaving and returning does not open the file; a missed release cancels; a held drag scrolls.
- **Move:** an open tab with unsaved text follows its file and saves to the new place; the same for a file inside a moved folder; an existing name is refused and both files are unchanged; `EXDEV` gives its message.
- **Links:** the bug in section 7, for both renaming and moving.

By hand, in Ptyxis and again in tmux: right-click in the pane and create a folder; drag a file to another folder; in tmux, also release a drag over another pane and check that nothing moves.

## 10. Decisions

All five were agreed as recommended.

| | Question | Decision |
|---|---|---|
| 1 | Ask before a dropped item moves? | **Yes.** A slip of one row is easy, and moves have no undo. The cost is one key press for each move |
| 2 | Allow folders to be dragged, as well as files? | **Yes.** You asked for files, but the move is the same operation, and tabs inside renamed folders are already handled |
| 3 | Add the Move command? | **Yes.** KEY-3 requires a keyboard equivalent, and it reaches places a drag cannot |
| 4 | Put Rename, Move and Delete in the menu, as well as the New items? | **Yes.** All but Move exist already |
| 5 | Include this in 0.1, or do it afterwards? | **In 0.1**, before the two weeks of daily use, so that they test it. This extends the agreed scope |

Not proposed: selecting several items, copying by drag, dragging to or from other programs, undoing moves, opening closed folders by hovering, and updating references to moved files.

## 11. Suggested order

Three pull requests, each useful alone:

1. The fix for linked folders (section 7).
2. The context menu, with the existing actions.
3. Moving: the command first, then dragging, which uses the same code.

## Appendix: evidence

Checked on this machine: Ptyxis 50.1, VTE 0.84.0, tmux 3.6.

**tmux, tested.** I sent mouse sequences to a separate tmux server and recorded what a program inside it received, with tmux's `mouse` option both off and on. The results were the same:

| Sent | Received |
|---|---|
| Right press and release | Both. tmux's own right-click menu does not appear, because its default binding passes the click to programs that use the mouse |
| Left press, drag, release in the same pane | All |
| Wheel during a drag | All |
| Left press, drag, release over another pane | **The release and the movement in the other pane never arrive.** The next movement in the first pane arrives with no button held |

A personal tmux configuration that rebinds `MouseDown3Pane` or `MouseDrag1Pane` could change this.

**Ptyxis, from the VTE 0.84.0 source, not tested by hand** (`src/vte.cc`):

- A right-click goes to the program if it uses the mouse. The terminal's own menu appears only if the program does not take the click.
- `Shift` with a right-click always opens the terminal's own menu, so that menu stays available.
- Positions outside the window are reported as the nearest cell inside it. A release to the left of the window therefore looks like a release in the project pane. This is another reason to ask before moving.

**Moving, tested** with `renameat2` and `RENAME_NOREPLACE`: an existing name gives `EEXIST`, also when the same folder is reached through a link; a folder into itself gives `EINVAL`, also through a link; another disk gives `EXDEV`; a read-only folder gives `EACCES`. A relative link moved to another depth stopped working.
