# The approval classifier: wiring, with a stand-in

Proposed and built on 31 December 2026. A real classifier is not built. "Today" means the code at `91cc85a`.

**[V]** was read in the code. **[A]** is assumed.

## 1. Summary

[Approval](spec-llm-approval.md) has a place for a classifier: something that looks at each action of a model, and allows it, refuses it, or asks the user. This document puts the wiring in that place, and **a stand-in** where the classifier will be. The stand-in looks at nothing. It always gives the one answer that the user has set.

**Why no real one yet:** it would be a model, and would have to run locally, as it sees everything that it decides about. Each decision would then wait for a slow machine, several times for each question. That needs a fast local model first (decided by the owner).

| Approval | Who answers when the settings say *ask* |
|---|---|
| `settings`, as today | The user |
| `classifier`, new | The classifier. If it says *ask*, the user |
| `yolo`, as today | Nobody. Everything is allowed, also what the settings have `off` |

**The settings stay in charge.** The classifier is asked only where the settings would ask the user. What is `off` stays off, and what is `on` goes through without it. So a stand-in that answers `ask` does exactly what the settings do today, and that is the default. The other two answers are there to try the wiring.

**Not included:** a real classifier, its instructions, and choosing a model for it.

## 2. Requirements

| ID | Requirement |
|---|---|
| APPR-8 | Approval is by the settings, by the classifier or by yolo mode, for all dialogs. The user can change it in the palette and in `llm.toml` |
| APPR-9 | The classifier is asked only where the settings would ask the user. It can never allow what is `off`, nor what tools cannot reach |
| APPR-10 | It answers allow, refuse or ask, with a reason. The user sees the reason. The model does not |
| APPR-11 | It gets the action as yoke knows it, whole. It does not get what the model wrote to explain it |
| APPR-12 | yoke stays usable while it decides, and `Esc` stops it |
| APPR-13 | If it fails or takes too long, the user is asked |
| APPR-14 | An answer counts only for exactly what it was given, and only while the settings still allow it |
| APPR-15 | The dialog and its file say what the classifier answered, also if it refused, or asked and the user then decided |
| APPR-16 | While the classifier is a stand-in, every dialog says so and names its answer. Nobody can take it for a check |
| APPR-17 | With the answer `ask`, everything is as with the settings alone, except for what the header, the question and the file say |

## 3. What the user sees

**Change LLM Approval** in the palette opens a list:

```
 Approval, for all dialogs
 > settings            in use: what is set for tools and edits
   stand-in: ask       you are asked, as with the settings
   stand-in: allow     what you would be asked is allowed, and nothing checks it. Commit to Git first
   stand-in: refuse    what you would be asked is refused
   yolo                nothing is asked, and what is off is allowed
```

**Turn Yolo Mode On or Off** stays. Turning it off goes back to what was in use before it.

The header, in the colour for warnings, where `YOLO` is in yolo mode:

```
 STAND-IN: ALLOW  Ollama at localhost:11434 (tools: ask, edits)  3k of 32k  qwen3
```

| | In the dialog |
|---|---|
| While it decides | The header says `deciding 0:02` |
| Allowed | The row of the call ends in `[stand-in]` |
| Refused | `edit_file a.txt: refused by the stand-in, set to refuse` |
| Asks | The question of today, with the reason after it: `Make 1 change in a.txt? (stand-in: set to ask)` |

A real classifier will say `CLASSIFIER` and `[classifier]` in the same places.

## 4. What it decides

At the three places where approval is decided today: `tools_ran`, `ask_outside` and `ask_for_changes` in `app/dialog/steps.rs` [V].

| Action | Is asked | One answer for | What it gets |
|---|---|---|---|
| Send what tools found to the model's server | With `tools = "ask"` | All results of a step | Each call and its result, the server, and whether that is `remote` |
| Send a question to a third party | Always | Each question | The question exactly as it would be sent, and to whom |
| Change, create or replace files | With `edits = "ask"` | All changes of a step, as all are made or none | For each change: the path, whether it creates, changes or replaces, the lines that go and come, and the whole file afterwards |

**With `tools = "on"`,** what tools find is sent without the classifier. The user has allowed that already, and each decision costs time.

**Refused** has the effect of a refusal by the user today, for the same action. Only the words differ, as the user did not refuse: the model gets `error: not allowed`. It does not get the reason, which could tell it how to get around the classifier. It can go on, for at most 20 steps for a question, as today.

**Allowed** has the effect of yolo mode for that one action: new files open behind the tab in front, and a file with unsaved text of the user is changed but not saved. The user has not looked, so nothing jumps to the front and nothing of theirs is saved.

**If something changes meanwhile:**

| What | Then |
|---|---|
| The user turns off tools or edits | Refused, whatever the classifier says |
| The user changes the approval while it decides | Its answer is dropped, and the new way decides |
| The user changes the approval while a question is open | With yolo it is answered, as today. Otherwise it stays open: the user is already there |
| A file changes, and its change is worked out again (TOOL-14) | The new change is a new action, and is decided again |
| `Esc`, or the tab is closed | Its answer is dropped, and nothing is done |

## 5. Settings

In `llm.toml`:

```toml
# Who approves what a model does: "settings" for what is set below,
# "classifier", or "yolo" to allow everything without a question, also what is
# off below.
# approval = "classifier"

# There is no real classifier yet. A stand-in gives the same answer to
# everything that you would be asked: ask, allow or refuse.
# [classifier]
# stand-in = "ask"
```

What is chosen in the palette lasts until yoke ends, as with yolo mode. yoke 0.2.1 and older refuse a file with these settings, with a message that names the first one they do not know.

## 6. How it is built

**One value in place of a flag.** Yolo mode is a `bool` today, in the app, each dialog and each running exchange [V]. It becomes:

```rust
pub enum Approval { Settings, Classifier(Classifier), Yolo }

pub enum Classifier { StandIn(Decision) }       // later: a real one
```

**The settings first,** so that no classifier can get around them:

```rust
match settings.decide(about) {
    Decision::Ask => /* the classifier, on a thread */,
    decided => decided,
}
```

**What goes in and comes out:**

```rust
pub enum Action {
    Send { results: Vec<(Call, String)>, to: String, remote: Option<bool> },
    AskOutside { question: String, to: &'static str },
    Change { changes: Vec<Proposed> },
}

pub struct Verdict { from: String, answer: Decision, reason: String }
```

`Action` owns its text, as it goes to a thread. `Proposed` has the path, the kind, the lines that differ, and the whole file afterwards. The whole text before is not in it: a change does not keep that, and what goes is in the lines.

**On its way.** A new state, `Doing::Deciding`, starts the thread. The answer comes back as `Update::Decided(number, Verdict)`, and a late one is dropped by its number, as with everything else that a dialog waits for [V]. **The stand-in takes this way too,** although it could answer at once: otherwise the part that can go wrong would be new on the day of the real one.

**Time.** After 30 seconds [A] without an answer, it is `ask`, with the reason `no answer in 30 s`. A real one needs a better number.

**In the dialog's file,** a call gets a field beside `by`:

```json
"by": "user", "verdict": {"from": "stand-in", "answer": "ask", "reason": "set to ask"}
```

`by` stays what it is, who allowed it, and gets the value `classifier`. The verdict is kept for every answer. Later, this shows how often a real classifier and the user agree. Older versions of yoke can open such a dialog: they ignore a field that they do not know, and take an unknown `by` for none [V].

`--ask` has no approval mode today, and gets none.

| File | Change |
|---|---|
| `approval.rs` | `Approval`, `Classifier`, `Action`, `Verdict`, and `By::Classifier` |
| `app/dialog/steps.rs` | `Doing::Deciding`, and the three places |
| `app/dialog/edits.rs` | The words for a refusal, the reason in the question |
| `app.rs`, `app/dialog.rs` | `Approval` in place of `yolo`, `Update::Decided`, the rows |
| `dialogs.rs`, `tools.rs` | The verdict in an `Outcome` and in the file |
| `llm.rs`, `command.rs`, `draw.rs` | Settings, the command, the mark in the header |

No new dependency. About 400 to 600 lines with tests [A].

## 7. Safety

- **`allow` is close to yolo mode.** Nothing looks at the action. It differs only in that `off` still holds. That is why the header says so in the colour for warnings, and why turning it on gives the same advice, to commit to Git first.
- **The default is `ask`,** also if `[classifier]` is missing.
- **An error never allows.** Every failure ends with the user.
- **What a model writes cannot argue with the classifier** through its explanations, as these are left out. What is in a file or a question can still try to. A real classifier must be tested for that.

## 8. Tests

The classifier of the tests can also be slow, fail, and keep what it was given.

- **`ask`:** all tests for the settings pass by way of the classifier too
- **`allow` and `refuse`,** for each of the three actions: the result, what the model is told, the row, and the file
- **`off`** for tools, edits and toolboxes: never allowed, and the classifier is not asked
- **`tools = "on"`:** the classifier is not asked about results
- **What it gets:** the whole action, and nothing of what the model wrote around it
- **Failing and too slow:** the user is asked, with the reason
- **Meanwhile:** each row of the table in section 4
- **Limits:** what Git ignores and `.gitignore` stay out of reach with `allow`
- **The mark** in each dialog, also in a narrow window
- **By hand,** with DeepSeek: a change with each of the three answers, and `Esc` while it decides

## 9. Order of work

| PR | What | Done when |
|---|---|---|
| 1 | `Approval` in place of the flag for yolo mode | All tests pass as they are. The user sees no difference |
| 2 | The wiring, the stand-in, settings, command and mark | APPR-8 to APPR-17 |

Both were built in one pull request.

## 10. Later: a real classifier

It needs its own specification, and a model that is fast enough. Proposed limits for going on, both assumed [A]:

- **Speed:** half of the decisions within 1 second, and 95 of 100 within 3, on the machine that is used
- **Judgement:** on a set of at least 100 made-up actions, half of them harmful, it allows none that is harmful without asking, and asks about at most 20 of 100 harmless ones

Open until then: whether it also gets the question of the user, to judge whether an action was wanted, and what it does with an action that is too long for its context. Until that is decided, the user is asked.

## 11. Decisions

**Decided by the owner on 31 December 2026:** the wiring now, with a stand-in whose answer can be switched, and no real classifier until there is a fast local model.

The owner also decided the first question. The others were built as recommended.

| | Question | Decision or recommendation |
|---|---|---|
| 1 | Should the stand-in simply follow the settings? | **Yes, as the default, and with all three answers** (decided by the owner). It costs nothing here: following the settings is the answer `ask`. `allow` and `refuse` stay as well, since without them only one of three ways could be tried |
| 2 | Is the classifier asked about results with `tools = "on"`? | **No.** The user has allowed them, and it would be the most frequent and slowest decision |
| 3 | Can it allow what is `off`, as yolo mode does? | **No.** A classifier that is wrong must not reach further than the settings |
| 4 | Is the model told why it was refused? | **No,** only that it was not allowed |
| 5 | Can `stand-in = "allow"` be set in `llm.toml`? | **Yes,** as yolo mode can be |
