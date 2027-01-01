# Settings

Run **Open Settings** or **Open Key Bindings** from the palette. Changes apply when you save the file. They are `settings.toml` and `keys.toml`, in `~/.config/yoke/`.

`settings.toml` is created at the first start and lists every setting: the theme, soft wrap, the width of a tab, the indentation, the line ends of copied text, and whether the workspace tree shows `.git`. **Turn Soft Wrap On or Off**, **Change Theme**, **Copy with Linux or Windows Line Ends** and **Workspace Tree: Show or Hide .git** change the file too, and nothing else in it. A change to the file, by you or by another program, reaches every running yoke at once.

## Key bindings

`keys.toml` begins as a template that lists every command with its default keys. Name a command to change its keys; the others keep theirs:

```toml
save = ["ctrl+s", "f5"]
toggle-wrap = "alt+z"
redo = []              # no shortcut
```

## Themes

**Change Theme** in the palette lists the built-in themes and your own, and keeps the one you choose in the settings.

The setting `theme` is `"terminal"`, `"dark"`, `"light"`, or the name of a file in `~/.config/yoke/themes/`, without `.toml`. To make one, open a new file there, such as `~/.config/yoke/themes/mine.toml`. It begins as a template that lists everything you can change. This one changes three things in the dark theme:

```toml
base = "dark"

[screen]
selection = { bg = 24 }

[code]
comment = 108
keyword = { fg = 176, bold = true }
```

Language models have [settings of their own](../models/settings.md).
