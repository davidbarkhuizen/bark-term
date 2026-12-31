# Who approves what a model does

Decided by the owner on 30 December 2026, for v0.2. Built, except for the classifier. "Today" means the code at `0caf12b`.

## 1. Summary

Three questions stand between a model and what it wants to do: may this be sent, may this go to a third party, may these files be changed. Each is decided in a place of its own, by rules of its own. From now on, **one place decides all of them**, in one of three ways:

| | Way | What it does | When |
|---|---|---|---|
| 1 | **Yolo** | Allows everything, without a question | First |
| 2 | **Classifier** | Something that the user configures looks at each action, and allows it, refuses it or asks the user | Later. Only its place is made now |
| 3 | **Settings** | `tools`, `edits` and `toolboxes`, as today | Now |

Yolo is one end: no questions. Settings are the other: hard rules. The classifier is between them, with a judgement on each action. What tools can reach at all is a separate matter, and is the same in all three.

The first that is turned on decides. Unless the user changes something, that is the third, and nothing is different from today.

## 2. Requirements

| ID | Requirement |
|---|---|
| APPR-1 | Every action of a model that can need approval is decided in one place. A new tool cannot get around it |
| APPR-2 | The decision is to allow, to refuse, or to ask the user |
| APPR-3 | Yolo mode is turned on and off with one command, for all dialogs. While it is on, no action of a model waits for the user |
| APPR-4 | While yolo mode is on, every dialog says so, where it cannot be missed |
| APPR-5 | Yolo mode takes away questions, not limits: what tools cannot reach today, they cannot reach then |
| APPR-6 | Each action says in the dialog, and in its file, who allowed it |
| APPR-7 | With yolo mode off and no classifier, everything is as before |

APPR-3 changes TOOL-3, TOOL-12, TOOL-41, TOOL-46 and TOOL-53, which say that the user always agrees first. They get "unless yolo mode is on". It also changes TOOL-13, which says that a change is left unsaved, and gets "unless yolo mode is on, which saves it". Later, `edit_file` [saves whenever the user has agreed](spec-llm-create-file.md#2-requirements), and TOOL-56 takes the place of that. TOOL-47 puts the tab of a new file in front, and gets "unless yolo mode is on".

## 3. What is decided

| Action | By the settings, today |
|---|---|
| Send what a tool found to the model's server | `tools`: `ask` asks, `on` allows |
| Send a question to a third party | Always asks |
| Change files | Always asks, if `edits` allows changes at all |
| [Create and replace files](spec-llm-create-file.md) | As for changing |
| Run programs, [if that is built](../spec-llm-assembler-tools.md) | Not part of this. Whether yolo mode covers it is decided then, and until then it does not |

What has nothing of the user's in it, such as the time, is not decided, as today.

**Not included:** questions about what the *user* does, such as deleting a file or closing a tab with unsaved text. No model is involved in them.

## 4. Yolo mode

**Turn Yolo Mode On or Off** in the palette. It has no default key.

- **It is global:** for every dialog in this yoke, also those opened later. It lasts until it is turned off or yoke ends. To have it always, `approval = "yolo"` in `llm.toml`.
- **It opens everything.** Tools and changes are on, also where the settings say `off`. Toolboxes that are `off` are on offer, but not those of [tool servers](../spec-tool-servers.md) (TOOL-78).
- **A question that waits is answered** with yes when it is turned on. After it is turned off, the next action is asked about again.
- **Changes are saved at once.** Otherwise the user would still have to act before anything else sees them. Each stays one step for `Ctrl+Z`. A file in which the user has unsaved text of their own is changed but not saved, as that text is theirs to save.
- **New files are created at once** too, with the folders that they need. Their tabs open behind the one in front, and the cursor stays where it is: the user may be typing, and has not asked for the file. All rules for [where a file can be created](spec-llm-create-file.md#4-where-a-file-can-be-created) hold.
- **[Replacing a whole file](spec-llm-create-file.md#9-replacing-a-whole-file)** follows the rule for changes: saved at once, except where the user has unsaved text.
- **The model is told what happened:** that the file is saved, or that it is not saved yet. If saving fails, nothing of the step is made, and the model and the user are told why.
- **The header says `YOLO`,** in the colour for warnings, in every dialog.

**What stays**

- Tools reach only the workspace, never what Git ignores, nor `.git`, `.gitignore` or yoke's own files
- `create_file` never replaces what exists, `replace_file` only what the model has read in full, and a change that does not fit exactly fails
- At most 20 steps for a question, and `Esc` stops at once
- Each action is shown in the dialog, with all of its text

**What the user takes on.** A file that the model reads can mislead it. Without questions, it can then send text from the workspace to brave.ai, or change a build script that runs later, and nobody has looked. Git's rules are then the only protection for secrets, and only for files that Git ignores. In a workspace without Git, nothing is ignored, and nothing brings back an earlier text once the tab is closed. **A Git repository as the workspace is recommended,** with everything committed before the mode is turned on. yoke says this once, when the mode is turned on, in one line and without asking.

## 5. The classifier

Only its place is made now, so that it can be added without changing anything around it. It has [a specification of its own](spec-llm-classifier.md). What is known:

- It gets the action as yoke knows it: its kind, the paths, the whole text, and where that goes. It does not get the model's reasons, as these could be meant to persuade it.
- It answers allow, refuse or ask, with a reason that the user can see.
- It takes time, so a decision can arrive later, and `Esc` stops it.
- **If it fails or takes too long, the user is asked.**
- It can be a program, or a model. If that is on a server elsewhere, it sees everything that it decides about, so a local one is the better default.

## 6. Structure

A new file, `yoke/src/approval.rs`:

```rust
pub enum Request<'a> {
    Send { results: &'a [Outcome], to: &'a Server },
    AskOutside { question: &'a str, to: &'a str },
    Change { changes: &'a [Change] },
}

pub enum Decision { Allow, Refuse(String), Ask }

pub enum Policy { Yolo, Settings }      // later: Classifier(…)
```

Today, three places in `app/dialog/steps.rs` begin to wait for the user by themselves: `tools_ran`, `ask_outside` and `ask_for_changes`. Each asks the policy in place of that, and waits only for `Ask`. What happens after an answer stays the same code, whoever gave it.

In the dialog's file, each decision is kept as `"by": "user"`, `"settings"` or `"yolo"`. In the dialog, the row of a call says `[yolo]`; without that, the user or the settings allowed it, as before.

`--ask` is not a dialog, and has no yolo mode: it asks before a question goes to a third party, and keeps changes in memory.

## 7. Tests

- With the settings: all tests of today, unchanged
- Yolo, for each action: no question, the right result, and `by` in the file
- Turning it on while each question waits, and off in the middle of a step
- `tools`, `edits` and toolboxes that are `off`
- What Git ignores, `.gitignore`, `.git` and paths outside the workspace are refused in yolo mode too
- A new file while the user is typing: the tab in front and the cursor stay
- Saving: a file that is not open, one that is open, one with unsaved text of the user, and one that cannot be saved. Each time, what the model is told
- The header, also in a narrow window

## 8. Order of work

After the [change to *workspace*](spec-workspace.md).

| PR | What | Done when |
|---|---|---|
| 1 | `approval.rs`, with the settings as the only way | APPR-1, APPR-2 and APPR-7. The user sees no difference |
| 2 | Yolo mode | APPR-3 to APPR-6 |

Then `create_file` and `replace_file`, which use it from the beginning.

## 9. Decisions

All decided by the owner on 30 December 2026.

| | Question | Decision |
|---|---|---|
| 1 | Are changes and new files saved at once in yolo mode? | **Yes,** if they are in the workspace and the limits in section 4 allow them, except in files with unsaved text of the user |
| 2 | Does it also turn on what the settings have `off`? | **Yes.** When it is turned off, the settings apply again |
| 3 | Does it also cover questions to a third party? | **Yes.** Yolo means no questions. It is the largest risk of the three, as what was sent cannot be taken back |
| 4 | Does it last after yoke is closed? | **No,** unless `llm.toml` says so |
| 5 | Do Git's rules still hold? | **Yes,** and so do the other limits: `.git`, `.gitignore`, and `create_file` never replacing a file that exists |
