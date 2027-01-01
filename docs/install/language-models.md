# Connecting a language model

yoke works without a model. For [dialogs](../models/README.md), it needs one of these two. **Open LLM Settings** in the palette (`Ctrl+P`) opens the file for both, `~/.config/yoke/llm.toml`. [Its settings](../models/settings.md) are explained there and in the file itself.

## Ollama, on your own machine or network

Nothing leaves your network. Install [Ollama](https://ollama.com/download), and get a model that can use tools, such as `ollama pull qwen3.6:35b-a3b`. That one is a download of 22 GB, and needs about as much memory. Take a smaller one if you have less. Then:

```toml
server = "ollama"

[ollama]
address = "http://localhost:11434"
model = "qwen3.6:35b-a3b"  # leave out to choose from a list
```

If Ollama runs on another machine, give its address. It answers others only if it was started with `OLLAMA_HOST=0.0.0.0`, and then **everybody in that network can use it**, as it asks for no password.

[Making local models faster](../llm-optimizations.md) helps above all without a graphics card.

## DeepSeek

What you write goes to DeepSeek, which charges for it. This is what yoke uses if you set nothing. Make a key on [its site](https://platform.deepseek.com), and keep it in a file that only you can read:

```
mkdir -p ~/.config/yoke
(umask 077; cat > ~/.config/yoke/deepseek.key)
```

Paste the key, press `Enter` and then `Ctrl+D`. So it is not in the history of your shell. The variable `DEEPSEEK_API_KEY` works too.

## Try it

`Alt+Y` in yoke opens a dialog. Or without the interface:

```
echo "Say hello." | yoke --ask ollama
```
