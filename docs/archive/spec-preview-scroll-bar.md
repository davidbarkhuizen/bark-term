# Scroll bar in the Markdown preview

Agreed on 30 December 2026, for v0.1, and built. "Today" means the code before that, at `a243e55`, which includes the movable edge (MD-6). All paths and lines are from there.

**[V]** was read in the code. **[C]** was checked by calculation. **[A]** is assumed. These marks are from before it was built.

## 1. Summary

The preview gets a scroll bar in its last column. It looks and works like the one of the text (EDIT-21), and shares its arithmetic and its mouse handling.

| Wanted | What exists already |
|---|---|
| Size and place of a handle | `View::extent`, `handle`, `move_handle` (`yoke-tui/src/view.rs` 171–222) [V] |
| Holding the handle | `mouse_on_scroll_bar`, `held_row` (`yoke/src/app.rs` 1495, 196) [V] |
| The length of the page | `Sheet::height()`, the exact number of rows (`yoke-tui/src/preview.rs` 111) [V] |
| Scrolling within bounds | `Page::last_top`, `keep_inside` (`yoke/src/app/preview.rs` 84–92) [V] |

Two points shape the design:

1. **The width decides the number of rows.** A bar that comes and goes would change the wrapping, and so whether it is needed.
2. **The preview follows the text.** Scrolling it by its bar must not be undone at the next draw, and must not end following for good.

## 2. Requirements

| ID | Requirement |
|---|---|
| MD-7 | A scroll bar on the right of the preview shows which part is visible, unless all of it is. Dragging its handle, or clicking elsewhere on it, scrolls the preview. The text, its cursor and the focus stay as they are |
| MD-8 | A preview that the user has scrolled keeps its place until the text scrolls, also when its width changes |

KEY-3 applies: section 7 lists the keys. MD-8 goes beyond the request, for the reason in section 6.

## 3. Look and place

- **Column.** The last one of the preview, both beside the text and in place of it. There is no gap before it, as in the text.
- **Always reserved,** even if the page fits. The rows are laid out one column narrower than today.
  - *Why:* a page can fit in 40 columns and not in 39. A bar shown only when needed would then be needed because it is shown. Each change would also need a new layout, and the page would jump while typing.
  - The text does the same: `View::bar` takes the column, and only the handle comes and goes [V, `view.rs` 107, 190].
- **No track.** Without a handle, the column is blank.
- **Handle.** One column, in the `bar` style of the theme, with `│` in each row.
  - *Why the line:* the text's handle is blank cells in the `bar` style [V, `draw.rs` 158]. In the `dark` and `light` themes that is only a background colour. The line is visible without colour. `┃` is not used, as it means that the mouse is on the edge (MD-6).
- **Focus.** The handle looks the same with and without it. The edge shows the focus already, and in place of the text the preview always has it.
- **Smallest width.** A pane of 2 columns or more has the bar. A pane of 1 column has none, and its rows keep the column. Beside the text the pane has at least 18 columns after its edge (20 with it), so the rows have at least 17.

The column gets the background of the theme. The text is not drawn when the preview takes its place, as its styles would show through.

## 4. The handle

`h` is the height of the pane, `n` the number of rows of the page, `top` the first row shown, and `last = n - h`.

| | |
|---|---|
| Shown | If `n > h` and `h > 0` |
| `size` | `round(h * h / n)`, at least 1 and at most `h - 1`; 1 if `h` is 1 |
| `free` | `h - size` |
| `start`, from the top of the bar | `round(min(top, last) / last * free)` |
| Scrolling to a `start` | `top = round(last * min(start, free) / free)`; if `free` is 0, nothing |

- These are the text's rules, with the exact number of rows for its estimate. Only the last one differs: the text turns a fraction into a place in a line, the preview rounds to a row.
- **Ends.** `start = 0` gives row 0, and `start = free` gives `last`, exactly.
- **It stays under the mouse.** After scrolling to a `start`, the handle is drawn at that `start`. This needs rounding; cutting off would sometimes be one row out. [C: every height from 1 to 120, with every length to 1,199 rows and three long ones]
- In a long page one row of the bar is many rows of the page. The keys and the wheel are for small steps.

Example: 39 rows in a pane of 10 give `size` 3, `free` 7 and `last` 29. A click in the sixth row of the bar puts the handle's middle there: `start` 4, `top` 17.

While a new layout is on its way, the handle belongs to the rows on screen.

## 5. Mouse

| Event | Effect |
|---|---|
| Press on the handle | Holds it at that row. **Nothing scrolls** |
| Press elsewhere on the bar | The handle's middle comes to the mouse, as far as it can, and is held |
| Press in the column without a handle | As in the rest of the preview: moves the focus there |
| Drag to another row | The handle follows. Beyond the ends it stops there |
| Drag within the same row | Nothing. The column does not matter while the handle is held |
| Release | Lets go |
| `Moved`, or a press | Lets go first: the release was missed, as over another pane of tmux |
| Wheel | Scrolls what is under the pointer, as today. The handle stays held, and comes back to the mouse at the next drag to another row |
| Wheel over the bar | Scrolls the preview |
| Right-click on the bar | Nothing, as in the rest of the preview |
| A key | Lets go, then does what it does |
| A prompt or menu opens | Lets go |
| The preview is closed or covered, or another tab comes to the front | Lets go |
| New rows, width or height during a drag | The handle stays held. The next drag to another row uses the new numbers, and the held row is at most the handle's last |

No timer is needed: the place of the mouse sets the place of the page, unlike in the tree.

**A press on the handle does scroll today, in the text.** `mouse_on_scroll_bar` calls `move_handle` for every press [V, `app.rs` 1505–1516], which scrolls to the exact place of that row of the bar. With 1,000 lines on 10 rows, a press on the handle at line 51 jumps to line 1 [C]. The preview must not copy this. As the code is shared, the text is put right too.

**State.** `held_row` becomes one field for both bars, so that only one can be held:

```rust
/// The handle of a scroll bar that the mouse holds.
struct HeldBar {
    bar: Bar, // Text or Preview
    document: Id,
    /// Which row of the handle.
    row: u16,
    /// Where the mouse was.
    y: u16,
}
```

| Other hold | Relation |
|---|---|
| `Edge.held` | Stays separate: it belongs to all tabs and moves sideways. `mouse_on_edge` runs first, lets go at any press, and clears the bar's hold when it takes one [V, `preview.rs` 219–250] |
| `dragging` | Stays separate. Any left press ends it [V, `app.rs` 1424]. A selection dragged from the text across the bar goes on, as the bar is not held |
| `selecting` | Stays separate, and is only in dialogs. Any left press ends it |
| A drag in the tree | Comes before all of these [V, `app.rs` 1421] |

A method `App::let_go` ends the holds of the edge and the bars. It takes the place of both calls of `edge.let_go()` [V, `app.rs` 705, 1392]. The text's bar gains this too, and the wheel no longer ends its drag.

## 6. The text, the focus and following

Scrolling by the bar changes only the first row of the preview. The text does not scroll, its cursor stays, and the focus stays where it is, also in the tree or the results. The wheel and the text's own bar do the same today [V, `app.rs` 1532, 1514]. A click on a row still moves the focus.

**When following goes on.** Today, at each draw without the focus in the preview, `Preview::follow` compares the first source line on screen with the line it last scrolled to, and does nothing if they are equal [V, `preview.rs` 59, `draw.rs` 165]. This stays. So, after using the bar:

- The preview stays where it was put while the text does not scroll. Typing and moving the cursor do not matter if the first line on screen stays the same.
- It follows again at the first draw where **the first source line on screen is another one** and the preview does not have the focus. It then jumps to that line's block. Scrolling within one long wrapped line does not count.
- While the preview has the focus, it does not follow. After leaving it, the rule above applies.

**Changed width (MD-8).** Today a layout of another width forgets the line, so a preview without the focus goes back to the text [V, `preview.rs` 292]. A user who scrolls by the bar and then makes the preview wider would lose the place. The same happens after `F9`, moving the edge and `Esc`. The new rule, in `previewed`:

- `Page::scrolled` says that the user has scrolled the preview since the text last moved. The bar, the wheel and the keys set it, and following clears it.
- If it is set, or if the preview has the focus, the preview keeps its place with `same_place`.
- If not, it follows, also when new rows or another height had cut its place off.
- When a change of the area makes the text scroll, to keep the cursor in sight, a preview that was scrolled stays where it is. The user did not scroll the text.

## 7. Keys, performance, layouts

**Keys.** All exist [V, `preview.rs` 303–318]. `F9` goes to the preview, and `Esc` back.

| Mouse | Keys in the preview |
|---|---|
| Drag the handle | `Up`, `Down`, `PageUp`, `PageDown` |
| Drag to an end | `Home`, `End` |
| Click on the bar | `PageUp`, `PageDown` |

**Performance.** The handle needs only the number of rows, which is the length of a list. Dragging asks for no new layout, as neither text nor width changes. Without input nothing runs.

**Layouts.** Both have the same bar and the same rules. In place of the text, the text's bar is not on screen and cannot be used; the preview's is in the same column of the window.

**Not included:** scrolling the text along with the preview; marks for headings or matches on the bar; a setting to hide it; bars in the tree, the results and lists; scrolling sideways; other looks while the mouse is on the handle.

**LLM dialogs.** Their messages got the same bar in a later change (LLM-16). They share `Page`, and differ in three ways:

- They stay at the end while a reply arrives, also while the handle is held there. Held elsewhere, the messages stay where they are, and the handle gets smaller and moves up as the reply grows. The next drag to another row brings it back to the mouse.
- A press on the bar must not begin a selection, so the scroll bars take the mouse before the messages do. A selection that was made stays as it is.
- Every dialog is laid out one column narrower.

## 8. Changes to the code

| Where | Change | Lines, about |
|---|---|---|
| `yoke-tui/src/bar.rs` (new), `lib.rs` | `Extent { above, on, below }` with the two calculations of section 4, and their tests | 50 + 40 of tests |
| `yoke-tui/src/view.rs` | `extent`, `handle` and `move_handle` use it. Same results | −10 |
| `yoke/src/app/preview.rs` | `Page`: a field `bar: Option<Rect>`, `place(area)` which divides a pane into rows and bar, `handle`, `move_handle`. `previewed`: MD-8 | +50 |
| `yoke/src/app/preview.rs` | `mouse_on_edge`: clear the new field instead of `held_row` | 1 |
| `yoke/src/app.rs` | `HeldBar` for `held_row`, `let_go`, and `mouse_on_scroll_bar` for both bars | +45 |
| `yoke/src/draw.rs` | `page.place(area)`, blanks and the handle | +10 |
| `yoke/src/app/tests.rs` | Section 9 | +170 |

- `Places.preview` stays the whole pane with the bar. Otherwise the wheel over the bar would scroll the text. Only `page.area` gets narrower, and `ask_for_preview` takes the width from it already [V, line 259].
- `page.area` and `page.bar` keep old values when the preview is not on screen. The mouse must therefore check `places.preview` first, and `places.handle` for the text's bar.
- `mouse_on_scroll_bar` runs before `mouse_in_panel`, as today, so that a press on the bar does not move the focus.
- `yoke-tui/src/preview.rs`, the thread and the commands do not change. There is no new dependency.

**Existing tests.** In `a_preview_scrolls_with_the_source_and_by_itself`, two rows that must end with `para 59` and `para 0` will end with the handle [V, lines 1488, 1493]. They need `contains`, or the last column cut off. The comment at line 776 of `the_scroll_bar_shows_the_place_and_can_be_dragged` should say that the text's bar is gone. The others should pass [A].

## 9. Tests

| Test | Checks |
|---|---|
| `a_handle_reaches_both_ends_and_stays_where_it_is_put` (`bar.rs`) | Every `start`, for many heights and lengths, also a height of 1 and 0; none if all fits |
| `a_preview_has_a_scroll_bar` | Column, start and size for the example in section 4, at 100 and 60 columns; `│` on screen; no handle for a short page, but the same layout width; panes of 0 to 3 columns do not fail |
| `the_scroll_bar_of_a_preview_can_be_dragged` | Press on the handle scrolls nothing, also in the middle of a long page; drag to both ends, beyond them and out of the column; press beside it; both layouts. Text, cursor and focus unchanged, also with the focus in the tree |
| `dragging_the_bar_of_a_preview_ends_without_a_release_too` | `Moved`, a key, a prompt, `F8`, another tab, a window that gets narrow; the wheel does not let go |
| `the_bars_the_edge_and_a_selection_stay_apart` | After a missed release of each, a press on another moves only that one; a selection goes on across the bar; the wheel over the bar scrolls the preview |
| `a_new_layout_does_not_let_go_of_the_bar` | Change the height and the width during a drag, then drag to the end |
| `a_preview_scrolled_by_its_bar_follows_again_when_the_text_scrolls` | It stays while typing in the same screen, and follows after the text scrolls by a line |
| `a_scrolled_preview_keeps_its_place_when_its_width_changes` (MD-8) | After the bar and after the wheel, without the focus; after `F9`, moving the edge, `Esc`; one that was not scrolled still follows |
| `pressing_the_handle_of_the_text_scrolls_nothing` (EDIT-21) | 1,000 lines, first line 51 |

By hand, as check 19: *Show the preview of a long Markdown file, and drag the handle on its right to both ends, with each theme. The text stays. Scroll the text: the preview follows again. In tmux, release over another pane and move back: the page stays.*

## 10. Changes to the documents

- **README**, Markdown preview, after the paragraph about the edge: "Drag the bar on the right of the preview to scroll it by itself; it follows the text again when the text scrolls."
- **spec-v0.1.md**: MD-7 and MD-8 in section 4.6. EDIT-21 is right as it is. KEY-3 says "scroll" already.
- **checks.md**: rows for MD-7 (check 19) and MD-8, the new test in the row of EDIT-21, and check 19.
- **spec-settings.md**, line 143: the `bar` colour is also that of the scroll bars. This is missing today.

## 11. Decisions

| Question | Decision |
|---|---|
| Should the messages of LLM dialogs get the bar too? | Yes. It was a change of its own, for the reasons in section 7 |
| Should a press on the handle of the *text* stop scrolling it? | Yes, here. It was a mistake in EDIT-21, and the code is shared |
| Should a preview that was scrolled keep its place when its width changes (MD-8)? | Yes. Otherwise the bar and the movable edge work against each other |
| Should using the bar move the focus to the preview? | No, as with the wheel and the text's bar. One can look something up and go on typing |
| Should the text's handle get the `│` too? | Yes. It was a change of its own, as tests that compare whole rows of the text needed changes |
