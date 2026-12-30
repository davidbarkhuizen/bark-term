# The system prompt for LLM dialogs

Built, for v0.1. One line, chosen by the owner on 30 December 2026 after trials with several texts. The name of the model, as the server has it, was added on the same day, without a trial:

> You are an LLM, qwen3.6:35b-a3b, working with a user in Yoke, an LLM-integrated work environment.

Then the user's own instructions, if there are any.

| ID | Requirement |
|---|---|
| LLM-18 | Every dialog begins with a system prompt that says which model it is, and where |
| LLM-19 | It does not change during a dialog, also when the dialog is opened again. Only the name of the model follows when the user changes that: the server has to read the dialog again then anyway |
| LLM-20 | The user can add instructions, in general and for single workspaces. A workspace cannot add any by itself |
| LLM-21 | The user can see exactly what is sent |
| LLM-22 | It is the same for every server, except for that name |

What a model must know to use a tool is in the description of that tool. Dates and times come from [tools](spec-llm-first-boxes.md#4-time).

## Why so short

The first trial was with texts that said what the model is, how to work, and to prefer tools for facts that change over time. Measured on 30 December 2026 with `qwen3.6:35b-a3b-nodraft`, 10 questions once for each text, on the time, a workspace, general knowledge, and things that cannot be known:

| | Right | Time |
|---|---|---|
| No prompt | 10 | 194 s |
| Six sentences | 10 | 202 s |
| Longer, three wordings | 10, 9, 9 | 228 to 247 s |

One wrong answer is chance, so none was better than nothing. What seems to have helped is a sentence in the descriptions of the tools: that the model does not know today's date. Before it, such questions went wrong more often, with the same tools.

### Without the time and the time zone

At first, the line also said when the dialog began, and the user's time zone. Measured on the same day with the same model, 10 questions about dates, once each:

| Prompt | `time` | Right | `time` opened by the model |
|---|---|---|---|
| None | on offer | 10 | 9 |
| With the start time | on offer | 8 | 4 |
| With the start time | open | 8 | |
| With the time zone, but no start time | on offer | 10 | 7 |
| The same again | on offer | 9 | 9 |

With the start time, the model skipped the clock, and then copied the date wrongly or named a wrong weekday. The one mistake in the last row was the weekday of a day in 1976: the model opened `time` and then guessed. Asked four more times, it was right each time, and without any prompt in 2 of 4.

**A request for a short answer makes this model skip the tools.** With the time zone in the line, but no start time, "How many days is it from today to 1 March 2027?", four times each:

| | Right and `time` opened |
|---|---|
| The question alone | 4 of 4 |
| With an instruction of the user | 3 of 4 |
| With "One line." after it | 0 of 4 |
| With both | 0 of 4 |

Where it did not open `time`, it made up a number. This is a known limit of the model.

## The user's instructions

In `llm.toml`:

```toml
[prompt]
instructions = "Use British spelling."

[[prompt.workspaces]]
folder = "~/code/bootloader"
instructions = "Intel syntax."
```

The general ones come first, then those of the workspace. `folder` works as for [toolboxes](spec-llm-toolboxes.md#settings). At most 8,000 characters together.

## Seeing and trying it

**Show LLM System Prompt** opens it in a tab: as it was sent or, before the first question, as it would be. It is kept with the first question in the dialog's file, and again with each one that goes to another model.

`yoke --ask SERVER --prompt FILE` replaces it by the text of a file.
