# yoke

A lightweight, fast, LLM-integrated work environment for the Linux terminal, written in Rust. Edit, search and preview the files of a workspace, and work on them together with a language model: on your own machine or network with Ollama, or with DeepSeek. Editing works as on the desktop: type to insert, `Shift` and the arrows to select, `Ctrl+S` to save.

## Quick install

yoke runs on Linux only. Download it, build it, or copy it from a machine that has it.

**Download.** For x86-64 with glibc 2.39 or newer (as in Ubuntu 24.04). `ldd --version` shows what you have.

```
curl -LO https://github.com/davidbarkhuizen/yoke/releases/download/v0.8.0/yoke-0.8.0-x86_64-linux.tar.gz
tar xzf yoke-0.8.0-x86_64-linux.tar.gz
mkdir -p ~/.local/bin
cp yoke-0.8.0-x86_64-linux/yoke ~/.local/bin/
```

**From GitHub.** This needs [Rust](https://rustup.rs) 1.96 or newer, git and a C compiler (`build-essential` on Debian and Ubuntu). It builds the newest code. Run it again to update. For the release, add `--tag v0.8.0`.

```
cargo install --locked --git https://github.com/davidbarkhuizen/yoke yoke-interface
```

The package is called `yoke-interface`, and the command is `yoke`. Do not run `cargo install yoke`: on crates.io that name belongs to another library. If you installed yoke while its package was still called `yoke`, run `cargo uninstall yoke` first.

**From a checkout**, to change the code as well:

```
git clone https://github.com/davidbarkhuizen/yoke
cd yoke
cargo install --locked --path crates/yoke
```

**By copying the program**, for a machine without Rust, such as a server. It is a single file. The other machine needs the same processor type and a glibc at least as new as the build needs: 2.39 (as in Ubuntu 24.04) if built on a current system. `ldd --version` shows what it has.

```
ssh HOST mkdir -p .local/bin
scp ~/.cargo/bin/yoke HOST:.local/bin/
```

To pass it on with its licences, `python3 tools/package.py` in a checkout makes an archive in `target/package`, for x86-64 only.

Then run `yoke --version`. If the command is not found, add `~/.cargo/bin` (or `~/.local/bin` if you downloaded or copied it) to your `PATH`. To remove it, run `cargo uninstall yoke-interface`, or delete the file you downloaded or copied. After an update, a yoke that is open stays the old one until you start it again.

**For an icon among your apps,** on a Linux desktop:

```
yoke --install-desktop
```

It also offers yoke under "Open With" for text files and folders, and does not change what opens them by default. With the terminal Ptyxis, as in Ubuntu since 25.10, yoke has its own icon in the dock. Otherwise its window has the icon of your terminal. Run it again if yoke has moved to another folder. `yoke --remove-desktop` takes it away: do that before you delete yoke.

To let a language model search the web and read PDF files, install [web-tool-service](https://github.com/davidbarkhuizen/web-tool-service) as well, and [turn it on](#tool-servers).

## Use

Status: every feature in the [specification](docs/spec.md) works, and so do [dialogs with language models](docs/archive/spec-llm-dialog.md). Version 0.1 was released on 30 December 2026, and on the same day 0.1.1, with small fixes, 0.1.2, with scroll bars and a movable edge for the preview, 0.1.3, with a movable edge for the workspace tree, 0.1.4, without the keys that moved these edges, 0.1.5, which can copy to browsers on GNOME, 0.1.6, with toolboxes for language models, 0.1.7, in which they can query another model, 0.1.8, which shows its version in the top left, and 0.1.9, which tells a model its name. 0.2.0 followed on 31 December, with [yolo mode](#yolo-mode) and with workspaces in place of projects: see [what to change](#from-01-to-02). 0.2.1, from the same day, lets a model create and replace files, and saves what you agree to. 0.2.2, also from that day, has a place for [a classifier](#a-classifier-in-place-of-you) that approves in place of you, with a stand-in until there is a real one. 0.2.3, again from that day, [exports dialogs](#copying-and-dialogs-from-before) as Markdown and HTML. 0.2.4, from that day too, lets a model search the web and read pages and PDF files, by [tool servers](#tool-servers). 0.2.5, again from that day, keeps the work of a model when it is interrupted, waits for a server that is away, and lets you set how many steps a question may have. 0.2.6, from that day as well, shows how much of the context a dialog fills in per cent, and marks what you wrote. 0.3.0, also from that day, lets a model move, delete and merge files. 0.4.0, again from that day, has [an icon for your apps](#quick-install). 0.4.1 marks what you write only in the box at the bottom, and no longer in the messages. 0.4.2 tells a model when a search shows only a part of a long line, and which arguments a tool has. 0.5.0 opens the last workspace or file again if you start it without one. 0.6.0 opens a new dialog with `Alt+Y` instead of `F4`. 0.7.0 asks another model through a tool server like any other, and can use servers that keep a state for a dialog. 0.8.0 asks once in each dialog before a tool server runs programs that the model has written. [The checks](docs/checks.md) say what was tested, and how.

```
yoke                # open the last workspace or file again
yoke FILE...        # edit one or more files
yoke FOLDER         # open a workspace
```

Without a file or folder, yoke opens the workspace that you had open last, or without one the last file. `Ctrl+N` gives you an empty file. Messages for `git commit`, temporary files and yoke's settings do not count. The path is kept in `~/.local/state/yoke/last-location`: delete that file to forget it.

A file that does not exist is created when you save, with the folders that it needs if it is in the workspace. Put `--` before a name that starts with a dash. `yoke --help` lists the other options.

yoke colours Rust, Python, JavaScript, TypeScript, JSON, TOML, YAML, HTML, CSS, shell and Markdown, going by the file's extension. It reads and writes UTF-8. Text in another encoding opens read-only, unless you run **Edit Read-Only File Anyway** from the palette, which loses the bytes that are not valid. A file that looks binary opens only after asking.

It is developed for [Ptyxis](https://gitlab.gnome.org/chergert/ptyxis) and tmux, locally and over SSH. To check another terminal, run `yoke --check`.

## Main shortcuts

| Keys | Action |
|---|---|
| `Ctrl+P` | Command palette: every action, with its shortcut |
| `Ctrl+N`, `Ctrl+O`, `Ctrl+S`, `Alt+S` | New, open, save, save as |
| `Alt+Left`, `Alt+Right` | Change tab |
| `Ctrl+W`, `Ctrl+Q` | Close tab, quit |
| `Ctrl+Z`, `Ctrl+Y` | Undo, redo |
| `Ctrl+X`, `Ctrl+C`, `Ctrl+V` | Cut, copy, paste |
| `Ctrl+A` | Select all |
| `Ctrl+D` | Select the word, then add the next match |
| `Alt+Up`, `Alt+Down` | Add a cursor above or below |
| `Esc` | Close a prompt, stop a reply in a dialog, return to the text, or return to one cursor |
| `Ctrl+G` | Go to a line, or `line:column` |
| `Ctrl+F`, `Ctrl+R` | Find, replace in this file. `F3` and `F2` go to the next and previous match, and `Alt+A` replaces all |
| `Alt+C`, `Alt+W`, `Alt+X` | Find with matching case, whole words, or a regular expression |
| `Alt+F`, `Alt+R` | Find, replace in the whole workspace |
| `F6` | Show or hide the workspace tree |
| `F8` | Show or hide the Markdown preview |
| `F9` | Move between the text, the tree, the preview or the messages of a dialog, and the search results |
| `Alt+Y` | New dialog with a language model |

Holding `Shift` while using the mouse gives you the terminal's own selection.

Right-click in the text for a menu with Cut, Copy, Paste and Select All, as far as they apply. Over SSH, yoke cannot see the clipboard of your own computer: use `Shift` and a right-click for the terminal's menu.

## Workspaces

A workspace is a folder that you open, with everything in it. It needs no file of its own, and no Git. If it is in a Git repository, search and the tools for models leave out what Git ignores.

In the tree, `Enter` opens a file or folder and `Delete` moves it to the trash. Drag a file or folder to another folder to move it; yoke asks first, as a move cannot be undone. Right-click for a menu to create, rename, move or delete, or to copy the path, either in full or from the workspace folder on. The same actions are in the palette, under **Workspace Tree**.

Drag the line on the right of the tree to make it wider or narrower; it gets thicker where you can. **Workspace Tree: Usual Width** in the palette puts it back. If less than 80 columns are left, the preview is no longer beside the text until you make the tree narrower.

Workspace search covers the files that Git would track, and uses the unsaved text of open files. When replacing, every change is shown first; `Space` leaves out a match or a file. Files that are open are changed but not saved, so you can undo. Other files are saved at once and cannot be undone.

## Markdown preview

`F8` shows the preview beside the text, or in place of it if the window is narrow. It follows the text as you type and scroll. Press `F9` to move to it, then `Tab` to choose a link and `Enter` to open it. Web links open in the browser; over SSH, their address is shown instead.

Drag the line between the text and the preview to make one of them wider; it gets thicker where you can. **Split Preview in Half** in the palette puts it back in the middle.

Drag the bar on the right of the preview to scroll it by itself. It follows the text again when the text scrolls.

Images, diagrams, mathematics and HTML blocks appear as labels such as `[image: A cat (cat.png)]`.

## Dialogs with a language model

`Alt+Y` opens a tab for a dialog with a model on DeepSeek or on your own [Ollama](https://ollama.com) server. Write in the box at the bottom. `Enter` sends, `Alt+Enter` adds a line, and `Esc` stops a reply. A question that was stopped or failed comes back to the box, and is not part of what is sent next.

**If the model had used tools for it, that work is kept.** Press `Enter` in the empty box, and the model goes on where it was. Or write something else: the finished steps go with your message, and a note from yoke says that they are the model's own. The note is a row under *You*. This holds after `Esc`, after an error, and when you open the dialog again later. To be rid of the steps, begin a new dialog.

**If the server cannot be reached, is busy, or breaks off a reply, yoke waits and asks again by itself,** after 2 seconds at first and then up to once a minute, for as long as it takes. The dialog says why, and when it tries next. `Enter` in the empty box tries at once, and `Esc` stops. No tool runs twice for this. After 5 replies in a row that broke off halfway, yoke stops, as DeepSeek may charge for each. A wrong key, missing credit or an unknown model end the question at once.

The row at the top names the server and the model. It says `remote` if messages leave your network, and `remote?` if that is not known. Only what you write or attach in dialogs is sent, unless you turn on tools.

**Attach Selection or File to LLM Dialog**, in the palette, takes what is selected in a file, or all of it, as it is in the tab. Use it in the file, or in the dialog for the file that you were in last. What is attached is listed above the box and goes with the next message; `Backspace` at the start of the box removes the last one.

What the model thought before a reply is folded into one row, such as `▸ thinking: 1204 characters`. Click on it to show or hide it, or press `F9`, choose it with `Tab` and press `Enter`.

Drag the bar on the right of the messages to scroll them. At the end, they follow a reply as it arrives.

**Tools** let the model list, read and search the files of the open workspace, and look at the clock. They are off until you turn them on, with **Change LLM Tools** for one dialog or in the settings:

| | |
|---|---|
| `off` | The model sees only what you send |
| `ask` | yoke shows what the model's tools found, and sends it if you agree: `s` sends, `a` sends and stops asking in this dialog, `r` refuses. `Esc` closes the question, so that you can look at the results first; `Enter` in the box asks again |
| `on` | What they find is sent at once |

Each call is a row that shows, when you open it, exactly what the model got. Tools do not reach files that Git ignores, files outside the workspace, or yoke's own settings and dialogs. In a folder without Git nothing is ignored, and yoke says so. They do not know which files are secret: one that Git tracks can be sent. A question ends after 20 steps, or as many as `max-steps` in the settings says: press `Enter` in the empty box to go on, or send another message. In a step, the model uses one or more tools. It is told when 5 steps are left, so that it can finish or stop at a good place. In a dialog that used tools, a web link shows its address and asks before it opens.

**Allow or Stop LLM Edits** lets the model also propose to change, create, replace, move and delete files, if tools are on. It does so for one dialog, and is off at first. You see each change in full, and nothing happens until you agree: `c` makes and saves everything of the step, `r` refuses it, and `Esc` lets you look first. To agree in advance, there is [yolo mode](#yolo-mode).

- **Changes** are made in tabs, and **saved at once**. `Ctrl+Z` in the tab takes them back, one step for each file, and you then save it again. A file with unsaved text of yours is changed but not saved, and the question says so.
- **A new file** is written with the folders that it needs, and opens in front. `Ctrl+Z` does not delete it. The model cannot create a file where one exists.
- **The whole text of a file** can be replaced only if the model has read all of it in that dialog. You see every line that goes or comes.
- **Deleting** moves a file to the trash of your desktop, where you can get it back; `Ctrl+Z` does not. You see all of its text first. Its tab closes. If the trash cannot be used, the file stays.
- **Adding a file to another** puts all of its text at the end. To merge files, the model also deletes the old ones, in the same step.
- **Moving** a file, or giving it another name, never replaces another one. Its tab goes along. Folders can be neither moved nor deleted.
- A file with unsaved text of yours is neither moved nor deleted, and nothing is deleted in the same step as a change that would stay unsaved.

If one file cannot be written, nothing of that step is made. yoke keeps no earlier versions of your files, so **a Git repository is recommended as the workspace**, with your work committed.

If you stop a reply after a change was made, `Enter` in the empty box goes on best. If you ask the same question again instead, a small model may propose the same change once more: refuse it, or a line may be there twice. The path in a row opens the file at the change. Look closely at files that are run later, such as build scripts: a file that the model has read can mislead it. Files that tools cannot reach cannot be changed, and neither can `.gitignore`, which says what the model may see. A new file cannot be put where Git ignores it or outside the workspace. Look at the path of a new file too, as some programs run what is merely there, such as `build.rs` or `conftest.py`. No program can be run.

### Yolo mode

**Turn Yolo Mode On or Off** in the palette lets models do everything without asking you, in every dialog, until you turn it off or close yoke. The top row of each dialog then begins with `YOLO`.

- All tools, changes and toolboxes can be used, also those that your settings have `off`, except the boxes of [tool servers](#tool-servers). Your settings apply again when you turn it off.
- What tools find is sent, and so are questions to brave.ai, searches and addresses of pages. **What was sent cannot be taken back.**
- Files are changed, created and replaced at once. New ones open behind the tab in front. A file with unsaved text of yours is changed or replaced in its tab, but not saved.
- What tools cannot reach stays out of reach: files that Git ignores, files outside the workspace, `.git`, `.gitignore` and yoke's own files.

Each row that yolo mode allowed says `[yolo]`. A file that the model reads can mislead it, and nobody looks before it acts. yoke keeps no earlier versions of your files, so **use a Git repository as the workspace, and commit first**. To have it always, put `approval = "yolo"` at the top of the settings for language models.

### A classifier in place of you

**Change LLM Approval** in the palette lists all the ways to approve what a model does, for all dialogs. Between the settings and yolo mode is a place for a classifier: a program that looks at what you would be asked, and allows it, refuses it, or asks you.

**There is no real classifier yet, only a stand-in that looks at nothing.** It always gives the answer that you choose: `ask` leaves everything to you, as the settings do, `allow` agrees to everything that you would be asked, and `refuse` refuses it. What is `off` stays off. The top row of each dialog says so, for example `STAND-IN: ALLOW`. With `allow`, nobody checks anything, so commit to Git first.

To have it always, put `approval = "classifier"` at the top of the settings, and `stand-in = "ask"`, or another answer, under `[classifier]`.

### Toolboxes

Tools come in toolboxes. If tools are on or set to `ask`, each box is `off`, on `offer`, so that the model can open it when it needs it, or `open` from the start:

| | | At first |
|---|---|---|
| `workspace` | List, read and search files, and propose changes | `open`, if a workspace is |
| `time` | The date and time, and sums with dates | `offer` |
| `external-llm` | Ask another model, brave.ai, which can search the web | `off` |

`[toolboxes]` in the settings changes that, in general or for single workspaces. A dialog keeps the boxes that it began with, and those that the model opened. The top row names the open ones besides `workspace`. What `time` finds is sent without a question, as nothing of yours is in it.

**`external-llm` sends something to a third party.** So yoke shows you each question whole and asks, also with tools `on`, unless yolo mode is on: `w` sends it, `r` refuses, `Esc` lets you look first. Read it before you agree, as a file that the model has read can mislead it into putting something private there. yoke marks long strings without a space, which can be keys. The box is best left off in workspaces with secrets. While it is open, the top row says `external-llm: brave.ai`, from your first question on. What was sent is kept in the dialog, and the answer goes to the model without another question.

It belongs to [yoke-query-proxy](https://github.com/davidbarkhuizen/yoke-query-proxy), a [tool server](#tool-servers) that you start yourself:

```toml
[toolboxes]
external-llm = "offer"
```

yoke finds it while it runs, and needs no address. **If you used it with yoke 0.6.0 or older, update yoke-query-proxy too.** Otherwise the top row says `external-llm: no server`. A section `[external-llm]` in your settings has no effect any more, and you can delete it.

### Tool servers

Tool servers have toolboxes too. They are programs of their own, which you install and start, on the machine where yoke runs or [on another one](#tool-servers-on-another-machine). yoke-query-proxy, for `external-llm`, is one. [web-tool-service](https://github.com/davidbarkhuizen/web-tool-service) has two boxes, and [its README](https://github.com/davidbarkhuizen/web-tool-service#install) says how to install, start and update it:

| | |
|---|---|
| `web` | Search the web, and fetch pages and PDF files |
| `pdf` | Read PDF files in the workspace, also scanned ones, and HTML files as text |

```toml
[toolboxes]
web = "offer"
pdf = "offer"
```

They are `off` until you write that in `llm.toml`, also in yolo mode. It counts for dialogs that begin afterwards. yoke finds a server that runs by itself, and needs no address.

- **Each search and each address is shown whole, and sent only if you agree,** as for `external-llm`. In yolo mode nobody asks. What a model puts there can have something private in it, and so can the address of a page that seems harmless. Leave `web` off in workspaces with secrets
- **What a page says is by a stranger.** It can be wrong, or mislead the model
- **A PDF goes to the server** without a question: on your own machine, or on [the one that you have connected](#tool-servers-on-another-machine). Its text goes to the model by the same rules as other files
- **Search engines and sites see your network address**
- **Some servers can run programs that the model has written.** yoke asks before the first one in each dialog, and says on which machine, if it is another one: `x` allows it until the tab closes, and `r` refuses. **Allow or Stop LLM Programs** in the palette takes that back and stops what runs, or agrees in advance. In yolo mode nobody asks. The sandbox of the server is what protects you, not yoke. No such server is released yet

**`email = "me@example.com"`,** at the top of the settings, is for sites that refuse programs without an address to write to. yoke gives it to every tool server that you use. web-tool-service passes it on only to Wikipedia and its sister sites and to the SEC, only by `https`. The model never sees it. It is not set unless you do.

| If something is wrong | |
|---|---|
| `web: no server` in the top row | The server does not run, is too old, or the name of the box is wrong. Start the server and ask again, in the same dialog |
| The model says that it has no such tool | The box was off when the dialog began: begin a new one. On `offer`, the model opens the box itself, and only then is it in the top row. If it does not, tell it to, or set `open` |
| The bottom row names a problem, such as a program that is not installed | It comes from the server, whose README says what to do |
| `no search engine answered` | See [the README of web-tool-service](https://github.com/davidbarkhuizen/web-tool-service#if-something-goes-wrong) |

### Tool servers on another machine

If you have another computer with Linux that is on most of the time, the tool servers can run there, and need no memory here. `tool-servers-from` makes them appear on this one, by SSH. yoke uses them as if they ran here, and the servers stay closed to the rest of the network.

**On the other machine,** install and start the servers as their READMEs say. So that they also run while nobody is logged in there:

```
sudo loginctl enable-linger $USER
```

**Here:**

1. SSH has to work by a key and without a question: `ssh -o BatchMode=yes me@server.local true` says nothing. The machine has to be known already, so connect once by hand before. A key with a passphrase works only if `ssh-agent` is there for programs of `systemd`
2. Install the program, which needs Python and `ssh`, and start it now and with each login. Put your own name and machine in place of `me@server.local`:

```
mkdir -p ~/.local/bin ~/.config/systemd/user
curl -fLo ~/.local/bin/tool-servers-from https://raw.githubusercontent.com/davidbarkhuizen/yoke/main/tools/tool-servers-from
chmod +x ~/.local/bin/tool-servers-from
curl -fLo ~/.config/systemd/user/tool-servers-from@.service https://raw.githubusercontent.com/davidbarkhuizen/yoke/main/tools/tool-servers-from@.service
systemctl --user daemon-reload
systemctl --user enable --now tool-servers-from@me@server.local
```

3. Turn off the same servers here, as **one that runs here is always used first:** `systemctl --user disable --now searxng web-tool-service`

The unit names web-tool-service and yoke-query-proxy. For others, add their names to its line `ExecStart`.

| | |
|---|---|
| What is connected? | `journalctl --user -u 'tool-servers-from@*'` |
| `a server with this name runs here` | Stop the one here, if you want that of the other machine |
| `port … is not free here` | Each port is the same on both sides. Stop what has it here, often the same server |
| `does not run on …` | Start the server there |
| `no connection` | It tries again by itself, at least once a minute. Meanwhile yoke says `no server`, and the rest goes on |
| Go back to servers here | `systemctl --user disable --now tool-servers-from@me@server.local`, and start those here again |

- **PDF and HTML files that a model reads from your workspace go to that machine,** encrypted. yoke does not ask, as for a server here. So use only a machine that you control
- Searches and pages are then fetched from there

### What the model is told

Each dialog begins with one line, with the name of its model: "You are an LLM, qwen3.6:35b-a3b, working with a user in Yoke, an LLM-integrated work environment." The name follows if you change the model. Under `[prompt]` in the settings, you can add instructions of your own, for every dialog or for single workspaces. **Show LLM System Prompt** in the palette opens all of it in a tab, as it is sent.

### From 0.1 to 0.2

What was called a project is now a workspace. The old names are not read any more:

| | 0.1 | 0.2 |
|---|---|---|
| `llm.toml`, under `[toolboxes]` | `project = …` | `workspace = …` |
| `llm.toml` | `[[toolboxes.projects]]`, `[[prompt.projects]]` | `[[toolboxes.workspaces]]`, `[[prompt.workspaces]]` |
| Commands in the settings for keys | `find-in-project`, `replace-in-project` | `find-in-workspace`, `replace-in-workspace` |
| `--boxes`, `--offer` | `project` | `workspace` |

yoke names an old setting that it finds, and does not change your files. Dialogs from 0.1 are not listed, and only yoke 0.1 can open them. They stay on disk until you delete them, also with **Clear LLM Dialog Logs**.

### Copying, and dialogs from before

To copy a part of the messages, drag over it and press `Ctrl+C`, or right-click for a menu with **Copy** and **Copy All**. By keyboard, press `F9`, move with `Left` and `Right`, and select with `Shift` and the arrows. **Copy All**, or **Copy LLM Dialog** in the palette, takes the whole dialog as Markdown: the questions, the replies, and a line for each tool call. What the model thought and what tools found is not in it.

**Copy Reply** copies the last reply as Markdown, and **Open Reply in a Tab** opens it as text, exactly as it came. In what you copy from a dialog, control characters are replaced by the symbols that you see, as they could do harm in a terminal.

**Export LLM Dialog**, in the palette and in that menu, makes a document of the dialog, in one of four forms:

| | Summary | Detail |
|---|---|---|
| **Markdown,** to go on working with | Opens in a tab, and asks where to save it | The same |
| **HTML,** one file to read or pass on in any browser | Asks where to save it | The same |

The summary is what **Copy LLM Dialog** copies. The detail also has the system prompt, the thinking, the texts that you attached, and what each tool was asked and found. In the HTML these are folded. HTML in a message is shown as text, and the HTML file runs no scripts and loads nothing.

Before you pass an export on:

- **The detail has whole files in it,** and your own instructions. Its name ends in `-detail`, and the summary leaves all that out. But a reply can quote a file, and that is in both. You see the Markdown in the tab before you save it, and the HTML only afterwards, so open it first.
- **Both are made from the dialog.** What you take out of the Markdown is still in the HTML. To pass on a shorter version, use the Markdown.
- yoke adds neither the address of your server nor the path of your workspace.
- A dialog is readable only by you, but an export has the usual rights of a new file. In a workspace, it can be committed to Git, and models with tools can read it.
- An image in the Markdown can be loaded by the program that shows it, which tells its server so. The HTML only has a link to it.

Dialogs are kept as you go, in `~/.local/state/yoke/dialogs/`, readable only by you. They include what tools read from your files. **Open LLM Dialog** in the palette lists them, those of the current workspace first. A dialog goes on with the server and model that it had, but tools that were `on` ask again. **Clear LLM Dialog Logs** deletes them all, after asking, except those that are open.

The top row also shows how much of the model's context the dialog fills: in per cent after the server, then in tokens. It says when the context is nearly full. There is no percentage before the first reply, or if the server does not say how large the context is. Ollama says so once the model is loaded, and `num-ctx` in the settings sets it. **Change LLM Server**, **Change LLM Model** and **Change LLM Thinking** in the palette are for the dialog in front. The new server gets the whole dialog with the next message.

**Open LLM Settings** opens `~/.config/yoke/llm.toml`, which says what new dialogs start with. It begins as a template that explains each setting. Without that file, they use DeepSeek.

```toml
server = "ollama"      # or "deepseek"
max-steps = 20         # for one question. A higher number, or "unlimited"
warn-steps = 5         # when so many are left, the model is told. Or "off"

[ollama]
address = "http://localhost:11434"
model = "qwen3.6:35b-a3b"  # leave out to choose from a list
think = "off"          # or "on", or a level that the model has
# num-ctx = 32768      # the size of the context, in tokens. See docs/llm-optimizations.md
tools = "off"          # or "ask", "on"
edits = "off"          # or "ask"

[deepseek]
model = "deepseek-flash"
think = "high"         # or "off", "low", "max"
tools = "off"
edits = "off"
```

With `max-steps = "unlimited"`, only `Esc`, an error or a nearly full context stops a model. The top row counts the steps. With DeepSeek each one costs money, and in yolo mode nobody looks, so a high number such as 200 is safer. With Ollama, set `num-ctx` too: otherwise yoke may not know when the context is full. A change counts from the next question, in open dialogs too.

The key for DeepSeek comes from the variable `DEEPSEEK_API_KEY`, or from the file `~/.config/yoke/deepseek.key`, which only you may be able to read (`chmod 600`).

`yoke --ask ollama` or `--ask deepseek` asks each line that you type, without the interface. With a folder after it, the model may list, read and search the files there, except those that Git ignores. What it finds is sent to the server without asking. If the server is away, it is asked again for 10 minutes. `Ctrl+C` stops a question, and its finished steps go with the next.

`--boxes NAME,...` opens [toolboxes](#toolboxes), and `--offer NAME,...` lets the model open them. With `external-llm` or `web`, yoke asks in the terminal before anything is sent: `w` or `r`, and `Enter`. Without a terminal, it refuses. A box that runs programs of the model runs them without a question, as you named it. `--prompt FILE` replaces the system prompt by the text of a file.

## Settings

Run **Open Settings** or **Open Key Bindings** from the palette. Changes apply when you save the file. They are `settings.toml` and `keys.toml`, in `~/.config/yoke/`.

`settings.toml` is created at the first start and lists every setting: the theme, soft wrap, the width of a tab, the indentation, and the line ends of copied text. **Turn Soft Wrap On or Off**, **Change Theme** and **Copy with Linux or Windows Line Ends** change the file too, and nothing else in it. A change to the file, by you or by another program, reaches every running yoke at once.

### Key bindings

`keys.toml` begins as a template that lists every command with its default keys. Name a command to change its keys; the others keep theirs:

```toml
save = ["ctrl+s", "f5"]
toggle-wrap = "alt+z"
redo = []              # no shortcut
```

### Themes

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

## Unsaved text

Unsaved text is copied to `~/.local/state/yoke/` within about a second of the last edit, readable only by you. If yoke is killed or a connection drops, yoke offers the copy when you open the file again. Text that never had a file is under **Recover Unsaved Text** in the palette.

## Line ends of copied text

What you copy in yoke has Linux line ends in other programs, whatever the file has. **Copy with Linux or Windows Line Ends**, in the palette, changes to the other kind, and so does this in `settings.toml`:

```toml
copy-line-ends = "windows"  # or "linux"
```

Files keep their own line ends, and pasted text gets those of the file that it goes to.

With Windows line ends, tmux's own paste command can double them in other programs. In yoke they are right, unless tmux runs on your own computer and yoke on another over SSH.

## Copying over SSH

yoke sends copied text to your terminal with the OSC 52 sequence. Ptyxis ignores it, so there use `Shift` and the mouse to select, then the terminal's own copy command. If your terminal does accept it and you use tmux, add this to `~/.tmux.conf`:

```
set -g set-clipboard on
```

To paste from your desktop, use the terminal's own paste command.

## More

- [Specification](docs/spec.md), with details of [the workspace pane](docs/archive/spec-project-pane.md), [the menu in the text](docs/archive/spec-editor-menu.md), [settings and themes](docs/archive/spec-settings.md), and [line ends and copying](docs/archive/spec-clipboard.md)
- [Specification of dialogs with language models](docs/archive/spec-llm-dialog.md)
- [Making local language models faster](docs/llm-optimizations.md)
- [Architecture](docs/architecture.md)
- [Checks and their results](docs/checks.md)
- [Prototype results](docs/archive/m0-results.md)

## Development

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
```

After `cargo build --release`, `python3 tools/measure.py` measures speed and memory. `yoke --search PATTERN PATH` times a search of a file or folder. `python3 tools/package.py` builds a release archive. A program built on Ubuntu 24.04 needs glibc 2.39 or newer.
