# Asking without the interface

`yoke --ask ollama` or `--ask deepseek` asks each line that you type, without the interface. With a folder after it, the model may list, read and search the files there, except those that Git ignores. What it finds is sent to the server without asking. If the server is away, it is asked again for 10 minutes. `Ctrl+C` stops a question, and its finished steps go with the next.

`--boxes NAME,...` opens [toolboxes](toolboxes.md), and `--offer NAME,...` lets the model open them. With `external-llm` or `web`, yoke asks in the terminal before anything is sent: `w` or `r`, and `Enter`. Without a terminal, it refuses. A box that runs programs of the model runs them without a question, as you named it. `--prompt FILE` replaces the system prompt by the text of a file.
