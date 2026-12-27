# glyphed

A lightweight, fast text editor for the Linux terminal, written in Rust. It works like a desktop editor: type to insert, `Shift` and the arrows to select, `Ctrl+S` to save.

Status: in development. Editing, saving, tabs, settings and recovery of unsaved text work. Find and replace, the project tree and the Markdown preview are still to come.

```
cargo install --path crates/glyphed
glyphed FILE
```

It is developed for [Ptyxis](https://gitlab.gnome.org/chergert/ptyxis) and tmux, locally and over SSH. To check another terminal, run `glyphed --check`.

## Main shortcuts

| Keys | Action |
|---|---|
| `Ctrl+P` | Command palette: every action, with its shortcut |
| `Ctrl+N`, `Ctrl+O`, `Ctrl+S`, `Alt+S` | New, open, save, save as |
| `Alt+Left`, `Alt+Right` | Change tab |
| `Ctrl+W`, `Ctrl+Q` | Close tab, quit |
| `Ctrl+Z`, `Ctrl+Y` | Undo, redo |
| `Ctrl+X`, `Ctrl+C`, `Ctrl+V` | Cut, copy, paste |
| `Ctrl+D` | Select the word, then add the next match |
| `Alt+Up`, `Alt+Down` | Add a cursor above or below |
| `Esc` | Close a prompt, or return to one cursor |
| `Ctrl+G` | Go to a line, or `line:column` |

Holding `Shift` while using the mouse gives you the terminal's own selection.

## Settings

Run **Open Settings** or **Open Key Bindings** from the palette. Each file lists its defaults, and changes apply when you save it. They are kept in `~/.config/glyphed/`.

## Unsaved text

Unsaved text is copied to `~/.local/state/glyphed/` within about a second of the last edit, readable only by you. If the editor is killed or a connection drops, glyphed offers the copy when you open the file again. Text that never had a file is under **Recover Unsaved Text** in the palette.

## Copying over SSH

glyphed sends copied text to your terminal with the OSC 52 sequence. Ptyxis ignores it, so there use `Shift` and the mouse to select, then the terminal's own copy command. If your terminal does accept it and you use tmux, add this to `~/.tmux.conf`:

```
set -g set-clipboard on
```

To paste from your desktop, use the terminal's own paste command.

## More

- [Specification](docs/spec-v0.1.md)
- [Prototype results](docs/m0-results.md)
