# An icon and a launcher for yoke on Ubuntu

Ordered by the owner on 31 December 2026, and built as proposed here.

Each statement says where it comes from:

- **[tested]**: seen on Ubuntu 26.04.1, with GNOME Shell 50.1, Ptyxis 50.1-1ubuntu2, xdg-terminal-exec 0.14.0 and GLib 2.88. Windows were tested in a separate GNOME Shell without a screen, with its own home folder and a small stand-in program in place of yoke. See [How this was tested](#how-this-was-tested).
- **[read]**: from a specification, documentation or source code, linked at the end.

## 1. Recommendation

1. **Add two commands to yoke:** `yoke --install-desktop` and `yoke --remove-desktop`. The first writes one launcher and one icon into the user's own folders. It needs no root and no download. It works the same for the archive and for `cargo install`.
2. **With Ptyxis, start yoke in a Ptyxis of its own, under yoke's own name.** Then the window has yoke's icon and its own entry in the dock. [tested]
3. **Without Ptyxis, write `Terminal=true`.** yoke is then in the app grid with its icon, but its window belongs to the terminal.
4. **Offer yoke for `text/plain` and `inode/directory`, and no other type.** Then it is in "Open With" for text files and folders, and does not become the default by being installed. [tested]
5. **One SVG icon**, built into the program.

## 2. The proposed files

`/home/USER/.local/bin/yoke` stands for the full path of the program, which the command fills in.

### With Ptyxis

`~/.local/share/applications/io.github.davidbarkhuizen.yoke.desktop`

```ini
[Desktop Entry]
Type=Application
Version=1.5
Name=yoke
GenericName=Text Editor
Comment=Work on the files of a folder, together with a language model
Exec=ptyxis -s --gapplication-app-id=io.github.davidbarkhuizen.yoke -- "/home/USER/.local/bin/yoke" -- %F
TryExec=/home/USER/.local/bin/yoke
Icon=io.github.davidbarkhuizen.yoke
Terminal=false
StartupNotify=false
Categories=Utility;TextEditor;
Keywords=text;editor;markdown;workspace;llm;
MimeType=text/plain;inode/directory;
```

### Without Ptyxis

The same, but for two lines:

```ini
Exec="/home/USER/.local/bin/yoke" -- %F
Terminal=true
```

`desktop-file-validate` accepts both without a message. [tested]

### The icon

`~/.local/share/icons/hicolor/scalable/apps/io.github.davidbarkhuizen.yoke.svg`

## 3. Reasons

### The terminal

**`Terminal=true` uses Ptyxis on this Ubuntu.** GLib looks for `xdg-terminal-exec` first, then for a fixed list of terminals, which has `gnome-terminal` but not Ptyxis. [read: GLib source] `xdg-terminal-exec` reads lists of terminals. Ubuntu's list names `org.gnome.Ptyxis.desktop:new-window`. [tested] A user changes it in the terminal's preferences, or in `~/.config/ubuntu-xdg-terminals.list`. This holds for Ubuntu 25.04 and later. [read: Ubuntu docs]

**On Ubuntu 24.04** `xdg-terminal-exec` is an old version in universe. [read: Launchpad] Without it, GLib's list leads to `gnome-terminal`. Not tested there.

**`Terminal=true` always gives the terminal's icon with Ptyxis.** The window called itself `org.gnome.Ptyxis`, and GNOME Shell counted it as Terminal. [tested]

**So the launcher names Ptyxis.** With the `Exec` line above, the window called itself by yoke's name, and GNOME Shell matched it to yoke's launcher, with its name and icon. [tested] `-s` starts a Ptyxis of its own. Ptyxis accepts another name only in that mode. [read: Ptyxis source] A window without `-s` but with a command after `--` had the same result. [tested] `-s` says plainly what is meant.

**Going through `xdg-terminal-exec --app-id=…` would be better, but fails today.** It would keep the user's choice of terminal. Ubuntu's list adds `--new-window`, which turns off the mode that accepts a name. Ptyxis then ends with `Unknown option --gapplication-app-id`, and no window opens. [tested] With a list that says only `org.gnome.Ptyxis.desktop`, it works. [tested] It is worth reporting to Ubuntu or Ptyxis, and worth another look later.

### The path

**Use the full path.** The specification says that a bare name is looked up in the `PATH` of the desktop, not of the shell. [read]

- On the test machine the session has both `~/.local/bin` and `~/.cargo/bin` in its `PATH`. They come from `~/.profile`. [tested]
- That file adds `~/.local/bin` only if the folder exists at login. [tested: read in the file] Someone who creates the folder during the installation has it in `PATH` only after the next login.
- If `Exec` names a program that cannot be found, GLib does not load the launcher at all, and it does not say why. [tested]

`TryExec` hides the launcher when yoke has been deleted. [read] It takes the path without quotation marks. The path in `Exec` has them, for folders with spaces.

### The dock

- GNOME Shell compares the name of the window (`app_id` on Wayland) with `StartupWMClass`, and then with the names of the launcher files. [read: GNOME Shell source] As the file has the same name, `StartupWMClass` is not needed. [tested]
- Several yoke windows are one entry in the dock. Five windows all matched the same launcher. [tested]
- The name needs a dot in it to be valid for GTK. [read] So it cannot be just `yoke`.
- `StartupWMClass=org.gnome.Ptyxis` must never be written: other terminal windows could then appear as yoke.

### The icon

- **Format.** One SVG in `hicolor/scalable/apps` is enough for GNOME. The specification asks for a PNG of 48×48 as the minimum, and says that support for SVG is optional. [read] Ptyxis itself installs only SVG files. [tested] So a PNG is left out.
- **Symbolic.** GNOME also wants a version in one colour, in `hicolor/symbolic/apps`, with `-symbolic` in the name. [read] It is not needed for the grid or the dock. Leave it out at first.
- **Cache.** The user's folder normally has no `icon-theme.cache`, and needs none: a lookup found the icon without it. [tested] The specification says to update the time of the top folder, so that programs look again. [read] The command should do that.
- **Size.** GNOME draws app icons on 128×128 without filling it, with simple shapes and a darker edge at the bottom. [read]

**The drawing** is a white lower-case gamma, which looks like a y, on a green tile: `crates/yoke/src/launcher/yoke.svg`. It can still be read at 16 pixels.

### Files and folders

**`%F`, not `%U`.** `%F` gives paths, and all chosen files at once. `%U` may give addresses such as `file://`, which yoke does not read. [read] Two items, one with a space in its name, arrived whole and in one window. [tested] The `--` before `%F` protects file names that begin with a dash. yoke knows it, also with no file after it. [read: yoke's source]

**Folders.** yoke opens a folder as its workspace, so `inode/directory` makes sense. It has one workspace. If several folders are chosen, they open one after the other, and the last one stays. [read: yoke's source]

**The default does not change by installing.** On Ubuntu, lists of the system name Text Editor for `text/plain` and Files for `inode/directory`. With the proposed two types, these stayed the default, and so did Text Editor for Markdown, Rust, TOML, JSON, CSV, HTML and shell scripts. yoke was offered for all of these, as they are kinds of plain text. [tested]

**More types would break this.** With `text/markdown`, `application/toml` and `text/rust` added, yoke became the default for these three at once. No list names a default for them, so the program that claims the exact type wins. [tested] So the short `MimeType` line is a rule, and a test should hold it.

Three limits remain:

- A user can make yoke the default with the switch in "Open With". That is their choice. The command itself must never write `mimeapps.list` or call `xdg-mime default`.
- Some programs record which program was *last used* for a type. After that, yoke was the default for Markdown and TOML, though not for plain text or folders. [tested, by calling GLib directly] In the source of Files 50 that was read, choosing a program sets it only with the switch on. [read] GTK's older dialog contains the call that records the last use. [tested: it is in the library] This is so for every editor. Only leaving out `MimeType` would make it less likely.
- On a desktop without a list of defaults, yoke could become the default if it is the only editor. Not tested.

An empty file has a type of its own, `application/x-zerosize`, and yoke is not offered for it. Leave it so.

**The cache.** yoke was offered in "Open With" only after `update-desktop-database` had run on the user's folder. [tested] The command runs it if it is there, and says so if not. The launcher itself works without it.

**The working folder** is the home folder when yoke is started from the grid or the dock: GNOME Shell itself runs there. [tested] yoke then begins with an empty file and no workspace, and `Ctrl+O` begins at home. That is fine. `Path=` could name another folder, but no other one is right for everybody.

### Installing

| Way | For | Against |
|---|---|---|
| Files in the archive, with instructions | No code | The user has to put the path in by hand. Nothing for `cargo install`, which installs programs only |
| A script in the archive | Little code | Nothing for `cargo install`, and one more file to look after |
| **`yoke --install-desktop`** | Same for everybody. Knows its own path. Can see if Ptyxis is there | A little code and an SVG in the program |
| A `.deb` | The usual way on Ubuntu. Removes itself cleanly | Needs root, a build and a place to publish. No updates without an archive of packages. Nothing for `cargo install` |

**The command is recommended.** It should add a few kilobytes at most. The program has 9.2 MB today, so it stays under 10 MB.

What it does:

1. Take its own full path. Refuse a path that a launcher cannot hold, such as one with a line break or `=`. If there is a `%` in it and no Ptyxis, `env` goes first, as GLib looks for the first program before it makes one `%` of two. [tested]
2. Look for `ptyxis` in `PATH`, and choose one of the two forms.
3. Write the launcher and the icon under `$XDG_DATA_HOME`, or `~/.local/share` if it is not set.
4. Run `update-desktop-database` on that folder, if it is there.
5. Print each file that it wrote.

It asks nothing, and touches nothing else: no defaults, no dock, no settings.

**To update:** replace the program as today. The launcher points to the same path and needs no change. Run the command again if yoke has moved, if Ptyxis was installed or removed, or if the release notes say that the icon is new. It replaces its own two files.

**To remove:** `yoke --remove-desktop` deletes the two files and runs `update-desktop-database` again. Do it before deleting yoke. If yoke went first, `TryExec` hides the launcher, and the README names the two files.

In the README, after the installation:

```
yoke --install-desktop     # an icon among your apps, and "Open With" in Files
yoke --remove-desktop      # takes both away again
```

## 4. What is not possible

- **An own icon in every terminal.** The window belongs to the terminal, and yoke cannot name it from inside. No escape sequence for this is known to us. Each terminal needs its own option, and some have none.
- **An own icon when yoke is started by typing `yoke`.** It is then in a normal terminal window, and stays there.
- **An own icon with `Terminal=true` and Ptyxis.** See above.
- **Following the user's default terminal and having an own icon**, on Ubuntu 26.04 as delivered. See above.
- **Opening a file in a yoke that already runs.** Each start is a new yoke in a new window. That would be a separate feature.
- **Installing the launcher through `cargo install`.** It installs programs only. [read]
- **A promise that yoke never becomes the default.** It holds for installing. It does not hold for what the user or other programs do later.

## 5. How to test it

**Automatic**, in the project's tests, with a temporary folder as `XDG_DATA_HOME`:

- The command writes exactly two files, and removing leaves none. Running it twice changes nothing.
- `MimeType` is exactly `text/plain;inode/directory;`. The test says why.
- `mimeapps.list` is never created or changed.
- The path is right with a space, `"`, `$`, `%` and a backslash in it.
- Both forms: with and without a `ptyxis` in `PATH`.
- `desktop-file-validate` accepts both. It is in the package `desktop-file-utils`, which the CI has to install.
- The SVG is well-formed XML, and its size stays under 4 KB.

**By hand**, once for a release that changes any of this:

1. Install, and find yoke in the app grid with its icon.
2. Start it. The dock shows yoke's icon, not the terminal's. Pin it, quit, and start it from there.
3. Start two. The dock shows one entry with two windows.
4. In Files, open a text file, two files, a folder, and a file with a space in its name with yoke.
5. Double-click a `.txt`, a `.md` and a `.toml` file. They open where they did before.
6. Do it again with a new user who had no `~/.local/bin` before.
7. Look at the icon in light and dark, and in the smallest list.
8. Quit with unsaved text, and close the window with unsaved text. yoke asks, or keeps a copy.
9. Remove it. The icon is gone.
10. Install without Ptyxis, on Ubuntu 24.04: yoke starts in the default terminal.

## 6. Decided by the owner

1. An own icon in the dock, tied to Ptyxis where it is there.
2. Commands in yoke, not files in the archive.
3. yoke is offered in "Open With", for the two types only.
4. The name is `io.github.davidbarkhuizen.yoke`.
5. The icon is a lower-case gamma, white on green.

## How this was tested

A second GNOME Shell ran without a screen (`--headless`), with its own home folder, message buses and settings. A small extension wrote down which app the Shell saw behind each window. Launchers were started with `gio launch`. The questions about defaults were asked through GLib, with an empty home folder and the lists of the system.

What this does not show:

- The dock and the app grid were not looked at. The Shell's own answer to "which app is this window" was.
- Files was not clicked through.
- yoke itself was not started.
- That session had no systemd, which Ptyxis uses to start programs. A small replacement for `systemd-run` stood in.
- The form with quotation marks was started by GLib later, with odd characters in the path, but not through Ptyxis.

## Sources

Specifications:

- Desktop Entry: [keys](https://specifications.freedesktop.org/desktop-entry/latest/recognized-keys.html), [the Exec key](https://specifications.freedesktop.org/desktop-entry/latest/exec-variables.html)
- [Icon Theme](https://specifications.freedesktop.org/icon-theme/latest/)
- MIME applications: [defaults](https://specifications.freedesktop.org/mime-apps/latest/default.html), [associations](https://specifications.freedesktop.org/mime-apps/latest/associations.html)
- [xdg-terminal-exec and the proposed Default Terminal specification](https://github.com/Vladimir-csp/xdg-terminal-exec). It is still a proposal.

GNOME:

- [App icons](https://developer.gnome.org/hig/guidelines/app-icons.html)
- [Application ID](https://developer.gnome.org/documentation/tutorials/application-id.html)
- GLib 2.88.0, [gdesktopappinfo.c](https://gitlab.gnome.org/GNOME/glib/-/blob/2.88.0/gio/gdesktopappinfo.c): the list of terminals, and `TryExec`
- GNOME Shell 50.1, [shell-window-tracker.c](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/50.1/src/shell-window-tracker.c): how a window finds its app
- Files 50.2.2, [nautilus-app-chooser.c](https://gitlab.gnome.org/GNOME/nautilus/-/blob/50.2.2/src/nautilus-app-chooser.c)
- Ptyxis 50.1, [main.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/main.c): `-s`, `--new-window` and the name

Ubuntu and Rust:

- [Change the default terminal](https://ubuntu.com/desktop/docs/en/26.04/how-to/change-the-default-terminal/)
- [Two windows when Vim is opened from the grid](https://bugs.launchpad.net/bugs/2143649), corrected in Ptyxis 50.1-1ubuntu1
- [xdg-terminal-exec in Ubuntu](https://launchpad.net/ubuntu/+source/xdg-terminal-exec)
- [cargo install](https://doc.rust-lang.org/cargo/commands/cargo-install.html)
