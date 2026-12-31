# The user's text and the use of the context in LLM dialogs

Proposed on 31 December 2026, and changed on the same day: **the owner dropped the bar.** A percentage in the top row takes its place. **Built on the same day:** the mark, the percentage, both bug fixes, and the size from Ollama. "Today" means the code at `438df33` (0.2.5), except for the lines in section 4, which are from `b9b678e` (0.2.4).

**Overtaken in 0.4.1:** the mark is only in the message box, no longer in the messages. See [its specification](spec-llm-mark-only-in-box.md).

**[O]** was asked for or decided by the owner. **[V]** was read in the code. **[T]** was tried with a throwaway prototype and the existing tests. **[S]** is from [a source](#10-sources). **[A]** is assumed. Everything else is a proposal. The decisions are in [section 9](#9-decisions-for-the-owner).

## 1. Summary

The first request [O]: *"the dialog panel should have a prefix of '> ' preceding the users text, and I would like a horizontal bar graph above with a percentage indicator showing how much of the available context has been used up to that point"*.

The change [O]: *"drop the bar, just add a percentage to the top info string, after the server (e.g. Deepseek) but before the first parenthesis"*.

```
 DeepSeek 37% (remote, tools: ask)  replying 0:07  deepseek-flash  think: high
You
> Why does this lock?

deepseek-flash
The second `lock()` waits for the first.
──────────────────────────────────────────────────────────────────────────────
> And if I drop it first?
```

- **The percentage stands right after the server,** before the first parenthesis. It stays there while a reply arrives, when the top row shows no use of the context today.
- **`> ` stands before the user's text,** in the message box and in the messages. It is drawn, and never copied, exported or sent.
- **The rest of the top row stays as it is,** also `12k of 32k` and `(nearly full)`.

No new setting, key, command or dependency, and no change to the dialog's file.

## 2. What there is today [V]

| | |
|---|---|
| **The top row** | `Dialog::header`, `app/dialog.rs:139`. The server, the marks in parentheses, `[not kept]`, then what is happening or how much of the context is used, then the model and thinking. A narrow window cuts off the end |
| **The use of the context** | `12k of 32k`, or `12k tokens` if the size is unknown, and `(nearly full)` from 80%. **Hidden while a reply arrives,** as what is happening takes its place |
| **Used** | Tokens read plus written, of the last request that has a count (`Dialog::usage`, `app/dialog.rs:551`; `tools::used`) |
| **Where counts come from** | Both servers send them only at the end of a request (`wire.rs:203-214`) |
| **The size** | `num-ctx`, or else what the server says of the model (`llm.rs:310`, `wire.rs:265`, `290`). Unknown until that answer is there, after a change of model until the next answer, and if the server does not say |
| **The user's messages** | A bold `You`, then the question as it is, then a row for each attachment (`app/dialog.rs:345-349`) |

**With Ollama, the size is often unknown.** The owner's server does not give it when it describes the model, only the most that the model could have [V, asked on 31 December 2026]. So without `num-ctx` there is no percentage. The owner has set `num-ctx`. Decision 2 is about everybody else.

## 3. Requirements

| ID | Requirement |
|---|---|
| LLM-35 | `> ` stands before the user's text in a dialog, in the message box and in the messages |
| LLM-36 | It is not part of the text: it is not selected, copied, exported, kept or sent, and the cursor cannot go there |
| LLM-37 | The top row says right after the server which share of the context the last request and its reply used, in per cent, also while the next reply arrives |
| LLM-38 | Nothing is guessed. Without a count or a known size there is no percentage |
| LLM-39 | The percentage never says 0%, nor 100% if there is room |

LLM-40 is now about the second bug of section 6. LLM-6 stays as it is.

## 4. The mark

- **`> ` in the first row of each message,** in the `dim` style. Further rows, wrapped or not, begin two columns in. A `>` in each row would look like a quote.
- **`You` stays.** It pairs with the model's name, and it is what separates messages.
- **Attachments, tool rows and replies** stay where they are.
- **An empty box** shows `> ` with the cursor after it.
- **A long text in the box** that has scrolled shows no `>`, as its first row is not on screen.
- **Narrow windows.** If the text has fewer than 12 columns without the scroll bar, there is no mark and no margin. That is the rule for quotes today (`has_room`, `preview.rs:302`) [V].

### In the messages

A new `Show::Question` in `yoke-tui/src/dialog.rs` lays the question out two columns narrower, and puts a *drawn* piece before each row. Quotes work like this already (`preview.rs:273-281`) [V].

| What depends on it | Effect |
|---|---|
| Selecting and copying | Drawn pieces are left out (`preview/select.rs:50`) [V]. Select All and `Ctrl+C` gave the question without marks, and wrapped lines whole [T] |
| Mouse | A click on the mark goes to the first character (`select.rs:72-86`) [V] |
| An empty line in a question | The cursor, and the mark of a selection, are in the first column, as in quotes today. Accepted |
| Keeping the place in another width (LLM-17) | Counts source lines, which stay the same [V] |
| Copy All, Copy Reply, exports | Made from the dialog, not from the screen (`app/messages.rs:243`) [V]. The `> ` in the Markdown export is a Markdown quote, and has nothing to do with this |
| The terminal's own selection, with `Shift` | Copies what is on screen, with the mark. yoke cannot change that |

### In the box

`View::message()` gets a margin of two columns. `View` has one already for line numbers, and drawing, the cursor and the mouse all start from `text.x` after it (`view.rs:104-113`, `404`, `528`, `550`) [V].

- **The margin must count in two places,** `follow` and `rows_needed` (`view.rs:81`). Otherwise the box gets too few rows for its text.
- The mark is drawn where a row starts at character 0.
- Copying, attaching, undo and sending use the text itself, so nothing changes there.
- Wide characters, and a combining mark at the start, stay whole: the mark is drawn by itself [T].

## 5. The percentage

It comes after the name of the server and a space. The parentheses follow, or whatever is next if there are none:

```
 DeepSeek 37% (remote, tools: ask)  380k of 1M  deepseek-flash  think: high
 DeepSeek 37% (remote, tools: ask)  waiting for the server: again in 0:24  14 of 50 steps  …
 Ollama at localhost:11434 37%  12k of 32k  small  think: off
 Ollama at localhost:11434 82% (tools: on)  27k of 32k (nearly full)  small  think: off
```

Before the first reply, and with an unknown size, the row is as today:

```
 DeepSeek (remote)  deepseek-flash  think: high
 Ollama at localhost:11434 (tools: ask)  12k tokens  small  think: off
```

It has the style of the row, without a colour of its own. As it stands near the beginning, a narrow window cuts it off late.

**Rounding.** `used` and `size` are in tokens. It is rounded down, as `words::tokens` does.

| `used` | Shown |
|---|---|
| No count yet, or no size, or a size of 0 | Nothing |
| Under 1% | `<1%` |
| Up to `size`, and above | `used * 100 / size`, such as `37%` or `125%` |
| Above 999% | `>999%` |

Over 100% is possible after a change to a model with a smaller context, or of `num-ctx`.

**`(nearly full)`** is still decided by `tools::room`, the limit that also stops the tools. It is a little under 80% for some sizes, so `79%` can stand beside it.

## 6. What counts as used

**Tokens read plus written of the last request that has a count,** as today. The reply is part of the next request, so it counts.

| Case | Shown |
|---|---|
| Nothing has been answered yet | No percentage |
| A reply arrives, or yoke waits for the server | The last known use. No server counts before the end of a request, and an estimate would jump when the count comes |
| Tool steps | Moves after each step. Each request has all before it, so only the last one counts, and not the sum. The row `2 requests, 5k tokens read` below a reply is a sum, and stays |
| Thinking | Counts, as yoke sends it again. A server may leave old thinking out; the next count shows that, and the percentage goes down |
| Stopped or failed | As its last tool step left it, or as before |
| Text in the box, and what is attached | Not counted, as yoke has no tokenizer |
| Another model or server | The old count against the new size, until the next reply. No percentage until the server has described the model |
| Opened again | The last count in the file, against the size today |

**Two bugs belong to this.** They would make the percentage wrong or misleading:

1. **A missing count is read as 0** (`wire.rs:155`) [V], so a full dialog could say `<1%`. A request that was answered always reads something, so `read == 0` is to mean unknown. Going back from the last exchange, the first that has a count or a whole reply decides. If it has a reply but no count, there is no percentage, rather than an older one.
2. **Without tools, yoke does not forbid Ollama to drop the oldest messages:** `truncate: false` is only sent with tools (`wire.rs:78-82`) [V]. The count is then of what was left, so an overflowing dialog could stay just below 100%. It should be sent always. Such a request then fails with the server's reason, and the user begins a new dialog, where today the model silently forgets the beginning.

## 7. Changes to the code

| Where | Change | Lines, about |
|---|---|---|
| `yoke/src/words.rs` | `share(used, size)`: the text of the percentage, with its test | 12 + 20 of tests |
| `yoke/src/app/dialog.rs` | The percentage in `header`; `usage` by section 6; `Show::Question` | 15 |
| `yoke-llm/src/wire.rs` | `truncate: false` always | 3 |
| `yoke-tui/src/dialog.rs`, `preview.rs` | `Show::Question`, with the drawn margin | 25 |
| `yoke-tui/src/view.rs` | The margin of `View::message()` | 15 |

**Existing tests.** The figures in the top row stay, so all that wait for `7 tokens` go on working. With both marks, two tests failed [T]: `the_mouse_selects_in_the_messages`, whose columns move by two, and `steps_are_shown_folded_and_sent_again`, which expects the row `one`.

**New tests.**

| Test | Checks |
|---|---|
| `the_percentage_is_never_too_good` | LLM-39: 1 token, just under 1%, 80%, just under 100%, 100%, over, over 999%, a size of 0, and very large numbers |
| `the_share_of_the_context_is_after_the_server` | LLM-37: with and without parentheses, while a reply arrives, while yoke waits, after a tool step, after a stopped reply, opened again |
| `without_a_size_or_a_count_there_is_no_percentage` | LLM-38: a new dialog; no size; a reply without a count after one with it |
| `the_users_text_has_a_mark` | LLM-35: box and messages; several lines, wrapping, a first line that is empty, wide and combining characters; 11, 12 and 13 columns |
| `the_mark_is_never_copied` | LLM-36: mouse, keyboard, Select All, Copy All, both exports, the body sent and the file |
| `the_box_grows_with_its_text` | A text that fits in one row without the margin and needs two with it; a click on the mark and on the first character |

## 8. Order of work

1. The percentage, and the two bugs of section 6.
2. The mark in the messages.
3. The mark in the box.
4. The size from Ollama, if decision 2 is yes. It is a change of its own.
5. The documents:

| Document | Change |
|---|---|
| `README.md`, line 262 | The percentage after the server, and that Ollama may need `num-ctx` for it |
| `docs/spec.md` | LLM-35 to LLM-39 |
| `docs/checks.md` | Rows for LLM-35 to LLM-39 |
| `docs/spec-voice-input.md`, section 3 | Its picture of the top row |
| `docs/archive/` | This document, once it is built |

**Not included:** a bar in any form; an estimate for the text in the box; making old messages shorter when the context is full; the use in exports or in `yoke --ask`.

## 9. Decisions for the owner

**All decided [O]:** `> ` in the box and in sent messages, and the size is asked for from Ollama. Both bugs of section 6 are fixed.

**Decided [O]:** no bar; a percentage in the top row, after the server and before the first parenthesis.

| | Question | Recommended |
|---|---|---|
| 1 | Should sent messages have `> ` too, or only the box? | **Both.** It is the same text before and after `Enter`, so it looks the same. Only the box would be step 3 without step 2 |
| 2 | Should yoke also ask Ollama for the size that a loaded model has? | **Yes, as a change of its own.** Without it or `num-ctx`, there is no percentage with Ollama |

**On decision 2.** `/api/ps` lists the loaded models with their `context_length` [S2]. yoke asks for that list already while it waits for a reply, but reads only the names (`wire.rs:298`) [V]. It would be asked after a reply, as the model is loaded then. `num-ctx` stays first. **It has a second effect:** the limit for tools (TOOL-8) then works without `num-ctx` too. With a context of 4,096 tokens, one long result would no longer be sent. Whether the owner's server answers with that field was not tried, as no model was loaded.

## 10. Sources

Seen as the results of a search on 31 December 2026; the pages themselves were not opened.

- **[S1]** [Ollama: context length](https://docs.ollama.com/context-length). The usual size depends on the memory of the graphics card.
- **[S2]** [Ollama: running models](https://docs.ollama.com/api/ps). `context_length` for each loaded model.
