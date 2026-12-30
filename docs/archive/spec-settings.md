# Settings file and themes

Agreed on 29 December 2026, for release 0.1, and built. "Today" means the code at `a9c349c`. As each part is built, its requirements move to section 4.7 of [the v0.1 specification](../spec-v0.1.md); this document keeps the details and the reasons.

## 1. Summary

| Wanted | What exists already |
|---|---|
| A settings file from the start, which sets at least the theme | `~/.config/yoke/settings.toml` is read at the start if it exists. It is only written when the user runs Open Settings and saves |
| Settings changed in the app are kept | Turn Soft Wrap On or Off is the only such command. Its effect is lost on exit, and also when the settings file is saved in a tab |
| Soft wrap is on by default | It is off |
| Colours belong to the theme, not to the settings | The `theme` setting names one of three built-in themes: `terminal`, `dark` and `light` |
| Selected colours of a theme can be overridden | Not possible: the themes are constants in the program |

Three points shape the design:

1. **`cargo install` cannot create a settings file.** It copies the program and runs nothing afterwards. The first start is the earliest moment that works for every way of installing.
2. **The settings file belongs to the user.** A change made in the app must touch one value, and keep the comments, order and other settings.
3. **The file can change in other ways at the same time**: in a tab, in another yoke, or in another program.

## 2. Requirements

| ID | Requirement |
|---|---|
| CONF-3 | *(changed)* The `theme` setting names a built-in theme (`terminal`, `dark`, `light`) or one of the user's own. Colours are set only in themes |
| CONF-4 | If there is no settings file when the editor starts, it creates one that sets every setting to its default, including the theme |
| CONF-5 | A setting changed by a command in the app is also changed in the settings file. Nothing else in the file changes |
| CONF-6 | A theme file overrides selected colours of a built-in theme |
| CONF-7 | A command chooses the theme |
| CONF-8 | Soft wrap is on by default |
| CONF-9 | When the settings file changes on disk, every running editor applies it at once |

CONF-7 was not asked for. It is here because soft wrap is otherwise the only setting that the app can change.

## 3. The defaults (CONF-4, CONF-8)

The new file has these settings, each with a comment, as in the template that Open Settings offers today. Only `soft-wrap` has a new default:

```toml
theme = "terminal"
soft-wrap = true
tab-width = 4
indent = 4
```

Later came `copy-line-ends = "linux"`, with a command of its own: see [line ends and copying](spec-clipboard.md).

**Creating it**

- It happens when the editor starts, not for `--help`, `--version`, `--check` or `--search`.
- It goes in `$XDG_CONFIG_HOME/yoke/` if that is set, and otherwise in `~/.config/yoke/`, as now. The folder is created too.
- An existing file is never replaced, even if it is empty or invalid. The file appears complete or not at all, also if two editors start together. If the path is a symbolic link whose target is missing, for example because a disk with dotfiles is not mounted, nothing is created.
- If it is created, the editor says nothing. If it cannot be, for example in a read-only home folder, the editor starts with the defaults and also says nothing. Changing a setting later gives the reason (section 5).
- If the file is deleted, the next start creates it again.
- `keys.toml` is not created. It is needed only to change a shortcut, and Open Key Bindings offers a full list.

A file that lists every default also fixes them: if a later version changes a default, existing users keep the old value.

**Soft wrap**

- It breaks lines between words where it can. The setting keeps its name, `soft-wrap`.
- `Up`, `Down`, `Page Up` and `Page Down` then move by rows on screen, not by lines in the file. This is how wrapping works today.
- Anyone with a settings file that says `soft-wrap = false` keeps that. One that does not mention it gets the new default.

## 4. A gap to fix first

A settings or key bindings file that exists but cannot be read, or is not UTF-8, is treated as if it were missing: the editor uses the defaults without a message (`main.rs`, where the error is dropped). CONF-2 asks for one. The editor should say `default settings used: ` and the reason, as it does for a file with a mistake in it.

## 5. Keeping changes made in the app (CONF-5)

This covers Turn Soft Wrap On or Off, and Change Theme (section 7).

1. The change takes effect at once, as it does today.
2. The disk thread then reads the file, changes the one value and saves it with the function that saves every other file, so permissions are kept. The path is resolved first, so a settings file that is a symbolic link, as in many dotfile set-ups, stays one.
3. Quitting waits up to 2 seconds for a change that is still being written. A stuck disk or a failed write never prevents quitting; the change is then lost without a message. When the terminal closes or the program is told to stop (`SIGHUP`, `SIGTERM`), it does not wait.

This means that turning soft wrap off to look at one wide table turns it off in every open yoke, and in later sessions, until it is turned on again.

| Situation | What happens |
|---|---|
| The setting is not in the file | It is added on a line after the last setting, or at the top if there is none, with the file's own kind of line ending |
| The file does not exist | It is created as in section 3, but with the settings now in use and the new value. Defaults would otherwise replace the other settings in every running editor |
| The file is not valid: not TOML, not UTF-8, or with an unknown setting or a bad value | It is left alone: `soft wrap on, but not kept: line 3: …`. Writing to it would look like success, but the whole file would be refused at the next start |
| The file cannot be written, or the disk thread has failed | The same, with the reason |
| The file is open in a tab without unsaved changes | The tab is checked as soon as the write is done, without waiting for the watcher, and reloads. For the settings file this gives no message, so that `soft wrap on` stays |
| The file is open in a tab with unsaved changes | The file is left alone, so that the two do not conflict: `soft wrap on, but not kept: settings.toml has unsaved changes` |
| The file changes between reading and writing it | It is read and changed again, up to three times. After that: `soft wrap on, but not kept: changed on disk`. As only one value is written, two editors do not undo each other's changes to different settings, unless both write within the instant between the last check and the rename |

What does **not** write to the file: showing or hiding the project pane, its width, the preview and its edge, and the switches in the find bar. These are not settings.

One wrong name or value in the file makes the whole file invalid, as today. Applying the rest would hide mistakes.

### Changes made elsewhere (CONF-9)

Another yoke, another program, or a tool that manages dotfiles may change the file.

- Each editor watches the settings file for as long as it runs, with the watcher it has for open files. It reads the file 100 ms after a change, as other programs may still be writing.
- What is read is compared with what the file said before, not with the settings in use. Only the settings whose value changed in the file are applied. A change that could not be kept therefore stays in use until its own setting changes in the file, and an edit to a comment does nothing.
- A read that was asked for before the latest change in the app is out of date. Its result is dropped, and the file is read again after the change is written.
- The message `settings applied from the file` appears only if the status bar has no other message, as it could hide something important such as `NOT saved`. An editor's own changes give no message.
- If the file is invalid or cannot be read, the last valid settings stay, always with a message (CONF-2).
- If the file is deleted, nothing changes until the next start.
- A new `indent` applies to files opened from then on, as today.
- If the settings file is a symbolic link, the file it points to is watched. Pointing the link elsewhere is noticed only at the next start.
- A folder that could not be watched is tried again whenever the list of watched files is sent: at the start, when a tab is opened, closed or renamed, and after a setting is written.
- Where watching is not possible, as on some network disks, the change applies at the next start.

`keys.toml` is not watched. It applies when saved in the editor, and at the next start.

## 6. Theme files (CONF-6)

A theme is a file in `~/.config/yoke/themes/`, and its name without `.toml` is the name of the theme. `themes/mine.toml`:

```toml
# Everything not listed here comes from this built-in theme.
base = "dark"

[screen]
selection = { bg = 24 }
dim = 240

[code]
comment = 108
keyword = { fg = 176, bold = true }
```

and in `settings.toml`:

```toml
theme = "mine"
```

**Names.** They follow the parts that the program has now, some of which are used in several places:

| `[screen]` | Used for |
|---|---|
| `text` | Ordinary text and the background, in the text, the project pane, the search results, the right-click menu and what is typed in prompts |
| `dim` | Line numbers, borders, and quieter parts of the preview |
| `current-number` | The number of the current line, and the labels of prompts |
| `current-line` | The current line |
| `selection` | Selected text. Extra cursors are shown by reversing the colours under them, which a theme does not change |
| `found` | Search matches |
| `bar` | The status bar, the tab bar and its marker, tabs that are not in front, the handles of scroll bars, questions, and lists such as the palette |
| `current-tab` | The tab in front |
| `chosen` | The chosen row of a list, and the chosen link in the preview |
| `code` | Code in the preview |
| `removed`, `added` | Lines in a change that a language model proposes |

`[code]` has the eleven kinds that the highlighter tells apart: `comment`, `constant`, `emphasis`, `function`, `heading`, `keyword`, `link`, `property`, `string`, `strong` and `type`. The preview also uses `heading`, `emphasis`, `strong` and `link`.

**Values.** A colour alone sets the text colour. A table can set `fg`, `bg`, `bold`, `italic`, `underline` and `reversed`; whatever it leaves out comes from the base theme, and `false` turns off what the base turns on. Comments, for example, are italic in every built-in theme.

Two rules keep the result from being surprising:

- `reversed` is turned off if `fg` or `bg` is given without it. In the `terminal` theme, `bar` and `chosen` are only reversed, so `bar = { bg = 24 }` would otherwise colour the text and not the bar.
- If `text` is given a `bg`, then `dim`, `current-number` and `current-tab` use it too, unless they are given their own. In `dark` and `light` they have a copy of the background, and would otherwise leave patches of the old one.

**Colours.** A number from 0 to 255 is a colour of the 256-colour palette. The terminal's own 16 colours have names: `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan` and `white`, and each of these with `bright-` in front. They are the same colours as the numbers 0 to 15. `"default"` is the terminal's default text or background colour. Exact RGB values are not accepted, as v0.1 does not use 24-bit colour.

**Rules**

- `base` must be a built-in theme, so themes cannot refer to each other in a circle. Without it, the base is `terminal`.
- A theme file cannot have the name of a built-in theme. The built-in one is used, and saving such a file in the editor says so.
- A name must be a plain file name, without `/`, and not start with a dot.
- A missing or invalid theme gives a message that names the theme and the problem, and the last valid theme stays in use, as in CONF-2. At the start, that is `terminal`. The other settings still apply.
- The theme that the settings name is watched like the settings file, also while its file is missing or invalid. Repairing it therefore applies it, in every running editor. Saving it in the editor applies it at once.
- Loading a theme needs the disk, so the message on saving comes when that is done: `saved and applied`, or `saved, but not applied: ` and the reason. If themes finish loading out of order, only the one that was asked for last counts.
- Opening a theme file that does not exist yet creates the `themes` folder, so that it can be saved, and offers a template. This is based on `dark`, and lists every name with its value there, commented out.

Headings in the preview, and some labels, add bold or underline of their own to these styles. A theme cannot turn those off, as they show the level of a heading.

## 7. Choosing a theme (CONF-7)

**Change Theme** in the palette lists the built-in themes and then the user's own, and marks the one that the settings name. `Enter` loads the chosen one. If it is valid, it is applied and kept (section 5); if not, a message says why and nothing changes. `Esc` changes nothing. There is no default shortcut. It uses the same list as Recover Unsaved Text, so typing narrows it down. Keys typed before the list appears wait for it, so that they do not end up in the text.

## 8. Changes to the code

| Where | Change |
|---|---|
| `config.rs` | The new default; create the file; change one value in a text; read theme files. The settings hold the theme's name, as looking up a user's theme needs the disk |
| `main.rs` | Create the file, report files that cannot be read, load the theme |
| `disk.rs` | Jobs to read the settings, to change one, to list themes, and to load one. Finish before quitting. Try again to watch a folder that did not exist |
| `app.rs` | One home for soft wrap: today there is both `App::wrap` and `Settings::soft_wrap`. Send changes to the disk thread and wait for them on quitting. Watch the file and apply it. Change Theme |
| `yoke-tui/theme.rs` | Hold a whole style for each kind of code. Today it holds only a palette number, and bold, italic and underline are fixed in `Theme::kind` |
| `command.rs`, `prompt.rs` | Change Theme and its action |
| README, `docs/checks.md`, `docs/spec-v0.1.md`, settings template | Describe the new behaviour |

There is no new dependency. The `toml` library cannot write a file and keep its comments, but it says where each value is in the text. Only those characters are replaced, so comments, layout and line endings stay as they were.

## 9. Tests

**Settings file**

- The first start creates the file, in a real pseudo-terminal. A second start leaves it alone, and so do an empty file, an invalid one, and a link whose target is missing. An unwritable folder does not stop the editor from starting.
- A file that cannot be read gives a message.
- Soft wrap is on without a settings file, and off if the file says so.
- Changing a setting keeps comments (also on the same line), order, line endings, permissions, a symbolic link and a hard link.
- Each row of the table in section 5. After the file is deleted, the other settings in use survive.
- A change made just before quitting is kept, in a real pseudo-terminal. Quitting ends when the disk is stuck.
- A change by another program applies, and only what changed. An invalid file gives a message and changes nothing. An editor's own change gives no second message, and another message is not replaced.
- A read asked for before a change does not undo it. A change that was not kept survives an edit to a comment.
- Two editors that share a file end up with each other's changes.

**Themes**

- A theme file overrides only what it lists, for each base; every name in section 6 has an effect. The two rules on reversed colours and backgrounds hold.
- Mistakes are explained, and the last valid theme stays. Repairing a broken or missing theme applies it.
- A theme file can be saved when there is no `themes` folder yet.
- Change Theme applies and keeps the choice, and refuses an invalid theme.

**Wrapping by default, tried on 29 December.** In a scratch copy with only the default changed, all 101 tests of the `yoke` crate passed, so none of them depends on it. The speed targets were measured with wrapping off, and must be measured again with `tools/measure.py`.

By hand: open a source file with a theme of one's own in Ptyxis and in tmux.

## 10. Decisions

Agreed:

- Settings stay in TOML, and do not deal with colours. The theme decides those.
- A settings file is created, and sets at least the theme.
- Settings changed in the app are written to it.
- Soft wrap is on by default.

| | Question | Decision |
|---|---|---|
| 1 | Create the file at the first start, as installing cannot do it? | **Yes** |
| 2 | List all the settings in it, or only the theme? | **All.** The file then shows what can be changed. The cost is that later changes to defaults do not reach existing users |
| 3 | Add theme files? | **Yes.** With colours kept out of the settings, this is how to override them |
| 4 | Add Change Theme? | **Yes.** Otherwise soft wrap is the only setting that the app can change |
| 5 | Should another running yoke take over a changed setting at once? | **Yes** |

Not proposed: settings for each project, exact RGB colours, separate themes by time of day, or importing themes from other editors.

## 11. Suggested order

Three pull requests, each useful alone:

1. The settings file: soft wrap on by default, creating the file, keeping changes, applying changes made elsewhere, and the gap in section 4. **Built.**
2. Theme files. **Built.**
3. Change Theme. **Built.**
