# Movable edge of the project pane

Agreed on 30 December 2026, for v0.1, and built. "Today" means the code before that, at `115fe14`. All paths and lines are from there.

**[V]** was read in the code. **[T]** was tried in a prototype in a separate copy: with tests, or with the release build in tmux 3.6. **[A]** is assumed.

## 1. Summary

The line on the right of the project pane can be dragged, like the edge between a text and its preview (MD-6).

| Wanted | What exists already |
|---|---|
| A column to hold | The pane's last column is its border, and no name is drawn there (`yoke/src/draw.rs`, `draw_tree`) [V] |
| Dragging an edge, and all the ways in which a drag ends | `Edge`, `mouse_on_edge`, `let_go` (`yoke/src/app/preview.rs` 169–318, `yoke/src/app.rs` 1602) [V] |
| A text, preview, dialog and results that fit any width | They do so for any width of the window [V] |

Three points shape the design:

1. **The pane has a width in columns, not a share.** Names do not get longer in a wider window.
2. **The width of the pane decides whether the preview fits beside the text.** That can change in the middle of a drag.
3. **A press on the line does something else today.** It chooses, opens or begins to drag the row beside it.

## 2. Requirement

| ID | Requirement |
|---|---|
| TREE-11 | Drag the right edge of the project pane, or move it with `Alt+<` and `Alt+>`. The pane keeps at least 10 columns, and what is beside it at least 20. The width is the same for all tabs and projects, and is the usual one again at the next start |

TREE-10 is the last number in use [V]. `PROJ-` is for searching a project.

## 3. Look and place

- **Column.** The border, which is the last column of `Places.tree`. It is one column wide. The edge of the preview has two, as there is a blank one after its line. Here, the next column belongs to the text, or to a dialog without line numbers.
- **What it costs.** Rows can no longer be clicked in that column: 1 of 32, or 1 of 10 in the narrowest pane. Names lose nothing, as they end one column before it today [V].
- **Line.** `│` in the `dim` style, as today. While the mouse is on it or holds it, `┃` in the `text` style, as for the preview.
- The line does not show the focus. The chosen row does that.

## 4. Width and limits

`W` is the width of the window.

| | Columns, with the line |
|---|---|
| Usual width, as today | `min(32, W / 3)` |
| Smallest that the user can give | 10 |
| Largest | `W - 20` |
| Windows with an edge to move | From 30 columns |

- **Today's layout stays the default at every width.** [T: 1 to 299]
- **Why 30.** From there on the usual width is always within the limits: at 30 columns all three are 10. In a narrower window the pane has its usual width, and the line cannot be moved.
- **Why 20 for the text.** It is the same number as in MD-6, and a text gets it today in a window of 30.

**State.** One value, `Option<u16>`: the columns that the user chose, or none for the usual width.

| Event | Effect |
|---|---|
| The window gets narrower | The pane gets narrower if it must. The chosen width is kept, and returns with the window |
| The pane is hidden and shown, or another project is opened | The width stays. So it belongs to `App`, and not to `Tree`, which is made anew for each project (`tree.rs`, `open_folder`) [V] |
| Another tab | The same width |
| The next start | The usual width |

**Why it is not kept in the settings.** Every running yoke follows the settings file (CONF-9). A drag in one window would move the pane in all others, which can have other sizes. Showing or hiding the pane, and the edge of the preview, are not kept either (`docs/spec-settings.md`, section 5).

## 5. With the preview, dialogs and results

The preview is beside the text only if both together have 80 columns (`BESIDE`). The rule does not change. It applies at each step of the drag, as it does when the window changes:

| While the pane gets wider, and less than 80 columns are left | |
|---|---|
| The focus is in the preview | The preview takes the place of the text |
| The focus is elsewhere | The preview goes, and the text stays. It is hidden, not closed |

- When the pane gets narrower again, in the same drag or later, both are back, with the same share. [T: in a window of 120, the switch is between a pane of 40 and one of 41, in both directions]
- The drag goes on. The focus does not change. There is no message.
- **This also helps.** In a window of 100 the preview takes the place of the text today. With a pane of 20 or less, it is beside it. [T]
- *Why not stop at that width:* the pane could then not get wider without closing the preview first, and the line would stick for no visible reason. In a window of 112, it could not move to the right at all.

**The second edge** keeps its share of what is left, so it moves too, more slowly. It is never less than 20 columns from the first, as the text keeps those. The mouse can hold only one of them.

**Dialogs and results** get narrower or wider with the text. Their rows wrap anew. Prompts, the menu, the tabs and the status bar use the whole window, and do not change.

## 6. Mouse

| Event | Effect |
|---|---|
| Press on the line | Holds it. No row is chosen or opened, and the focus stays |
| Drag | The line goes to the column of the mouse, as far as the limits. The row does not matter |
| Release | Lets go |
| `Moved`, or a press elsewhere | Lets go first: the release was missed, as over another pane of tmux [T] |
| Wheel | Scrolls what is under the pointer, as today. The line stays held |
| A key | Lets go, then does what it does |
| A prompt or menu opens | Lets go |
| The window gets narrower than 30 | Lets go at the next event |
| Right-click on the line | Opens the menu for the row beside it, as today |

**Order in `App::mouse`.** It stays as it is: the menu and prompts, a drag in the tree, a right-click in the tree, the edges, the scroll bars, the messages, the panels. So:

- **A file that is dragged over the line** still belongs to the drag, and the line does not get thicker. For a drop, the line counts as part of the pane, as today. `Places.tree` therefore keeps the column. [T]
- **A press that follows a missed release of a file** ends that drag, and can take the line at once: `mouse_with_tree_drag` passes presses on [V, `tree.rs`].
- **A press on the line never begins to drag a file,** as the edges come before `mouse_in_panel`.
- **A selection in the text or in the messages** goes on across the line, as it is not held.

## 7. Commands and keys

| Command | In `keys.toml` | Keys |
|---|---|---|
| Project Tree: Make Narrower | `narrow-tree` | `Alt+<` |
| Project Tree: Make Wider | `widen-tree` | `Alt+>` |
| Project Tree: Usual Width | `reset-tree-width` | |

- Each step is 4 columns, from the width on screen. They work with any focus, also in LLM dialogs, so they do not belong in `needs_file`.
- **Without a pane** they say why: `no project: open a folder with Open File`, `the project tree is hidden`, or `the window is too narrow to move the edge of the tree`.
- **Why these keys.** On many keyboards they are `Shift` with the keys for the preview's edge. No command uses them [V]. The parser and `keys.toml` accept them, and they arrive through tmux 3.6 with its default keys [T]. **Ptyxis is not tested.** `yoke --check` will list them.
- **Why not `Alt+,` and `Alt+.` when the tree has the focus.** They move the preview's edge from there today. The palette would show **Move Preview Edge Left** for something else, and one could not move the preview's edge from the tree.

## 8. One type for both edges

`Edge` becomes `Edges`, in a file of its own. It has both widths, but one hold and one place of the pointer:

```rust
pub enum Side { Tree, Preview }

pub struct Edges {
    /// The columns that the user gave to the tree.
    tree: Option<u16>,
    /// The columns of the source, of how many.
    share: (u16, u16),
    /// Which edge the mouse holds, and at which of its columns.
    held: Option<(Side, u16)>,
    /// The edge that the mouse is on.
    pointed: Option<Side>,
}
```

Two values of today's `Edge` would need two holds, two calls in `mouse`, and rules between them. The arithmetic is not shared, as one is a share and the other is not.

**One `Option<Hold>` for the whole mouse: later, as a change of its own.** Today the holds are `Tree.drag`, `App.dragging`, `App.selecting`, `App.held_bar` and `Edge.held`. This work adds none, so it does not need that change. Doing both at once would hide a mistake in either.

## 9. Performance

- Each new column draws the screen once. The text wraps only the rows on screen.
- With a preview, the whole page is laid out again on its own thread, which skips all but the newest request [V, `yoke-tui/src/preview.rs` 72–91]. The edge of the preview does the same today.

Measured with a release build at `115fe14`, on 60 rows, for 10 widths from 140 to 176 [T]:

| Text | Drawing, worst | Laying out the preview, median |
|---|---|---|
| 1 MB | 5 ms | 0.15 s |
| 9 to 10 MB | 7 ms | 1.5 to 1.7 s |

Drawing stays within the 16 ms of the quality targets. In a very large Markdown file the preview follows late, and shows its old rows meanwhile. Nothing more is needed. The messages of dialogs were not measured.

## 10. Problems in today's code

1. **A long line drifts upwards when its width changes. Fix it first.** `View::follow` rounds the top of the screen to the start of a row, and stores that. Each width rounds again, always backwards. With today's edge of the preview, moving it from 30 to 70 and back five times moved the top of a text from character 2,657 of a long line to 1,172 [T]. The new edge does this without a preview too. *Fix:* store the top only if the cursor made it change. With that, it stayed at 2,657, and all tests passed [T].
2. **The messages of a dialog lose their place when their width changes.** `Page.top` keeps its row number, and the rows are others. Scrolled to `start50` at 100 columns, a dialog showed `start32` at 50, and `start50` again at 100 [T]. It does not add up. MD-8 solved this for the preview, but the rows of a dialog do not have usable line numbers (`yoke-tui/src/dialog.rs` 155). It happens today when the window changes. *Not in this change:* see section 14.

## 11. Changes to the code

| Where | Change | Lines, about |
|---|---|---|
| `yoke-tui/src/view.rs` | `follow`: problem 1. A commit of its own, with its test | +4 |
| `yoke/src/app/edges.rs` (new), `preview.rs` | `Edge`, `within`, `move_edge` and `mouse_on_edge` move there, and become `Edges`. New: `tree`, `move_tree`, `tree_moves`, `move_tree_edge` | +80 |
| `yoke/src/draw.rs` | The width from `Edges` instead of `TREE`. `Places.tree_edge: Option<Rect>` and `Places.window: u16`. The thicker line in `draw_tree` | +25 |
| `yoke/src/app.rs` | The field, and three commands. The order in `mouse` does not change | +5 |
| `yoke/src/command.rs` | Three commands | +25 |
| `yoke/src/app/tests.rs` | Section 12 | +170 |

- `Places.tree_edge` is none if the pane is hidden or the window has fewer than 30 columns. Build it only then (`then(||`, not `then_some`): in a window of 1 or 2 columns the pane has no columns, and `x + width - 1` fails. [T: it did]
- The commands must ask `tree.visible` and `Places.window`, not `Places.tree_edge`. Keys that arrive together are used without a drawing in between: with the pane hidden, `F6` and `Alt+<` said that it still was. [T]
- No existing test needed a change [T]. There is no new dependency.

## 12. Tests

| Test | Checks |
|---|---|
| `the_usual_width_of_the_tree_is_as_before` | `min(32, W / 3)` for every window from 1 to 300, and within the limits from 30. Drawing fails at none |
| `the_edge_of_the_tree_can_be_dragged` | To 50, and beyond both limits. `┃` while held and pointed at, `│` otherwise. No row chosen or opened, focus and cursor unchanged |
| `the_tree_keeps_its_width` | After a narrow window, `F6` twice, another tab and another project |
| `dragging_the_edge_of_the_tree_ends_without_a_release_too` | `Moved`, a key, a prompt, a window of 29. The wheel does not let go |
| `the_edge_of_the_tree_leaves_its_neighbours_alone` | A file dragged over the line and dropped on it; a press on the line after a missed release of a file; selections in the text and in the messages across it; a right-click on it; a click in the first column of the text |
| `the_mouse_holds_one_edge` | After a missed release of each edge, a press on the other moves only that one |
| `a_wider_tree_can_hide_the_preview_and_bring_it_back` | A window of 120, columns 40, 41 and 40 in one drag, with the focus in the text and in the preview; a window of 100 with a pane of 20. The share of the preview is the same after it |
| `commands_move_the_edge_of_the_tree` | Steps, limits, the usual width, all three messages, `F6` and `Alt+>` without a drawing between them, and in a dialog |
| `a_long_line_stays_when_its_width_changes` | Problem 1, with the edge of the preview and that of the tree |

**By hand, as check 20:** *Open a project, and drag the line on the right of its pane. It gets thicker, and long names appear. Show a preview, and make the pane wide until it goes, and narrow until it is back. In tmux, release over another pane and move back: the line stays. Then use `Alt+<` and `Alt+>`.* In Ptyxis, check 7 (`yoke --check`) covers the keys.

## 13. Changes to the documents

- **README**, Projects: "Drag the line on the right of the tree to make it wider or narrower; it gets thicker where you can. `Alt+<` and `Alt+>` do the same, and **Project Tree: Usual Width** in the palette puts it back." And a row in the table of shortcuts.
- **spec-v0.1.md**: TREE-11 in section 4.5. KEY-3: "move the edges of the tree and the preview".
- **checks.md**: a row for TREE-11, the test of problem 1 in the row of EDIT-6, and check 20.
- **spec-settings.md**, section 5: add the width of the pane to what is not written.
- **spec-project-pane.md**: a link to this document.

**Not included:** scrolling the tree sideways; a width that follows the longest name; a double click for the usual width; hiding the pane by dragging it shut; an edge between the text and the results; a setting.

## 14. Decisions

| Question | Decision |
|---|---|
| Should the width be kept for the next start? | No, as for the preview. If it is missed, a setting for the usual width can come later, which a drag does not write |
| `Alt+<` and `Alt+>` as default keys? | Yes. If they do not arrive in Ptyxis, the commands stay in the palette without keys |
| May a wider pane hide the preview in the middle of a drag? | Yes. It comes back when the pane gets narrower |
| Fix the drift of long lines? | Yes, first, as a change of its own |
| Should dialogs keep their place when their width changes? | Yes, but as a change of its own. It is not new, and needs numbers for the rows of a dialog |
