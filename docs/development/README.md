# Development

The code is a Cargo workspace, with these folders in `crates/`. The package in `yoke` is called `yoke-interface`; the others are called what their folders are.

| Folder | Holds |
|---|---|
| `yoke` | The program: tabs, commands, prompts, settings and dialogs |
| `yoke-core` | The text buffer, with cursors, undo and searching |
| `yoke-workspace` | Loading and saving files, recovery copies, the workspace tree and workspace search |
| `yoke-syntax` | Syntax highlighting and reading Markdown |
| `yoke-tui` | The terminal: input, drawing, themes and the clipboard |
| `yoke-llm` | Talking to Ollama and DeepSeek |
| `yoke-test` | What the tests of several crates have in common. It is not in the program |

These are the checks that CI runs, besides building with the oldest supported Rust and checking the dependencies with `cargo deny`:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 tools/test_tool_servers_from.py
python3 tools/check_links.py
```

After `cargo build --release`, `python3 tools/measure.py` measures speed and memory. `yoke --search PATTERN PATH` times a search of a file or folder. `python3 tools/package.py` builds a release archive. A program built on Ubuntu 24.04 needs glibc 2.39 or newer.

[Architecture](../architecture.md) says how it all fits together, and [the checks](../checks.md) what was tested, and how.
