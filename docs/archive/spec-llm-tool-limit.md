# The limit on tool steps: configurable, or none

Built on 31 December 2026, as proposed: steps are counted, the default stays 20, and nothing guards against repetition. "Today" means the code at `3f190ea`, from before that.

**[V]** was read in the code, or tried with a throwaway test. **[O]** was decided by the owner. **[A]** is assumed. Everything else is a proposal.

The owner's request [O]: *"a spec for making the max tool call count configurable, and support having no limit"*.

## 1. Summary

A model may use tools 20 times for one question today. This becomes a setting in `llm.toml`:

```toml
max-steps = 50            # or "unlimited". 20 if left out
```

- **What is counted stays: steps, not single calls.** A step is one request whose reply asks for tools, with all the calls in it. This is the reading of "tool call count" that this document chooses ([section 3](#3-what-is-counted)).
- **One setting for all servers and workspaces.** The default stays 20.
- **`"unlimited"` means that nothing counts.** What still ends a question is `Esc`, a nearly full context, or an error.
- **Going on after the limit works already:** the user sends another message.

**Not included:** a warning to the model before the limit, other ways to go on after it, and what happens when the connection to a server breaks. They are in [a specification of their own](spec-llm-recovery.md).

## 2. What there is today

| What | Where [V] |
|---|---|
| `STEPS = 20`, and `may_go_on(steps)` | `yoke/src/tools.rs:36`, `:189` |
| In a dialog, the count is the number of steps of the present question. It begins at 0 with each question | `app/dialog/steps.rs:473`, `:485` |
| `--ask` counts for itself, with the same function | `llm.rs:853` |
| The end of the exchange, on screen and in an export, compares with the constant | `app/dialog.rs:353`, `export.rs:228` |
| Tests | `app/tests/dialog/steps.rs:260`, `tools/tests.rs:449` |
| Documents | `README.md:130`, TOOL-8 in `spec.md:320`, `checks.md:120` |

**There is no limit on the calls in one step.** All of them are run.

**At the limit [V]:**

1. The model has made 20 steps, and its 21st reply asks for tools again. None of these calls is run.
2. Each call gets `error: no more tools for this question: answer with what you have`. No question goes to the user or a classifier.
3. One last request goes out. It still lists the tools, for the server's cache. For DeepSeek it has `tool_choice: none` (`yoke-llm/src/wire.rs:82`). Ollama has nothing like it, so there the error has to do.
4. If the model asks for tools once more, those calls are dropped. Its text is the reply.
5. The dialog says `[stopped after 20 steps]`, also if the model gave a whole answer.

So **the last step is never known beforehand**. "Last" is decided after a reply that wanted too much. Without a limit, that simply does not happen for this reason. `last` is still needed for a nearly full context, and for tools that are turned off in the middle (`steps.rs:528`, `:697`, `:838`).

**Going on works.** The exchange counts as whole, so all of its steps go with the next message while tools are on (`dialog.rs:244`), and the count begins at 0. Tried with the test server: after the limit, `go on` was sent with all 21 results, and the next call was run.

## 3. What is counted

| | Steps (recommended) | Single calls |
|---|---|---|
| With `20`, a model that reads one file at a time | reads 20 files | reads 20 files |
| With `20`, a model that reads five files at a time | reads 100 files | reads 20 files |
| What it bounds | Requests: time on a local server, cost with DeepSeek, and loops | Work of the tools, most of which is quick and local |
| When the limit falls inside a step | Cannot happen | 3 calls left, and the model wants 7: run 3, or none? If 3 of 7 changes are made, TOOL-15 is broken (all changes of a step, or none) |
| For the model | No reason to change how it works | Punishes asking for several things at once, which saves requests |

**Recommended: steps.** Most of the cost is in the requests, as each sends the whole dialog again. A loop needs requests too. With one call for each step, which is common, both numbers are the same.

**Both limits** would be two numbers to explain, for little. The setting is called `max-steps` and not `max-tool-calls`, as that name would be wrong.

One thing it does not bound: a model can put many web searches in one step. Without yolo mode, the user agrees to each. This is so today.

## 4. Requirements

TOOL-8 becomes: *A question ends by itself after a number of steps that the user can set (TOOL-79), and before the context overflows.*

| ID | Requirement |
|---|---|
| TOOL-79 | The user can set in `llm.toml` how many steps a question may have. It is 20 unless they do. It is the same for all servers and workspaces, and `--ask` uses it too |
| TOOL-80 | The user can set that there is no limit. yoke then has no limit on the count at all, and says nothing of one |
| TOOL-81 | A change counts for all dialogs, from their next question. A question that has begun keeps the limit that it began with |
| TOOL-82 | While a question runs, the header says how many steps it has made, and of how many if there is a limit |
| TOOL-83 | A dialog and its exports say after how many steps a question was stopped. This stays true when the setting changes, and when the dialog is opened again |

TOOL-69 was never given out, and stays free. `spec-llm-recovery.md` begins at TOOL-84 if it needs numbers in this series.

## 5. The setting

In the template, after `approval`:

```toml
# How many steps a model may make for one question. In a step it uses one or
# more tools, and gets the results. A number, or "unlimited": then only Esc, an
# error or a full context stops it. With DeepSeek, every step costs money.
# max-steps = 20
```

**Where:** at the top, beside `server` and `approval`, as it is general. A limit for each server would allow "no limit at home, 20 with DeepSeek". But it would be two settings, and a user who moves between servers can change one line. It can be added later without breaking files.

**How no limit is written:**

| Way | Judgement |
|---|---|
| `"unlimited"` | **Recommended.** Can be read in only one way |
| `"none"` | Can be read as "no steps" |
| `0` | Many programs use it for no limit, but it reads as "no tools". Somebody who wants to be careful would get the opposite |
| Leaving it out | Means the default, as for all settings there. Nobody should lose the limit by deleting a line |

**The default stays 20.** In the trials of edits, 20 tasks took 45 to 50 steps together, so 2 to 3 each (`checks.md:375`). Who needs more can now say so.

**Mistakes** are explained as others in that file:

| In the file | Message |
|---|---|
| `max-steps = 0`, `-1`, `2.5`, `true`, `"20"`, `"none"` | `llm.toml: max-steps must be a number from 1, or "unlimited"` |
| In a section, such as at the end of the file | `there is no setting "max-steps" there`, as today for any unknown name |
| Under `[toolboxes]` | `toolboxes: max-steps must be off, offer or open`, as today, since any name can be a box |
| yoke 0.2.4 or older reads it | `there is no setting "max-steps"`. Dialogs do not start until it is taken out, as with every new setting |

Who wants no tools has `tools = "off"`. There is no highest number.

**Room for a second setting.** The warning before the limit belongs to the other document. A name such as `warn-steps` fits beside this one: the same place, unit and style. With `"unlimited"` there is no limit to warn of. What it does then, and with a value that is not below `max-steps`, is decided there.

### When a change counts

| Setting | An open dialog |
|---|---|
| Tools, edits | Has its own, changed in the palette |
| Toolboxes | Keeps those of its first question |
| Approval | Follows at once, all dialogs together |
| **The limit** | **Follows with its next question, all dialogs together** |

The app keeps one value for all dialogs, as for approval. It takes it over when `llm.toml` is saved in yoke, or read for any dialog. A question that begins gets a copy.

This suits the most likely case: a question stops at the limit, the user raises it, saves, and writes `go on` in the same dialog. A running question does not follow, as its header and its end would then mix two limits. It can be stopped, or continued with a message.

**No command in the palette.** This is set once, not switched often. **Open LLM Settings** is there already.

## 6. What the user and the model see

**While it runs,** the header shows only what is being done, and that clock starts again with each request (`dialog.rs:143`). Nothing says today how long a run has been going on. From the first step on, the count is added:

```
 Ollama at localhost:11434 (tools: on, edits)  reading files 0:02  14 of 50 steps  qwen3
 Ollama at localhost:11434 (tools: on, edits)  reading files 0:02  14 steps  qwen3
```

It counts steps that are done. Calls that were refused at the limit are not one, so it never says `21 of 20`. The rows of the calls appear as they are made, as today.

**At the limit,** the words stay as they are, with the right number:

| | Text |
|---|---|
| The model, for each call | `error: no more tools for this question: answer with what you have` |
| The rows | `read_file a.txt: no more tools for this question: answer with what you have` |
| The end | `[stopped after 50 steps]`, or `[stopped after 1 step]` |
| An export | `stopped after 50 steps` |
| `--ask` | The rows, and `stopped as it still wanted tools` if the model asks again, as today |

**There is no question whether to go on.** Sending a message does it, and works also when nobody sits there. The README says so. The other document may add to this, and to the words for the model.

**Without a limit,** none of these texts appears.

## 7. What "unlimited" means in practice

**What still stops a model:**

| | What happens | Its steps afterwards |
|---|---|---|
| `Esc`, or closing the tab | At once. Saving a change is finished first | **Not sent with the next message**, unless files were changed |
| The context is 80% full (`tools::room`, `tools.rs:367`) | The new results are refused, and the model answers with what it has | Sent, but a new dialog is due |
| The server fails, or is silent for a minute | The question has failed | **Not sent**, as with `Esc`. See `spec-llm-recovery.md` |
| yoke or the computer ends | The steps are in the file and are shown again | Not sent, as with `Esc` |

**The context is the other limit that ends long runs.** It is not a hidden cap on the count: it depends on what the steps bring in. A run with full results of 16,000 characters ends after about 10 to 13 steps with 65,536 tokens, and after about 150 to 200 with a million [calculated]. There, `max-steps` changes nothing. With small results it is hundreds or thousands of steps.

**If the size of the context is not known, this limit does not exist** (`fits`, `tools.rs:373`). That is so for Ollama when neither `num-ctx` is set nor the server gives a size, as on the server in [llm-optimizations.md](../llm-optimizations.md). The run then goes on until Ollama refuses the request, and the question has failed. So the README tells users to set `num-ctx` with `"unlimited"`.

### Loops

A small model can repeat a call for ever. Each round adds the call and its result to the context. At about 100 tokens a round [A], 65,536 tokens are 80% full after some 500 rounds. On a slow server that is hours. In a context of a million it is about 8,000 rounds, which read some 3 billion tokens together. With DeepSeek these are paid for, though most at the lower price of its cache [A].

**Yolo mode removes the questions, not the limit,** so 20 steps hold there too (APPR-5). With `"unlimited"` and yolo mode together, nobody agrees to anything, and nothing counts: also searches go out to public engines as long as the model wants.

**A guard against repetition** was considered: end the question if several steps in a row have the same calls and the same results. **Not recommended:**

- It catches only exact repeats. A model that changes a word, or goes back and forth between two calls, gets past it.
- It is a second rule for ending a question, with its own number, words and tests. A limit that the user has turned off would seem to be still there.
- Whoever keeps the default is protected. Whoever wants long runs with a safety net can write `max-steps = 200`, which stops every kind of loop.

With `"unlimited"`, the count in the header, the rows and `Esc` are what the user has. The template and the README say so.

## 8. Long runs: memory, files and drawing

Measured with a throwaway test, in a release build, with steps of one call and 16,000 characters each [V]:

| Steps | File of the dialog | Messages for a request | Rows for the screen |
|---|---|---|---|
| 20 | 0.4 MB | 0.3 ms | 1 ms |
| 200 | 3.5 MB | 4 ms | 10 ms |
| 1,000 | 17.7 MB | 18 ms | 47 ms |

- **Memory and file:** no problem. The file only grows at its end. A request holds a few more copies of the text for a moment.
- **Nothing assumes a small number of steps,** apart from the two comparisons with the constant in section 2. Exports, files and the rows have no highest number.
- **Drawing becomes slow.** The rows are worked out on the thread of the interface, again for each change that is drawn, also while a reply arrives. The aim for a key press is 16 ms ([spec.md](../spec.md)), and about 300 steps in a dialog use that up. This can happen today, with 15 questions of 20 steps.
- **The cause is small.** About 80% of that time is `asked_outside` (`tools.rs:241`): for each call, it builds the descriptions of all tools anew to look up one name. And `parts` (`dialog.rs:322`) works out what is inside a row even if that is folded. Doing this only for open rows avoids it, and is part of this work. 1,000 steps should then take about 10 ms [calculated].

## 9. How it is built

`Option<usize>`, where none is no limit. No new dependency, and nothing in `yoke-llm` changes.

| File | Change |
|---|---|
| `tools.rs` | `STEPS` becomes the default. `may_go_on(steps, limit)` |
| `llm.rs` | Reading the setting, `Start`, the template. `check` returns what counts for all dialogs, so approval and the limit, in place of approval alone. `--ask` uses `start` |
| `app.rs`, `app/dialog.rs` | The value for all dialogs, taken over where approval is. The count in the header. Rows only for what is unfolded |
| `app/dialog/steps.rs` | `Running` has the limit, and `run_tools` compares with it |
| `words.rs`, `export.rs` | One function for the end, in place of two comparisons |

**After how many steps it stopped (TOOL-83)** must not come from the setting, which may have changed. It is in the steps already: if every call of the last one has the result `error: no more tools for this question: …`, the limit was the number of steps before it. This needs no new field, and holds for old dialogs. That text is then part of the format of the files, as `CUT_OFF` in `tools.rs` is, and a comment says so. If the other document changes the words for the model, the old ones must still be recognised. A new kind of end in the file would be worse: older versions of yoke would take it for a failure, and not send the exchange (`dialogs.rs:311`).

If the user turns off tools just at the limit, the calls say `the user refused` instead. The end then says nothing of steps, which is right.

**`--ask`** reads `llm.toml` already. No option is added. For a trial with another limit, `XDG_CONFIG_HOME` can point to another folder. `Ctrl+C` stops it.

**Together with other things:**

| | |
|---|---|
| Classifier and stand-in | Do not see calls that the limit refused. A step that they refuse counts as a step |
| `tools = "ask"` | As today. The limit does not count questions |
| Changing server or model in the middle | Counts from the next question, as today. The limit stays |
| Opening a dialog again | The present setting, for new questions |
| [Assembler tools](../spec-llm-assembler-tools.md) | It plans 100 steps while a debugger runs, and calls that number a setting. With `max-steps` it needs none of its own: the user sets one. Its sections 7, 10, 11, 13 and 15 are to be adjusted |
| A bar for the context above the message box | Another proposal. It shows how full the context is, the header how many steps. If both are built, they do not overlap |

## 10. Risks

- **A forgotten `"unlimited"`** with DeepSeek and yolo mode costs money while nobody looks. It is not the default, and the template says what it does. yoke does not warn each time.
- **Long runs lose more** when they are stopped or fail, as the steps are then not sent again. After 150 steps that hurts more than after 15. For errors, `spec-llm-recovery.md` deals with it. For `Esc`, see decision 7.
- **A higher number does not help a small context.** The user sets 100, and the question still ends after 12 steps with `the context is nearly full`. The README names `num-ctx` in the same place.

## 11. Tests

- **Settings:** left out, a number, `"unlimited"`, and each mistake of section 5. The template still gives the defaults
- **The limit:** the present test with 20, and again with 1 and 3. The step after the last is refused, and the one before it is not
- **No limit:** 60 steps with the test server, and all are run. No text about a limit anywhere
- **Several calls in a step** count as one, and all are run in the last step allowed
- **The context** ends a question with `"unlimited"` too, and `Esc` stops it
- **A change:** saved while a question runs, which keeps its limit. The next one in the same dialog has the new one. Also in a second dialog
- **Going on** after the limit: the steps go with the next message, and the count begins again
- **The end:** stopped at 3, then the setting changed to 50, and the dialog opened again: still `stopped after 3 steps`, on screen and in both exports. A dialog of 0.2.4 with 21 steps says 20. One with 25 steps that ended by itself says nothing
- **The header** with and without a limit, and at the limit
- **Yolo mode and the stand-in:** the limit holds in both
- **`--ask`** with a limit of 2, and without one
- **Drawing:** the rows inside a folded call are not worked out
- **By hand,** with both servers: a limit of 2, then `go on`. This also shows that both accept an empty reply in the history, which Ollama can leave at the limit [A]

## 12. Order of work

| PR | What | Done when | Size [A] |
|---|---|---|---|
| 1 | Rows only for what is unfolded | The user sees no difference. 1,000 steps are drawn in time | 30 lines |
| 2 | The setting, the header, the end, `--ask`, documents | TOOL-79 to TOOL-83 | 200 to 300 lines with tests |

PR 2 should come before the work of `spec-llm-recovery.md`, whose warning needs the limit.

**Documents that change once it is built:**

- `README.md`: *The model stops after 20 steps* becomes *A question ends after 20 steps, or as many as `max-steps` in `llm.toml` says. Send another message to go on.* The example of `llm.toml` gets the setting, with the advice on `"unlimited"`, `num-ctx` and cost
- `spec.md`: TOOL-8, and TOOL-79 to TOOL-83
- `checks.md`: rows for the new requirements, and the check by hand
- `spec-llm-assembler-tools.md`, as in section 9
- This document moves to `archive/`, with a line in its `README.md`

## 13. Decisions for the owner

The text above assumes the recommendations.

| | Question | Recommendation |
|---|---|---|
| 1 | Count steps, or single calls? | **Steps,** as today. Several calls at once are one |
| 2 | The name, and how no limit is written? | **`max-steps`,** with `"unlimited"` |
| 3 | Does the default stay 20? | **Yes** |
| 4 | One limit for all, or one for each server? | **One** |
| 5 | A guard against endless repetition with `"unlimited"`? | **No.** A high number does that better |
| 6 | Show the count of steps in the header? | **Yes.** Without a limit it is the only sign of a run that goes on and on |
| 7 | After `Esc`, should the steps so far go with the next message? Today they do not, unless files were changed | **Not in this work.** But without a limit, `Esc` is the usual way to stop, so it deserves an answer. It is best given with the recovery after errors, which is the same question |
