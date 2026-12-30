# The system prompt for LLM dialogs

Proposed on 30 December 2026, for v0.1, and approved by the owner. Built, for dialogs in the interface and for `yoke --ask`. The user's instructions are for the interface only.

## What the model is told

One line, the same for every server:

> You are working with a user in yoke, an LLM-integrated work environment. This dialog began at 2026-12-30T11:40Z. The user's time zone is Africa/Johannesburg.

Then the user's own instructions, if there are any.

| ID | Requirement |
|---|---|
| LLM-18 | Every dialog begins with a system prompt: where the model is, when the dialog began, and the user's time zone |
| LLM-19 | It does not change during a dialog, also when the dialog is opened again |
| LLM-20 | The user can add instructions, in general and for single projects. A project cannot add any by itself |
| LLM-21 | The user can see exactly what is sent |
| LLM-22 | It is the same for every server |

- **When the dialog began, and not what time it is now.** The first stays true. The second would be wrong soon, and changing it would make the server [read the whole dialog again](llm-optimizations.md#keep-the-beginning-of-a-dialog-the-same). For the present time, there are [tools](spec-llm-first-boxes.md#4-time), whose descriptions say that the model cannot know it otherwise.
- **The time zone** tells the server roughly where the user is, DeepSeek too. The owner accepts that until models on the user's own machines are good enough. The README says so.

## Why so short

A longer text also said what the model is, how to work, and to prefer tools for facts that change over time. Measured on 30 December 2026 with `qwen3.6:35b-a3b-nodraft`, 10 questions once for each text, on the time, a project, general knowledge, and things that cannot be known:

| | Right | Time |
|---|---|---|
| No prompt | 10 | 194 s |
| Six sentences | 10 | 202 s |
| Longer, three wordings | 10, 9, 9 | 228 to 247 s |

One wrong answer is chance, so none was better than nothing. What seems to have helped is a sentence in the descriptions of the tools: that the model does not know today's date. Before it, such questions went wrong more often, with the same tools. Longer directions may be worth it for harder tasks. That was not measured. Until then, users can put their own into the settings.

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
