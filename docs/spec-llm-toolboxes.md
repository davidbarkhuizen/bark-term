# Toolboxes for LLM dialogs

Proposed on 30 December 2026, for v0.1. Not built. Revised on the same day: the tools that exist are a box too. "Today" means the code at `b9b6a4a`.

**[V]** was read in the code. **[T]** was tried on the user's own server. **[A]** is assumed.

## 1. Summary

Today, a model gets every tool that yoke has with each request: three for reading, and `edit_file` if changes are allowed. That does for four. The [assembler tools](spec-llm-assembler-tools.md) would add 15, also to dialogs that have nothing to do with assembler.

A **toolbox** is a named set of tools for one kind of work. There are two ways to use one:

| | When | How |
|---|---|---|
| **Open from the start** | The user knows what the dialog is about | By a setting, for a project or in general, or by a choice before the first question |
| **Offered** | The dialog is free, and its subject may change | The model sees the name of the box and one line about it. It opens the box when it needs it |

Four points shape the design:

1. **Opening a box in the middle must be cheap.** A server keeps what it has read of a dialog, but only up to the first difference. Tools are at the very beginning. So adding one makes a server read the whole dialog again. Section 5 has a way around that, which worked [T].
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
| TOOL-33 | Opening a box in the middle of a dialog does not make a server read the dialog again, where the server allows that |
| TOOL-34 | An open box stays open until the dialog ends, also when the dialog is opened again and the box is still allowed |
| TOOL-35 | The header names the open boxes, and the messages show when a model opened one |
| TOOL-36 | Opening a box gives no permission. Tools ask the user as they would without boxes |

## 3. The boxes

| Name | Line for the model | Tools | Needs |
|---|---|---|---|
| `project` | List, read, search and change the files of the user's project | [The four that exist](spec-llm-first-boxes.md#3-project) | An open project |
| `time` | The current date and time, and sums with dates | [Six](spec-llm-first-boxes.md#4-time) | |
| `web` | Ask an assistant that can search the web | [One](spec-llm-first-boxes.md#5-web) | [yoke-query-proxy](https://github.com/davidbarkhuizen/yoke-query-proxy) |
| `assembler` | Build, run and debug assembler and C programs in a sandbox | The 15 of [section 4](spec-llm-assembler-tools.md#4-the-tools-at-a-glance) there | [debug-sandbox-service](https://github.com/davidbarkhuizen/debug-sandbox-service) |

The first three have [a specification of their own](spec-llm-first-boxes.md). The mechanism is made for more, and another box should need no change to it.

A box is defined in the code. It has a name (small letters, digits and `-`), a line of at most 100 characters, up to 20 tools, and optionally instructions of at most 1,000 characters that the model gets when the box opens, such as "Run what you wrote before you say that it works". Names of tools are unique over all boxes.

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
web = "off"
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
| **Choose LLM Toolboxes** | Shows the boxes, each with its state in this dialog. `Space` changes it, `Enter` takes it. Before the first question, all three states can be chosen. Afterwards, a box can be opened, but an open one cannot be closed |
| **New LLM Dialog With Toolboxes** | A new dialog, beginning with that choice |

Neither has a default key. The choice is for this dialog, and does not change the settings.

`yoke --ask SERVER FOLDER --boxes assembler` opens boxes, and `--offer assembler` offers them, for scripts and [the trial](#8-trying-it-first).

### In the dialog

The header: `tools: ask, edits, [assembler]`. `project` is named only if it is not open: `[no project]`. A box on offer that is not open does not show.

```
   ▸ open_toolbox assembler · 15 tools
```

Unfolded, the row shows exactly what the model got. If tools are set to `ask`, opening is not asked about: the result has nothing of the user's in it.

## 5. What the model gets

### Boxes open from the start

Their tools are in the list of the request. With only `project` open, that is the list of today. The list is fixed at the first question.

### Boxes on offer

One more tool is in the list, if at least one box is on offer:

```json
{"type": "function", "function": {
  "name": "open_toolbox",
  "description": "Open a set of further tools. Look here first when the task needs something that your tools cannot do. The result describes the new tools. You can call them from then on, like the others. Toolboxes:\n- assembler: Build, run and debug assembler and C programs in a sandbox",
  "parameters": {"type": "object",
    "properties": {"name": {"type": "string", "enum": ["assembler"]}},
    "required": ["name"]}}}
```

### Opening

**The definitions come as the result of the call, and the list of tools stays as it was.** So everything before stays the same, and the server has to read only the new part:

```
Opened assembler. You can now call these tools, like the others:
{"type": "function", "function": {"name": "assemble_with_gas", …}}
…
```

**Tried [T]** on 30 December 2026 with `qwen3.6:35b-a3b` on Ollama 0.40.25, without a GPU: a dialog of 2,889 tokens, in which the model opened a box with three short tools.

| | Read by the server | Next call of the model |
|---|---|---|
| Definitions as the result | 5.5 s | `assemble_with_gas`, with all its arguments |
| Tools added to the list | 45.1 s | The same |

The model was asked to write and run a small assembler program, and opened the box without being told to. This was one try each. The difference grows with the dialog: at 20,000 tokens, reading all of it takes about 5 minutes there.

**This relies on two things** that are not promised: that the server passes on a call of a tool that is not in the list, and that the model makes one. Both held here. For DeepSeek, neither was tried [A]. So it is a property of the server in the code: `result`, or `list` for those where it does not work. `list` is correct everywhere, and only slower. DeepSeek reads fast, but what it has to read again costs more than what it has kept.

**If the user opens a box** after the first question, the same text goes with the next question, marked as coming from yoke.

### Rules

- **yoke checks each call itself,** by name and arguments, as today. It does not matter to it how the model learned of the tool.
- A call of a tool in a box that is not open gets `error: open the toolbox assembler first`, if it is on offer, and `error: there is no tool X` otherwise. The second is also the answer if the box is off, so that it is not given away.
- Opening an open box: `assembler is open already`, without the definitions.
- Other calls in the same step as `open_toolbox` are run as usual. A call of one of its new tools in that same step is run too, if it comes after.
- Opening counts as a step ([STEPS](archive/spec-llm-tools.md)). It is made once in a dialog, so this is no burden.
- If the definitions would fill the context over 80%, the box is not opened, and the model gets the usual error.
- If a box needs something that is not there, such as the service, it opens all the same. The tools say what is missing. Otherwise, the list would depend on what happens to run.

## 6. Dialogs that are opened again, and changes of server

- The question's line in the dialog's file gets `"boxes": {"open": ["assembler"], "offer": []}`. Boxes that the model opened follow from its calls, which are kept already [V]. An older yoke ignores the field [A].
- **A box that is off by now** is not open in the dialog any more. Its old calls and results stay, as they are what happened. The model gets the error above if it calls one again.
- **Another server** gets the whole dialog in any case, and reads all of it. Then all open boxes go into the list.
- **An update of yoke** may change a definition. Old results are sent as they were. A call that no longer fits gets an error that says what is missing.

## 7. How it is built

| Where | Change |
|---|---|
| `yoke/src/tools/boxes.rs` (new) | The boxes: name, line, instructions, tools. `open_toolbox`, and the text of its result |
| `yoke/src/tools.rs` | `all(edits)` becomes `offered(&Allowed)`. `Allowed` has edits and boxes, in place of a `bool` that goes through many functions. Finding the tool for a call |
| `yoke/src/llm.rs` | The settings, with projects; `--boxes` and `--offer` |
| `yoke/src/app/dialog.rs`, `dialog/steps.rs` | The boxes of a dialog, fixed at its first question. A box that the user opened goes with the next question |
| `yoke/src/dialogs.rs` | `boxes` in the question's line |
| `yoke/src/app/`, `command.rs` | The list to choose from, and two commands |
| `yoke-llm` | A property of the server: `result` or `list`. Otherwise none, as tools and results are general [V] |

`Allowed` is the same value that the [assembler tools](spec-llm-assembler-tools.md#11-structure) ask for.

**MCP later.** A box could one day hold the tools of an MCP server. Nothing here stands against that, and nothing is made for it.

## 8. Trying it first

With `--ask`, before anything is built in the tab. `time` serves as the box, as it is real and harmless. For a second box, tools that give fixed answers will do.

| | What | Expected |
|---|---|---|
| 1 | 10 tasks that need the box, with `offer` | It is opened in at least 9, before the model gives up or invents a result |
| 2 | 10 that do not need it, such as the [edit tasks](checks.md) | It is opened in at most 1, and the results are as before |
| 3 | The 10 of the first row, with `open` | As right as with `offer`, and with fewer steps |
| 4 | Row 1 at the end of a dialog of 20,000 tokens | It is still opened, and the time to read is that of the definitions |
| 5 | A second made-up box on offer beside it | The right one is chosen |
| 6 | All with both servers. For DeepSeek, `result` first | It is settled which way it needs |

If row 1 fails with the local model, the line for the box and the description are improved first. If that does not help, `open` by project is the recommended way for that model.

## 9. Tests

- **Settings:** each state; projects, with links, folders below and several that fit; unknown names; without tools
- **What is sent:** exactly the same beginning of the request before and after a box was opened, byte for byte (TOOL-33); with `list`, the tools in the list
- **Calls:** a box that is off, on offer, open, opened twice; a new tool in the same step; the context nearly full
- **A box that is off is never named** in anything that is sent
- **The user opens one** before, between and during questions
- **Opened again:** with the box still allowed, off by now, and with another server
- **Permission:** a tool in an open box asks the user as it should
- By hand, in the tab: choosing before the first question, a box that the model opens, and the header

## 10. Order of work

| | What | Done when |
|---|---|---|
| 1 | `Allowed` in place of `edits: bool`. Nothing changes for the user | All tests pass as they are |
| 2 | Boxes, `open_toolbox`, the settings, `--ask`, and [`project` and `time`](spec-llm-first-boxes.md#9-order-of-work) | Section 8 is done |
| 3 | The tab: choice, commands, header, files of dialogs | TOOL-29 to TOOL-36, with both servers |
| 4 | The box `assembler`, with the tools | [Its own specification](spec-llm-assembler-tools.md#14-order-of-work) |

Steps 1 to 3 need no service, and can be done and released before it exists: `project` and `time` are there by then.

## 11. Open questions

The text above assumes the recommendations.

| | Question | Recommendation |
|---|---|---|
| 1 | One box `assembler`, or two: building and running, and debugging? | **One.** Who writes assembler needs both, and a box is opened once. To be split if the trial shows that 15 are too many at once |
| 2 | What for a new user? | **`project` open, `time` on offer, the others off,** as they need programs that a new user does not have. Tools as a whole are off then anyway |
| 3 | Presets by project in the user's `llm.toml`, or in a file in the project? | **In `llm.toml`.** A downloaded project must not decide what a model may do. It cannot be shared with others that way |
| 4 | May the model close a box? | **No.** It would save nothing, as the text has been read already |
| 5 | Should yoke guess the boxes, for example from `.asm` files? | **Not at first.** `offer` does this better, as the model knows the task |
