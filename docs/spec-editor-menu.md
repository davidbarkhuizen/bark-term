# Context menu in the editor

Agreed on 29 December 2026, for release 0.1, and built. "Today" means the code before that, at `27ac665`.

## 1. Summary

A right-click in the text opens a menu with Cut, Copy, Paste and Select All. Paste is there only if there is text to paste.

Most of it exists: the project pane has a right-click menu ([its specification](spec-project-pane.md)) that can be used for the text too, and the four commands exist. A right-click in the text does nothing today. The new part is finding out whether there is something to paste.

## 2. Requirements

| ID | Requirement |
|---|---|
| EDIT-19 | A right-click in the text opens a menu of actions for the text |
| EDIT-20 | Paste is in the menu if there is text to paste, from the desktop's clipboard or copied in brk-edit |

KEY-3 asks for a keyboard equivalent of every mouse action. Each item has one already: `Ctrl+X`, `Ctrl+C`, `Ctrl+V` and `Ctrl+A`.

## 3. Contents

| Item | Shown | Does |
|---|---|---|
| Cut | If text is selected and may be changed | As `Ctrl+X` |
| Copy | If text is selected | As `Ctrl+C` |
| Paste | If there is text to paste and the text may be changed | As `Ctrl+V` |
| Select All | If the file is not empty | As `Ctrl+A` |

- `Ctrl+X` and `Ctrl+C` take the whole line if nothing is selected. The menu leaves them out in that case: a menu item that takes a line nobody marked would be surprising.
- The shortcut stands beside each item, so that the menu teaches it.
- Items that do not apply are left out, as in the project pane's menu, not shown in grey.
- If nothing applies, as in an empty file with nothing to paste, there is no menu, and the status bar says `nothing to do here`.

## 4. Behaviour

**Where the cursor goes.** A right-click inside selected text keeps the selection, so that Cut and Copy act on it. A right-click elsewhere moves the cursor there first, so that Paste goes where the click was. With several cursors, a click inside any selection keeps them all; elsewhere, one cursor is left.

**The menu itself** works like the one in the project pane: it opens on press; a left click or `Enter` runs an item; `Up` and `Down` move; `Esc` or a click elsewhere closes it; another right-click moves it. It covers the text and does not scroll it.

**Where it does not open.** The preview, the search results and the tab bar have no menu for now. The project pane keeps its own. While a prompt is open, clicks do nothing, as today.

**The terminal's own menu** stays available with `Shift` and a right-click.

## 5. Is there something to paste?

| Situation | Paste is offered |
|---|---|
| Local, text on the desktop's clipboard | Yes |
| Local, the clipboard holds an image or files, or nothing | Only if something was copied in brk-edit |
| Text was copied in brk-edit | Yes, also over SSH |
| **Over SSH, text copied on the user's own computer** | **No.** A remote program cannot see that clipboard: terminals do not allow it, or do not answer. The terminal's own paste works, with `Shift` and a right-click or its shortcut |

**It takes time to find out.** Another program holds the clipboard and must be asked, which is usually quick but can take seconds if that program is stuck. The menu must not change under the pointer once it is open, or the user could click the wrong item. The options:

| Option | For | Against |
|---|---|---|
| 1. Open at once, add Paste when the answer comes | No wait | Items move under the pointer |
| 2. Open when the answer comes | Always right | A stuck program delays the menu |
| 3. Open when the answer comes, or after 200 ms with Paste in it | Quick, stable, and nearly always right | If the answer is late, Paste may turn out to have nothing: `nothing to paste` |

**Proposal: 3.** Keys and clicks in the meantime wait, and then go to the menu.

Choosing Paste asks the clipboard again, as `Ctrl+V` does. It therefore pastes what is there at that moment, even if it changed while the menu was open.

The text on the clipboard is not shown in the menu. It may be a password.

## 6. Changes to the code

| Where | Change |
|---|---|
| `app.rs` | Right-click in the text; wait for the clipboard before opening; which items to show |
| `prompt.rs`, `draw.rs` | Menu items with a shortcut beside them |
| `app/menu.rs` | New: opens the menu for the text, and has the mouse handling that both menus share |

The clipboard code does not change: it can be asked already, and the answer says whether there is text. The app counts its questions, so that a late answer is not taken for the answer to a newer one. There is no new dependency.

## 7. Tests

- Each row of section 3, with and without a selection, in read-only text and in an empty file.
- A right-click inside a selection keeps it; elsewhere it moves the cursor, and Paste goes there.
- Paste is offered for text from the desktop and for text copied in brk-edit, and not otherwise.
- A clipboard that does not answer: the menu opens after 200 ms. Keys pressed meanwhile go to the menu, and a late answer is not taken for a later one.
- The menu in the project pane works as before.

By hand: in Ptyxis and in tmux, locally and over SSH, right-click with text, an image and nothing on the clipboard.

## 8. Decisions

| | Question | Decision |
|---|---|---|
| 1 | Which items? | **Cut, Copy, Paste, Select All** |
| 2 | Leave out items that do not apply, or show them in grey? | **Leave out**, as you described for Paste, and as in the project pane |
| 3 | Does a right-click outside the selection move the cursor? | **Yes**, so that Paste goes where the click was |
| 4 | How long may the menu wait for the clipboard? | **200 ms**, then it opens with Paste |

Not proposed: Undo and Redo, search for the selected word, items for links or Markdown, or a menu in the preview.
