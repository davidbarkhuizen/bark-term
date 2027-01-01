# Starting yoke

```
yoke                # open the last workspace or file again
yoke FILE...        # edit one or more files
yoke FOLDER         # open a workspace
```

Without a file or folder, yoke opens the workspace that you had open last, or without one the last file. `Ctrl+N` gives you an empty file. Messages for `git commit`, temporary files and yoke's settings do not count. The path is kept in `~/.local/state/yoke/last-location`: delete that file to forget it.

A file that does not exist is created when you save, with the folders that it needs if it is in the workspace. Put `--` before a name that starts with a dash. `yoke --help` lists the other options.

yoke colours Rust, Python, JavaScript, TypeScript, JSON, TOML, YAML, HTML, CSS, shell and Markdown, going by the file's extension. It reads and writes UTF-8. Text in another encoding opens read-only, unless you run **Edit Read-Only File Anyway** from the palette, which loses the bytes that are not valid. A file that looks binary opens only after asking.

It is developed for [Ptyxis](https://gitlab.gnome.org/chergert/ptyxis) and tmux, locally and over SSH. To check another terminal, run `yoke --check`.
