# bark-term

A lightweight, fast text editor for the Linux terminal, written in Rust. It works like a desktop editor: type to insert, `Shift` and the arrows to select, `Ctrl+S` to save.

Status: every feature in the [specification](docs/spec-v0.1.md) works. Version 0.1 is not released yet: we are still [checking it](docs/checks.md) in daily use.

```
cargo install --path crates/bark-term
bark-term FILE      # edit a file
bark-term FOLDER    # open a project
```

It is developed for [Ptyxis](https://gitlab.gnome.org/chergert/ptyxis) and tmux, locally and over SSH. To check another terminal, run `bark-term --check`.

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
| `Ctrl+F`, `Ctrl+R` | Find, replace in this file. `F3` and `F2` go to the next and previous match, and `Alt+A` replaces all |
| `Alt+C`, `Alt+W`, `Alt+X` | Find with matching case, whole words, or a regular expression |
| `Alt+F`, `Alt+R` | Find, replace in the whole project |
| `F6` | Show or hide the project tree |
| `F8` | Show or hide the Markdown preview |
| `F9` | Move between the text, the tree, the preview and the search results |

Holding `Shift` while using the mouse gives you the terminal's own selection.

## Projects

In the tree, `Enter` opens a file or folder and `Delete` moves it to the trash. New files, new folders and renaming are in the palette, under **Project Tree**.

Project search covers the files that Git would track, and uses the unsaved text of open files. When replacing, every change is shown first; `Space` leaves out a match or a file. Files that are open are changed but not saved, so you can undo. Other files are saved at once and cannot be undone.

## Markdown preview

`F8` shows the preview beside the text, or in place of it if the window is narrow. It follows the text as you type and scroll. Press `F9` to move to it, then `Tab` to choose a link and `Enter` to open it. Web links open in the browser; over SSH, their address is shown instead.

Images, diagrams, mathematics and HTML blocks appear as labels such as `[image: A cat (cat.png)]`.

## Settings

Run **Open Settings** or **Open Key Bindings** from the palette. Each file lists its defaults, and changes apply when you save it. They are kept in `~/.config/bark-term/`.

## Unsaved text

Unsaved text is copied to `~/.local/state/bark-term/` within about a second of the last edit, readable only by you. If the editor is killed or a connection drops, bark-term offers the copy when you open the file again. Text that never had a file is under **Recover Unsaved Text** in the palette.

## Copying over SSH

bark-term sends copied text to your terminal with the OSC 52 sequence. Ptyxis ignores it, so there use `Shift` and the mouse to select, then the terminal's own copy command. If your terminal does accept it and you use tmux, add this to `~/.tmux.conf`:

```
set -g set-clipboard on
```

To paste from your desktop, use the terminal's own paste command.

## More

- [Specification](docs/spec-v0.1.md)
- [Prototype results](docs/m0-results.md)

## Development

`cargo test --workspace` runs the tests, `tools/measure.py` measures speed and memory, and `tools/package.py` builds a release archive. A program built on Ubuntu 24.04 needs glibc 2.39 or newer.
