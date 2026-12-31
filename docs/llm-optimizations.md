# Making local models faster

What was found out about the speed of language models on the user's own server, for later reference. Each entry says what was measured, on what, and when. Speeds differ much between computers, so measure on yours before you rely on a number.

## Ollama without a GPU: turn off draft tokens

**In short:** on a server that runs Qwen on the processor alone, set `draft_num_predict` to 0. Replies came about three times as fast.

**What it is.** Some models come with a small extra part that guesses the next few tokens. The model then checks the guesses all at once, and keeps those that are right. With a GPU, checking several tokens costs little more than making one, so this saves time. On a processor it can cost more than it saves. Ollama's package of `qwen3.6:35b-a3b` turns it on, with 2 tokens. That of `qwen4:35b-a3b` does too, with 4.

**Measured** on 30 December 2026, with Ollama 0.40.25, `qwen3.6:35b-a3b` (Q4_K_M), no GPU, thinking off, a context of 4,096 tokens and temperature 0. Each reply had 90 tokens. The order was on, off, off, on:

| Reply speed, tokens per second | Drafting on (2, as delivered) | Drafting off |
|---|---|---|
| A short Rust function | 4.8 and 4.9 | 13.1 and 13.2 |
| A paragraph of prose | 3.7 and 3.7 | 13.2 and 13.1 |

A large download ran on the server at the same time, in all of the runs.

**Quality.** With drafting off, the model got 20 of 20 [edit tasks](checks.md) right. With it on, it had 19 of 20 the day before. In 18 of the 20, every change fitted at the first try; before, in 19. So no harm was seen, and the difference is too small to show a gain. A task took 30 to 84 seconds, against 42 to 109: less than three times as fast, as much of the time goes into reading the prompt, which drafting does not change.

Drafting is meant to change only the speed, as the model checks each guess. Yet at temperature 0, the replies were not the same word for word with it on and off. Why was not looked into. Whether Qwen goes in circles less without it was not tested.

**Not measured:** long prompts, thinking on, other models, and servers with a GPU. With a GPU, drafting probably helps: leave it on, or measure.

### How to set it

yoke has no setting for it. Make a second entry for the model on the server, and use that one. It shares the weights with the first, so it takes almost no space:

```sh
printf 'FROM qwen3.6:35b-a3b\nPARAMETER draft_num_predict 0\n' > Modelfile
ollama create qwen3.6:35b-a3b-nodraft -f Modelfile
```

Or over HTTP, from another machine:

```sh
curl http://SERVER:11434/api/create -d '{
  "model": "qwen3.6:35b-a3b-nodraft", "from": "qwen3.6:35b-a3b",
  "parameters": {"draft_num_predict": 0}}'
```

Then in `llm.toml`:

```toml
[ollama]
model = "qwen3.6:35b-a3b-nodraft"
```

`ollama show MODEL` lists the parameters of a model, and so shows whether it drafts. The new entry does not follow later updates of the first: make it again after `ollama pull`.

### How to measure it

Ask the same question with each value. `eval_count` divided by `eval_duration`, which is in nanoseconds, gives the tokens per second:

```sh
curl http://SERVER:11434/api/generate -d '{
  "model": "qwen3.6:35b-a3b", "prompt": "Explain what a linker does.",
  "think": false, "stream": false,
  "options": {"draft_num_predict": 0, "num_predict": 90, "temperature": 0}}'
```

Ollama may load the model again when the value changes. So leave out the first answer after a change, and measure each value twice.

## Keep the beginning of a dialog the same

**In short:** a server reads a dialog again from the first place that has changed. Tools are at the beginning, so changing them in the middle of a dialog is expensive.

**Measured** on 30 December 2026 with the same server and model, for a dialog of about 2,900 tokens that the server had just read:

| | Time to read |
|---|---|
| The next question, with the same tools | 1.1 s |
| 350 tokens more, with the same tools | 5.5 s |
| 350 tokens more, as three new tools in the list | 45.1 s |

In yoke, this happens when tools or changes are turned on or off for a dialog. It is best done before the first question. [Toolboxes](archive/spec-llm-toolboxes.md) are designed around it.

## Ollama: set the size of the context

**In short:** set `num-ctx` in `llm.toml`. Without it, Ollama used only 4,096 tokens on the server that was measured, which is too few for tools. 65,536 is a good value for `qwen3.6:35b-a3b`, if the server has 24 GB of memory to spare.

**What it is.** The context is all that the model sees in a request: its instructions, the tools, and the whole dialog with files and replies. **When it is full, Ollama by itself drops the oldest messages and says nothing.** The model then no longer knows what was asked, or what it has tried already. yoke forbids that, so Ollama refuses such a request, and a new dialog is needed.

**What yoke needs.** The instructions and tools take under 1,000 tokens. One result of a tool can have 16,000 characters, which yoke counts as 5,300 tokens to be on the safe side. That alone is more than 4,096. yoke sends no more results of tools when the context would be over 80% full. With 32,768 tokens, that is after about 26,000, and with 65,536 after about 52,000.

yoke knows the size from `num-ctx`, or else from Ollama's list of loaded models, which it asks when a dialog opens and after a reply. Before either is known, there is no such limit and no share of the context in the header.

**What it costs in memory,** measured on 30 December 2026 with the same server and model as above, and drafting off:

| `num_ctx` | Memory | Time to load |
|---|---|---|
| 4,096 | 21.7 GB | 53 s |
| 32,768 | 22.4 GB | 62 s |
| 65,536 | 23.4 GB | 71 s |
| 131,072 | 25.0 GB | 102 s |
| 262,144, the most that the model can have | 28.3 GB | 126 s |

So a context 64 times as large takes less than a third more memory. This is special to models built like this one, where most layers keep a state of fixed size. Others can need far more: measure them.

**What it costs in time.** Not the size, but what is in it:

| Prompt | Reading it | Speed of the reply after it |
|---|---|---|
| 2,448 tokens | 33 s, 74 tokens per second | 12.0 tokens per second |
| 7,388 tokens | 111 s, 67 tokens per second | 9.2 tokens per second |

At that speed, 26,000 tokens take over 6 minutes, 52,000 take 13, and 105,000 take 26 [calculated]. Ollama can usually keep what it has read, and then reads only what is new. All of it is read again when a dialog is opened again, when the model was unloaded, and when the size of the context changes.

**Why 65,536, then:** it costs 1 GB more than 32,768 and holds twice as many files. Above that, reading takes too long on a processor, though the memory would do. Start a new dialog for a new task, whatever the size.

**Not measured:** how well the model still answers with a context that is nearly full.
