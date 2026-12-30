# The system prompt for LLM dialogs

Proposed on 30 December 2026, for v0.1, and approved by the owner. Built, for dialogs in the interface and for `yoke --ask`. The user's instructions are for the interface only.

## What the model is told

One line, the same for every server:

> You are working with a user in yoke, an LLM-integrated work environment. The user's time zone is Africa/Johannesburg.

If the model has no clock, because tools or the box `time` are off, there is one more sentence before the time zone: "This dialog began at 2026-12-30T11:40Z."

Then the user's own instructions, if there are any.

| ID | Requirement |
|---|---|
| LLM-18 | Every dialog begins with a system prompt: where the model is, and the user's time zone. If it has no clock, also when the dialog began |
| LLM-19 | It does not change during a dialog, also when the dialog is opened again |
| LLM-20 | The user can add instructions, in general and for single projects. A project cannot add any by itself |
| LLM-21 | The user can see exactly what is sent |
| LLM-22 | It is the same for every server |

- **The time comes from the clock, if there is one.** The place and the time zone are fixed. What changes with time is found with explicit calls of [tools](spec-llm-first-boxes.md#4-time). A model that was told when the dialog began [used them less](#with-and-without-the-start-time). What counts is the first question: if tools are turned on or off later, the prompt stays as it is.
- **Without a clock, when the dialog began, and not what time it is now.** The first stays true. The second would be wrong soon, and changing it would make the server [read the whole dialog again](llm-optimizations.md#keep-the-beginning-of-a-dialog-the-same).
- **The time zone** tells the server roughly where the user is, DeepSeek too. The owner accepts that until models on the user's own machines are good enough. The README says so.

## Why so short

A longer text also said what the model is, how to work, and to prefer tools for facts that change over time. Measured on 30 December 2026 with `qwen3.6:35b-a3b-nodraft`, 10 questions once for each text, on the time, a project, general knowledge, and things that cannot be known:

| | Right | Time |
|---|---|---|
| No prompt | 10 | 194 s |
| Six sentences | 10 | 202 s |
| Longer, three wordings | 10, 9, 9 | 228 to 247 s |

One wrong answer is chance, so none was better than nothing. What seems to have helped is a sentence in the descriptions of the tools: that the model does not know today's date. Before it, such questions went wrong more often, with the same tools. Longer directions may be worth it for harder tasks. That was not measured. Until then, users can put their own into the settings.

## With and without the start time

At first, the line always said when the dialog began. Measured on the same day with the same model, 10 questions about dates, once each:

| Prompt | `time` | Right | `time` opened by the model |
|---|---|---|---|
| None | on offer | 10 | 9 |
| With the start time | on offer | 8 | 4 |
| With the start time | open | 8 | |
| Without it, as a trial | on offer | 10 | 7 |
| Without it, as built | on offer | 9 | 9 |

With the start time, the model skipped the clock, and then copied the date wrongly or named a wrong weekday. The one mistake in the last row was the weekday of a day in 1976: the model opened `time` and then guessed. Asked four more times, it was right each time, and without any prompt in 2 of 4.

**A request for a short answer makes this model skip the tools.** "How many days is it from today to 1 March 2027?", four times each:

| | Right and `time` opened |
|---|---|
| The question alone | 4 of 4 |
| With an instruction of the user | 3 of 4 |
| With "One line." after it | 0 of 4 |
| With both | 0 of 4 |

Where it did not open `time`, it made up a number. This is not solved.

## The user's instructions

In `llm.toml`:

```toml
[prompt]
instructions = "Use British spelling."

[[prompt.projects]]
folder = "~/code/bootloader"
instructions = "Intel syntax."
```

The general ones come first, then those of the project. `folder` works as for [toolboxes](spec-llm-toolboxes.md#settings). At most 8,000 characters together.

## Seeing and trying it

**Show LLM System Prompt** opens it in a tab: as it was sent or, before the first question, as it would be. It is kept with the first question in the dialog's file. A dialog from before there was one goes on without.

`yoke --ask SERVER --show-prompt` shows it, `--no-prompt` leaves it out, and `--prompt FILE` takes another text.
