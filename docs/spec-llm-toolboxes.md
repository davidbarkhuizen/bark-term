# Toolboxes for LLM dialogs

Proposed on 30 December 2026, for v0.1. Steps 1 and 2 of [the order of work](#10-order-of-work) are built, for `--ask` only. Revised on the same day: the tools that exist are a box too, and an independent review changed how a box is opened, what happens when a dialog is opened again, and the order of work. "Today" means the code at `b9b6a4a`.

**[V]** was read in the code or in documentation. **[T]** was tried on the user's own server. **[A]** is assumed.

## 1. Summary

Today, a model gets every tool that yoke has with each request: three for reading, and `edit_file` if changes are allowed. That does for four. The [assembler tools](spec-llm-assembler-tools.md) would add 15, also to dialogs that have nothing to do with assembler.

A **toolbox** is a named set of tools for one kind of work. There are two ways to use one:

| | When | How |
|---|---|---|
| **Open from the start** | The user knows what the dialog is about | By a setting, for a project or in general, or by a choice before the first question |
| **Offered** | The dialog is free, and its subject may change | The model sees the name of the box and one line about it. It opens the box when it needs it |

What a model is told besides its tools is in [the specification of the system prompt](spec-llm-system-prompt.md).

Four points shape the design:

1. **What is known at the start is opened at the start.** A server keeps what it has read of a dialog, but only up to the first difference, and tools are at the very beginning. So opening a box in the middle makes it read the dialog again. Presets avoid that, and a model that opens a box early pays little.
2. **Boxes are for order, not for permission.** What a tool may do is decided as before. But a box that the user has not allowed cannot be opened, and is not mentioned to the model.
3. **A project cannot open boxes by itself.** The settings are the user's. A file in a downloaded project has no say.
4. **All tools are in boxes,** also those for reading and changing files. That box, `project`, is open unless the user changes it, as nearly every dialog needs it.

## 2. Requirements

| ID | Requirement |
|---|---|
| TOOL-29 | Every tool is in one toolbox. A model gets only the tools of open boxes |
| TOOL-30 | Each box is `off`, `offer` or `open`, in general and for single projects. Unless the user changes it, `project` is open, `time` is on offer, and all that need another program are off |
| TOOL-31 | The user can choose the boxes of a dialog before its first question, and open more at any time |
| TOOL-32 | A model sees the name and purpose of each box on offer, and can open one by a call. It never learns of a box that is off |
| TOOL-33 | A box can be open from the first question on, so that a server never has to read a dialog again because of it |
| TOOL-34 | An open box stays open until the dialog ends, also after a question that was stopped or failed, and when the dialog is opened again |
| TOOL-35 | The header names the open boxes, and the messages show when a model opened one |
| TOOL-36 | Opening a box gives no permission. Tools ask the user as they would without boxes |

## 3. The boxes

| Name | Line for the model | Tools | Needs |
|---|---|---|---|
| `project` | List, read, search and change the files of the user's project | [The four that exist](spec-llm-first-boxes.md#3-project) | An open project |
| `time` | The current date and time, and sums with dates | [Six](spec-llm-first-boxes.md#4-time) | |
| `external-llm` | Ask another language model, online. It can search the web itself, and answers in its own words | [One](spec-llm-first-boxes.md#5-external-llm) | [yoke-query-proxy](https://github.com/davidbarkhuizen/yoke-query-proxy) |
| `assembler` | Build, run and debug assembler and C programs in a sandbox | The 15 of [section 4](spec-llm-assembler-tools.md#4-the-tools-at-a-glance) there | [debug-sandbox-service](https://github.com/davidbarkhuizen/debug-sandbox-service) |

The first three have [a specification of their own](spec-llm-first-boxes.md), which also says what two reserved names, `web-search` and `external-agent`, are for. The mechanism is made for more, and another box should need no change to it.

A box is defined in the code. It has a name (small letters, digits and `-`), a line of at most 120 characters, and up to 20 tools. Names of tools are unique over all boxes.

## 4. What the user sees

### Settings

In `llm.toml`:

```toml
[toolboxes]
# off:   the model does not know of it
# offer: the model can open it when it needs it
# open:  open from the first question on
project = "open"
time = "offer"
external-llm = "off"
assembler = "off"

# For single projects. What is not named here is as above.
[[toolboxes.projects]]
folder = "~/code/bootloader"
assembler = "open"
```

- `folder` counts for the project with that folder, and for those below it. If several fit, the longest wins. Links are followed before comparing.
- Boxes have an effect only if `tools` is `ask` or `on`. Otherwise the model has no tools at all.
- An unknown name of a box is an error in the file, as for other settings.
- An older yoke refuses an `llm.toml` with settings that it does not know [V]. The README says so.

**Which to choose.** `open` costs reading time in each dialog, but the model has the tools at once, and cannot overlook them. `offer` costs one line. So: `open` for a project that is about it, `offer` in general.

### Commands

| Command | Does |
|---|---|
| **Choose LLM Toolboxes** | Shows the boxes, each with its state in this dialog. `Space` changes it, `Enter` takes it. An open box cannot be closed once a question was asked. If that makes the server read the dialog again, the list says so. If tools are off: `turn on tools first` |

It has no default key. The choice is for this dialog, and does not change the settings.

`yoke --ask SERVER FOLDER --boxes assembler` opens boxes, and `--offer assembler` offers them, for scripts and [the trial](#8-trying-it-first).

### In the dialog

The header: `tools: ask, edits, [assembler]`. `project` is named only if it is not open: `[no project]`. A box on offer that is not open does not show.

```
   ▸ open_toolbox assembler · 15 tools
```

Unfolded, the row shows what the model got. If tools are set to `ask`, opening is not asked about: the result has nothing of the user's in it.

## 5. What the model gets

**The list of tools has those of all open boxes,** in a fixed order, and `open_toolbox` if a box is on offer that is not open. It is worked out for each request, as today [V]. It changes only when a box is opened, or when the user changes tools, edits, the project or the server.

With only `project` open and nothing on offer, the list is exactly that of today.

```json
{"type": "function", "function": {
  "name": "open_toolbox",
  "description": "Open a set of further tools. Look here first when the task needs something that your tools cannot do. Open what you need as early as you can. Toolboxes:\n- time: The current date and time, and sums with dates\n- assembler: Build, run and debug assembler and C programs in a sandbox",
  "parameters": {"type": "object",
    "properties": {"name": {"type": "string", "enum": ["time", "assembler"]}},
    "required": ["name"]}}}
```

### Opening

The model calls `open_toolbox`. The result is `Opened time. New tools: get_current_date, add_to_date, …`, and the next request has them in its list. An opened box leaves the `enum` and the description.

**What it costs.** The server reads the dialog again, once for each box. Measured on 30 December 2026 [T], with Ollama and no GPU: 45 s for a dialog of 2,900 tokens. At 20,000 tokens it would be about 5 minutes. In a free dialog, a box is mostly opened at the first question, when there is little to read. DeepSeek reads fast, but what it reads again costs more than what it has kept.

**Why not the cheaper way?** The definitions could come as the result of the call, with the list left as it was. That took 5.5 s in place of 45 s [T]. It was the first proposal, and was dropped:

| | |
|---|---|
| Qwen on Ollama | Arguments that are no text arrive as text: `"-3"`, `"True"`, `"[\"2026-03-27\"]"`. With the tool in the list, they arrive as `-3`, `true` and a list [T] |
| Other models on Ollama | Some calls are only recognised if the tool is in the list, by the review's reading of the source |
| DeepSeek | "The model can call a tool only if it is present in the top-level tools array" [V: its documentation] |
| yoke | Definitions would be lost with a question that was stopped or failed, as such questions are not sent again [V] |

It can be added for single models later, if opening in the middle turns out to be common and too slow.

### Rules

- **yoke checks each call itself,** by name and arguments, as today.
- A call of `open_toolbox` when no box was ever on offer gets the error for an unknown tool. A call of a tool in a box on offer that is not open gets `error: open the toolbox time first`. Any other gets the error of today, `no tool named X; available: …`, with the tools of open boxes only. So a box that is off is not given away.
- `open_toolbox` for an open box: `time is open already`, and the names of its tools.
- **Other calls in the same step** run as usual. A call of a new tool in the step that opens its box runs too, if it comes after.
- **Results that are refused or do not fit:** today, all results of a step are then replaced by an error [V]. That of `open_toolbox` is not, as it has nothing of the user's and is short.
- Opening counts as a step, and happens once for a box.
- **Boxes are offered without a look at what they need.** If a service does not run, its tools say so. Otherwise the list would change with it.

## 6. Dialogs that are opened again, and changes of server

- The question's line in the dialog's file gets `"boxes": {"open": ["assembler"], "offer": ["time"]}`: what was so when it was asked, as for tools and edits [V]. Boxes that the model opened are added from its calls, also from questions that failed. An older yoke ignores the field [V].
- **The dialog's own line wins over the settings,** as it does today for tools and edits [V]. So a box that was opened for one dialog is still open there, though it is off in the settings.
- A box that yoke does not have any more is left out. Its old calls and results stay.
- **A project that is opened or closed in the middle** adds or removes the box `project`, as its tools come and go today.
- **Another server** gets the same boxes.

## 7. How it is built

| Where | Change |
|---|---|
| `yoke/src/tools/boxes.rs` (new) | The boxes: name, line, instructions, tools. `open_toolbox`, and the text of its result |
| `yoke/src/tools.rs` | `all(edits)` becomes `offered(&Allowed)`. `Allowed` has edits and boxes, in place of a `bool` that goes through many functions [V]. Finding the tool for a call. What a row says about a call, for tools without a path or pattern |
| `yoke/src/llm.rs` | The settings, with projects; `--boxes` and `--offer` |
| `yoke/src/app/dialog.rs`, `dialog/steps.rs` | The boxes of a dialog. Tools without a project: today, several places assume one [V] |
| `yoke/src/dialogs.rs` | `boxes` in the question's line |
| `yoke/src/app/`, `command.rs` | The list to choose from, and its command |
| `yoke-llm` | `Tool::description` becomes a `String`, as that of `open_toolbox` depends on the boxes |

`Allowed` is the same value that the [assembler tools](spec-llm-assembler-tools.md#11-structure) ask for.

**MCP later.** A box could one day hold the tools of an MCP server. Nothing here stands against that, and nothing is made for it.

## 8. Trying it first

With `--ask`, before anything is built in the tab. `time` serves as the box, as it is real and harmless. For a second box, tools that give fixed answers will do.

| | What | Expected |
|---|---|---|
| 1 | 10 tasks that need the box, with `offer` | It is opened in at least 9, before the model gives up or invents a result |
| 2 | 10 that do not need it, such as the [edit tasks](checks.md) | It is opened in at most 1, and the results are as before |
| 3 | The 10 of the first row, with `open` | As right as with `offer`, and with fewer steps |
| 4 | Row 1 at the end of a dialog of 10,000 tokens | It is still opened. The time for it is recorded |
| 5 | A second made-up box on offer beside it | The right one is chosen |
| 6 | All with both servers | |
| 7 | Tools with a number, a true or false and a list | Arguments arrive with their types |

**Measured** on 30 December 2026, once each, with `qwen3.6:35b-a3b-nodraft` on Ollama without a GPU [T]:

| | Right | |
|---|---|---|
| 10 questions about dates, `time` on offer | 10 | Opened in 9; the tenth needed no tool |
| The same, `time` open from the start | 6 | It made up the date or time in some, with the tool for it in its list |
| The same, without the box | 3 | |
| The 20 edit tasks, `time` on offer | 20 | 18 at the first try, as before. Opened in 1 |

So `offer` does well here, and `open` alone is no guarantee that a tool is used. The descriptions in `time` say since then that the model cannot know the date by itself. That is not measured yet, and neither are rows 4 to 7.

If row 1 fails with the local model, the line for the box and the description are improved first. If that does not help, `open` by project is the recommended way for that model.

## 9. Tests

- **Settings:** each state; projects, with links, folders below and several that fit; unknown names; without tools
- **What is sent:** with only `project` open and nothing on offer, the same as before there were boxes, byte for byte; the same list in each request while nothing is opened (TOOL-33)
- **Calls:** a box that is off, on offer, open, opened twice; a new tool in the same step; the context nearly full, and refusing, each with `open_toolbox` in the same step
- **A box that is off is never named** in what is sent in a new dialog
- **Stopped and failed questions** in which a box was opened: it is open at the next one
- **The user opens one** before, between and during questions
- **Opened again:** with the box off in the settings by now, gone from yoke, and with another server
- **Permission:** a tool in an open box asks the user as it should
- By hand, in the tab: choosing before the first question, a box that the model opens, and the header

## 10. Order of work

For this and [the first boxes](spec-llm-first-boxes.md) together:

| | What | Done when |
|---|---|---|
| 1 | `Allowed` in place of `edits: bool`. Nothing changes for the user | All tests pass as they are |
| 2 | Boxes, `open_toolbox`, `project` and `time`, with `--ask` only. No settings yet, so that none is accepted without an effect | Section 8 is done with the local model, and the 20 edit tasks are as before |
| 3 | The settings and the tab: choice, header, files of dialogs, tools without a project | TOOL-29 to TOOL-40, with both servers. **First release** |
| 4 | `external-llm` | TOOL-41 to TOOL-44 |
| 5 | `assembler`, when its service exists | [Its own specification](spec-llm-assembler-tools.md#14-order-of-work) |

Steps 1 and 2 can be merged at any time, as they change nothing in the tab.

## 11. Open questions

The text above assumes the recommendations.

| | Question | Recommendation |
|---|---|---|
| 1 | One box `assembler`, or two: building and running, and debugging? | **One.** Who writes assembler needs both, and a box is opened once. To be split if the trial shows that 15 are too many at once |
| 2 | What for a new user? | **`project` open, `time` on offer, the others off,** as they need programs that a new user does not have. Tools as a whole are off then anyway |
| 3 | Presets by project in the user's `llm.toml`, or in a file in the project? | **In `llm.toml`.** A downloaded project must not decide what a model may do. It cannot be shared with others that way |
| 4 | May the model close a box? | **No.** The server would have to read everything again |
| 5 | Should yoke guess the boxes, for example from `.asm` files? | **Not at first.** `offer` does this better, as the model knows the task |
