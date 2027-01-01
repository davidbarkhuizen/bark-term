# Settings for language models

**Open LLM Settings** opens `~/.config/yoke/llm.toml`, which says what new dialogs start with. It begins as a template that explains each setting. Without that file, they use DeepSeek.

```toml
server = "ollama"      # or "deepseek"
max-steps = 20         # for one question. A higher number, or "unlimited"
warn-steps = 5         # when so many are left, the model is told. Or "off"

[ollama]
address = "http://localhost:11434"
model = "qwen3.6:35b-a3b"  # leave out to choose from a list
think = "off"          # or "on", or a level that the model has
# num-ctx = 32768      # the size of the context, in tokens. See "Making local models faster"
tools = "off"          # or "ask", "on"
edits = "off"          # or "ask"

[deepseek]
model = "deepseek-flash"
think = "high"         # or "off", "low", "max"
tools = "off"
edits = "off"
```

[Making local models faster](../llm-optimizations.md) says more on `num-ctx`.

With `max-steps = "unlimited"`, only `Esc`, an error or a nearly full context stops a model. The top row counts the steps. With DeepSeek each one costs money, and in yolo mode nobody looks, so a high number such as 200 is safer. With Ollama, set `num-ctx` too: otherwise yoke may not know when the context is full. A change counts from the next question, in open dialogs too.

The key for DeepSeek comes from the variable `DEEPSEEK_API_KEY`, or from the file `~/.config/yoke/deepseek.key`, which only you may be able to read (`chmod 600`).

## What the model is told

Each dialog begins with one line, with the name of its model: "You are an LLM, qwen3.6:35b-a3b, working with a user in Yoke, an LLM-integrated work environment." The name follows if you change the model. Under `[prompt]` in the settings, you can add instructions of your own, for every dialog or for single workspaces. **Show LLM System Prompt** in the palette opens all of it in a tab, as it is sent.
