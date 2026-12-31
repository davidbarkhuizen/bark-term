# The mark before the user's text only in the message box

Ordered by the owner on 31 December 2026, and built on the same day. "Today" means the code at `5bbdd13` (0.4.0).

**[O]** was ordered by the owner. **[V]** was read in the code. Nothing was run. Everything else is a proposal.

## 1. Summary

The order [O]: *"removing the > from the conversation log in the llm-dialog, we only want it in the active dialog sub-panel in the bottom, not in the record/log"*.

```
You
Why does this lock?

deepseek-flash
The second `lock()` waits for the first.
──────────────────────────────────────────────────────────────────────────────
> And if I drop it first?
```

The message box keeps its mark. In the messages, the user's text begins in the first column, as it did before 0.2.6. This replaces decision 1 of [the older specification](spec-llm-context-share.md), which had the mark in both. No setting, key, command or dependency is new, and the dialog's file stays as it is.

## 2. The code

| Where | Today [V] | Change |
|---|---|---|
| **Messages** | `Dialog::parts` makes a `Show::Question` (`yoke/src/app/dialog.rs:353`). `question` lays it out two columns narrower, with a drawn `> ` or two spaces before each row (`yoke-tui/src/dialog.rs:112`, `127-139`) | `Show::Plain` in line 353, as before 0.2.6. That alone takes the mark away |
| **Box** | `View::message()` sets `mark` (`yoke-tui/src/view.rs:76`), `gutter` keeps two columns (`98`), and the mark is drawn where the text starts (`485`) | None |

**No longer needed, and to be removed,** all in `yoke-tui/src`:

- `Show::Question` and `question()` in `dialog.rs`.
- `plain_within()` there (`167`). Only `question` needed another width, so it becomes part of `plain` again.
- `pub(crate)` of `drawn` (`preview.rs:234`), which is then only used in that file. `has_room` keeps it, as the box uses it.
- `MARK` in `lib.rs:27` moves to `view.rs`, its only user.

`Show::Plain` stays in any case: proposed changes use it (`app/dialog.rs:581-628`).

## 3. What changes in the messages [V]

| | Today | Afterwards |
|---|---|---|
| Width | Two columns less than the messages | All of it. A long question can take fewer rows, and can wrap elsewhere than in the box |
| Wrapped and further lines | Begin in the third column | Begin in the first |
| Narrow windows | No mark and no margin under 12 columns | No special case |
| Empty lines | Two drawn spaces. The cursor is in the first column, out of line with the text | An empty row. The cursor is in line |
| Code blocks, and a `>` that the user typed | Shown as typed, after the margin | Shown as typed |
| Mouse | A click on the mark goes to the first character | The first character is in the first column |
| Selecting and copying | The mark is left out (`preview/select.rs:50`) | The same text. There is nothing to leave out |
| The terminal's own selection, with `Shift` | Takes the mark and the margin along | Takes the text only |
| Links, and rows that fold | None in a question. Others have their own rows | The same. They can stand higher if a question takes fewer rows |
| Search | `Ctrl+F` searches the box, not the messages (`app/find.rs:132`, `149`) | The same |
| Scrolling, and the place in another width (LLM-17) | Counted in lines of the source (`preview.rs:134`) | The same |
| Attachments, and the row of a note | Begin in the first column | The same, now in line with the question |

**Every state looks the same.** All messages come from `Dialog::parts`, whether they wait, arrive, are stopped or interrupted, or were opened again. The mark is not in the file. So old dialogs lose it too.

**A stopped or failed question** without finished steps comes back to the box, if that is empty (`app/dialog.rs:1001-1008`). It then has the mark there, and none in the messages.

## 4. Telling the user's text from the model's [V]

A bold `You` stands above the user's text, and the bold name of the model above the reply. There is an empty row before each, except at the very top (`yoke-tui/src/dialog.rs:100-110`). Both texts have the same basic colour. Only the reply is laid out as Markdown.

That is enough, and it was so until 0.2.5. One limit comes back with it: a reply can itself have a bold line `You`, and the text below then looks like a question. The dim mark was a small hint against that. Nothing new is proposed.

## 5. What does not change [V]

- **Copy All and exports** are made from the dialog, not from the screen (`app/messages.rs:243-249`). The `> ` in the Markdown export is a Markdown quote (`export.rs:139`) and stays.
- **What is sent and kept** is the question itself (`dialogs.rs:265`, `289`).
- **In the box:** the cursor, the mouse, wrapping, height, copying and undo.

## 6. Wording

**`docs/spec.md`.** LLM-36 to LLM-40 stay as they are.

| ID | Requirement |
|---|---|
| LLM-35 | `> ` stands before the user's text in the message box of a dialog, and not in the messages |

**`docs/checks.md`.** The other rows stay.

| Requirement | Tests | |
|---|---|---|
| LLM-35 | `the_users_text_has_a_mark`, `the_messages_have_no_mark`, `a_message_is_beside_its_mark` | |
| LLM-36 | `the_mark_is_never_copied`, `a_message_is_beside_its_mark` | |

**`README.md`** names the mark only in the list of releases (line 57), where 0.2.6 "marks what you wrote". That was so, and stays. After the sentence on 0.4.0 comes: "0.4.1 marks what you write only in the box at the bottom, and no longer in the messages."

**`docs/archive/spec-llm-context-share.md`** gets one line below its first paragraph: "**Overtaken in 0.4.1:** the mark is only in the message box, no longer in the messages. See [its specification](spec-llm-mark-only-in-box.md)." This document goes to the archive once it is built, with a row in `docs/archive/README.md`.

## 7. Tests

| Existing test | Change |
|---|---|
| `the_users_text_has_a_mark` (`app/tests/dialog.rs:625`) | Keeps its first half, about the box. **Fails if the mark is missing there.** The half after `Enter` goes to the new test |
| `steps_are_shown_folded_and_sent_again` (`:877`) | Expects `one` in place of `> one`. This is a dialog that is opened again |
| `the_mouse_selects_in_the_messages` (`app/tests/dialog/messages.rs:48-51`) | Columns 5, 3, 3, 4 become 3, 1, 1, 2 |
| `the_mark_is_never_copied` (`:95-96`) | Waits for `more` without the two spaces, and its comment goes. The rest stays |
| `a_question_is_beside_its_mark` (`yoke-tui/src/dialog.rs:294`) | Goes, with `question()` |
| `a_message_is_beside_its_mark` (`yoke-tui/src/view/tests.rs:154`) | None. It also fails if the box has no mark |

**New: `the_messages_have_no_mark`,** in `app/tests/dialog/messages.rs`. **It fails if the mark or its margin is in the messages.** It sends a question with a wrapped line, an empty line and wide characters. Each row must begin in the first column, while yoke waits and after the reply. Then it stops a second question: the messages have it without the mark, and the box has it with the mark.

Plain text in all widths, with tabs and copying, is covered by `tabs_look_like_spaces_and_are_copied_as_tabs`.

## 8. Release

**0.4.1.** It corrects how something looks, and adds no function and breaks nothing, so it is a patch by semver.

## 9. Decisions for the owner

None. The order settles it.
