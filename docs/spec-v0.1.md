# yoke: v0.1 specification

| | |
|---|---|
| Status | Built, [checked](checks.md), and released on 30 December 2026. 0.1.1 has small fixes. 0.1.2 has scroll bars for the preview and dialogs, and a movable edge for the preview. 0.1.3 has one for the workspace pane. 0.1.4 drops the keys that moved these edges. 0.1.5 can copy to browsers on GNOME, and dialogs keep their place. 0.1.6 has [toolboxes](archive/spec-llm-toolboxes.md) and a [system prompt](archive/spec-llm-system-prompt.md) for dialogs. 0.1.7 lets a model [query another one](archive/spec-llm-first-boxes.md#5-external-llm). 0.1.8 shows its version in the top left. 0.1.9 tells a model its name. 0.2.0 has [yolo mode](archive/spec-llm-approval.md#4-yolo-mode), and calls the open folder a [workspace](archive/spec-workspace.md). 0.2.1 lets a model [create and replace files](archive/spec-llm-create-file.md). 0.2.2 has [the wiring for an approval classifier](archive/spec-llm-classifier.md). 0.2.3 [exports dialogs](archive/spec-llm-export.md) as Markdown and HTML |
| Date | 2026-12-27 |
| Owner | David Barkhuizen |
| Licence | MIT |

## 1. Summary

yoke is a small, fast, LLM-integrated work environment for the Linux terminal, written in Rust. A user and a language model work there on the same files. It brings the feel of Sublime Text to the console: modeless editing, tabs, a workspace tree, strong search, multiple cursors, and settings kept in plain text files. It also previews Markdown, using placeholders for anything a terminal cannot show.

v0.1 delivers file handling, editing, find and replace (in a file and across a workspace), the workspace tree, syntax highlighting, and Markdown preview. Dialogs with language models are part of v0.1 too ([section 4.10](#410-dialogs-with-language-models)).

This is the one document with every requirement. The details and reasons of single features are in [the archive](archive/README.md), as they were when each was built.

The owner's decisions are recorded in [section 10](#10-decisions).

## 2. Analysis of the brief

| Brief | Interpretation |
|---|---|
| Rust, for performance and safety | Rust throughout; measurable performance targets (section 5) |
| Create, load, edit, save, save as | Section 4.1, including protection against data loss |
| Text-mode based | Runs in a terminal |
| Like Sublime Text, not Vim | Modeless editing, familiar shortcuts, multiple cursors, command palette |
| Sublime as a reference | One reference among several small, fast editors, not a model to copy |
| Find, and find and replace, in file and workspace folder | Sections 4.3 and 4.4 |
| Workspace tree panel | Section 4.5 |
| Markdown rendering | Drawn in the terminal, with placeholders for unsupported content (section 4.6) |

**Running in a terminal** makes the editor simpler, quicker to start and usable over SSH. In return, it gives up:

- font sizes, images, smooth scrolling and native file dialogs
- some of Sublime's shortcuts, which many terminals cannot send (section 4.8)

**The brief is silent on** syntax highlighting, undo and crash recovery. The first two are included because a Sublime-like editor is not usable for code without them. Crash recovery is included because closing the terminal window or losing an SSH connection ends the editor.

## 3. Scope

**Platforms.** v0.1 supports Linux only.

**Terminals.** v0.1 supports Ptyxis, the default terminal in Ubuntu, with or without tmux, locally and over SSH. Other terminals that offer UTF-8, 256 colours and xterm-style key and mouse input will probably work, but are not tested. The light and dark themes use the 256-colour palette; the terminal theme uses the terminal's own 16 colours. The minimum size is 80 columns by 24 rows; in a smaller window it asks the user to enlarge it, but goes on working (EDIT-18). "The test terminals" below means Ptyxis and tmux.

**Out of scope:**

- macOS, Windows, and a graphical version
- The bare Linux console (without a terminal emulator)
- Images in the terminal, even where a terminal supports them
- Language servers and linter integration
- Third-party plugins that run inside the editor
- Git integration, debugger, integrated terminal
- Vim emulation
- Remote or collaborative editing
- WYSIWYG Markdown editing: preview is read-only
- Split panes, apart from the Markdown preview
- Compatibility with Sublime Text packages

## 4. Functional requirements

Requirement IDs are stable, so that issues and tests can refer to them. Every requirement listed is part of v0.1.

Shortcuts shown are defaults and can be changed. Section 4.8 explains how they were chosen.

### 4.1 Files

| ID | Requirement |
|---|---|
| FILE-1 | Create an untitled buffer (`Ctrl+N`) |
| FILE-2 | Open a file by path prompt with completion (`Ctrl+O`), command line, or workspace tree; only regular files can be opened. On the command line, a folder opens as a workspace, and a path that does not exist opens an empty buffer that is created on save |
| FILE-3 | Save (`Ctrl+S`); an untitled buffer goes to Save As |
| FILE-4 | Save As (`Alt+S`), by path prompt, confirming before replacing an existing file; a path already open in another tab is refused |
| FILE-5 | Ask to save, discard or cancel when closing a modified buffer |
| FILE-6 | A failed save keeps the buffer modified, shows the error, and never loses the file's previous contents (see Saving) |
| FILE-7 | Detect changes made by other programs: reload if the buffer is unmodified, otherwise offer reload, overwrite or cancel. A reload is one undoable edit. If the file was deleted, keep the buffer and mark it modified. Check again just before saving, because file watching can miss changes |
| FILE-8 | Preserve the byte-order mark, line endings and final newline unless the user changes them |
| FILE-9 | Keep recovery copies of modified buffers, and offer them after a crash, a closed terminal or a lost connection |
| FILE-10 | Work as `$EDITOR`: open the given file, and exit when the user quits |
| FILE-11 | Restore the terminal to its normal state on normal exit, panic, `SIGHUP`, `SIGTERM` and `SIGINT` |
| FILE-12 | Close a tab (`Ctrl+W`) and quit (`Ctrl+Q`), applying FILE-5 to each modified buffer |
| FILE-13 | One buffer per file, identified by its resolved path: opening a file again goes to its existing tab, and renaming or deleting it in the tree updates that tab without losing unsaved text |
| FILE-14 | Save All, also offered when quitting with several modified buffers |

**Saving.** Write to a temporary file in the same folder, flush it to disk, then rename it over the original. Flush the folder too, so the rename survives a power cut. Follow symbolic links to the real file, and keep its permissions. New files get the user's default permissions.

If the user has no write permission on an existing file, the save fails with a message, even where a rename would succeed. A buffer is marked unmodified only if it has not changed since the save began.

A rename breaks hard links and can lose ownership or extended attributes. Where these cannot be preserved, or the folder is not writable, write in place instead. An in-place write first copies both the file's previous contents and the buffer to the recovery folder and flushes them to disk; if either copy fails, nothing is written. If the write then fails, the previous contents are restored, or the user is told where the copy is.

**Detecting changes.** Each buffer records a fingerprint of its file when it is loaded or saved: size, modification time, inode and a content hash. The file has changed if the size, time or inode differ and the hash confirms it. A file that does not exist is recorded as absent; if it exists when the buffer is saved, it counts as changed.

**Recovery copies.** These rules define FILE-9:

- Unsaved text is copied within 2 seconds of the last edit, at least every 10 seconds during continuous typing, before an in-place write, and on `SIGHUP`, `SIGTERM` and `SIGINT`. After a panic, a copy is attempted.
- Copies are stored under `$XDG_STATE_HOME/yoke` (by default `~/.local/state/yoke`), readable only by the user.
- Each copy records the file's fingerprint and the process that owns it: process ID, start time and boot ID. A copy is offered only when that process is no longer running.
- A copy is offered when its file is opened. Other copies are announced in the status bar at start-up and opened from the command palette, so they never delay `$EDITOR` use.
- The previous contents kept by an interrupted in-place write are offered in the same way.
- A copy is restored as a modified buffer, never straight to disk. If the file has changed since, the user is told.
- A copy is removed only after an explicit discard, or a successful save of the same buffer version that has been flushed to disk.

**Encoding.** The editor reads and writes UTF-8, with or without a byte-order mark. A file that is not valid UTF-8 opens read-only, with a message. The user can accept that the invalid bytes will be lost and edit it anyway. Files that look binary are not opened without confirmation.

**Line endings.** A line ends at LF or CRLF only. Existing endings are kept line by line, so an edit never rewrites the rest of a mixed file. New lines use the file's most common ending, or LF in a new file. In pasted text, CR, LF and CRLF all become that ending, because some terminals change line endings when pasting.

"File CRUD" in the brief lists create, load, edit and save, but not delete. Deleting is handled in the workspace tree (TREE-4).

### 4.2 Editing

| ID | Requirement |
|---|---|
| EDIT-1 | Modeless insertion, deletion and selection by keyboard and mouse |
| EDIT-2 | Undo and redo, grouped into sensible steps, kept after saving; both restore the cursors and selections (`Ctrl+Z`, `Ctrl+Y`) |
| EDIT-3 | Cut, copy and paste through the system clipboard (`Ctrl+X`, `Ctrl+C`, `Ctrl+V`); with nothing selected, cut and copy take the whole line; a paste is one undo step |
| EDIT-4 | Multiple cursors: `Ctrl+D` selects the word at the cursor, then adds the next match; `Alt+Up` and `Alt+Down` add one above or below. Typing, deleting, moving, selecting and the clipboard act at every cursor; each such edit is one undo step; cursors that meet are merged; `Esc` returns to one cursor. Copy joins the selections with newlines. If the text was copied from the same number of cursors, paste gives each cursor its own piece; otherwise every cursor gets all of it |
| EDIT-5 | Tabs for open files, with a marker for modified ones. `yoke` and its version come before them, unless that leaves no room for the current one |
| EDIT-6 | Line numbers, current-line highlight, soft wrap that can be turned on or off |
| EDIT-7 | Automatic indentation; tabs or spaces, detected per file |
| EDIT-8 | Syntax highlighting that never blocks typing |
| EDIT-9 | Unicode-correct cursor movement, and support for wide characters and emoji; widths follow `unicode-width`, and a terminal that disagrees must not corrupt the rest of the line |
| EDIT-10 | Command palette (`Ctrl+P`), and go to line (`Ctrl+G`) |
| EDIT-11 | Move by character, word, line and page, and to the start or end of the line or file; the same keys with `Shift` select, and `Alt+Shift+Left` and `Alt+Shift+Right` also select by word; Select All (`Ctrl+A`) |
| EDIT-12 | Scroll to keep the cursor visible, including sideways when soft wrap is off |
| EDIT-13 | Switch tabs from the keyboard (`Alt+Left`, `Alt+Right`) |
| EDIT-14 | Move between editor, tree, preview (or the messages of a dialog) and search results (`F9`); `Esc` does the first that applies: close a prompt or bar, stop a reply in a dialog, return to the editor, return to one cursor |
| EDIT-15 | Status bar with file name, modified marker, line and column, and messages |
| EDIT-16 | Show control characters as visible symbols, and never send them to the terminal; this applies to file names, search results and the preview too |
| EDIT-17 | A command that redraws the whole screen |
| EDIT-18 | In a window smaller than 80 by 24, the status bar asks the user to enlarge it, until the next key press; it asks again only after the window has been large enough |
| EDIT-19 | A right-click in the text opens a menu of actions for the text: Cut, Copy, Paste and Select All, as far as they apply |
| EDIT-20 | Paste is in that menu if there is text to paste, from the desktop's clipboard or copied in yoke |
| EDIT-21 | A scroll bar on the right of the text shows which part is visible, unless all of it is; dragging its handle or clicking elsewhere on it scrolls, and leaves the cursor where it is. A line in the handle makes it visible without colours. With soft wrap its size is approximate |
| EDIT-22 | A paste has as many line ends as the text that was copied, also with tmux's paste command where yoke can ask that tmux |
| EDIT-23 | Text that is copied for other programs has Linux line ends (LF) or Windows line ends (CRLF), as the user chooses. Linux is the default. Pasting it in yoke gives the line ends of the file it goes to |
| EDIT-24 | Copying or cutting when there is nothing to copy says so, and keeps the clipboard |

[The editor menu specification](archive/spec-editor-menu.md) and [that of line ends and copying](archive/spec-clipboard.md) have the details.

**Clipboard.** Copying always sets the editor's internal clipboard. In a local session it also sets the desktop clipboard, and the copied text stays available after the editor exits where the desktop supports it. Over SSH it sends the text with the OSC 52 terminal sequence. Terminals do not confirm this, and Ptyxis and tmux's default settings ignore it, so the status bar says "copy sent to terminal" without claiming success. The documentation explains the tmux setting. To paste from the desktop over SSH, use the terminal's own paste command.

Initial highlighting covers Rust, Python, JavaScript, TypeScript, JSON, TOML, YAML, HTML, CSS, shell and Markdown. Other files open as plain text.

### 4.3 Find and replace in a file

| ID | Requirement |
|---|---|
| FIND-1 | Find bar (`Ctrl+F`) with results highlighted while typing |
| FIND-2 | Next and previous match (`F3`, `F2`), with a match count |
| FIND-3 | Options for case (`Alt+C`), whole word (`Alt+W`) and regular expression (`Alt+X`); a pattern matches within a single line |
| FIND-4 | Replace one (`Ctrl+R`, then `Enter`) or all (`Alt+A`); Replace All is one undo step |
| FIND-5 | Capture groups in regular-expression replacements |
| FIND-6 | An invalid expression shows an error in the find bar |

### 4.4 Find and replace in a workspace

| ID | Requirement |
|---|---|
| PROJ-1 | Search all workspace files (`Alt+F`), with the options in FIND-3 |
| PROJ-2 | Show results as they arrive, grouped by file; selecting one opens that line |
| PROJ-3 | Cancel a running search; a new search replaces the old one |
| PROJ-4 | Search hidden files, but never a `.git` file or folder; skip binary files and files ignored by Git |
| PROJ-5 | Search the unsaved contents of open buffers, not the version on disk; report files that are not valid UTF-8 as possibly incomplete |
| PROJ-6 | Replace in all workspace files (`Alt+R`): preview replacements, including capture groups (FIND-5), and exclude individual matches or files |

**Replacing across files is the riskiest operation in v0.1**, so it follows these rules:

- Nothing changes until the user confirms the preview.
- Files open in the editor are changed in their buffers and left unsaved, so undo works normally.
- Other files are saved using the method in section 4.1.
- Each unopened file is loaded again in the normal way and its matches are found afresh. Search positions are never applied to raw bytes.
- A file whose fingerprint changed after the search is skipped and reported. It is checked again immediately before the rename. For open buffers, the buffer version is checked instead.
- Read-only files and buffers, and unopened files that are not valid UTF-8, are skipped and reported.
- The final report lists the files that were changed, skipped or failed.

There is no single undo across unopened files in v0.1, and the confirmation says so.

### 4.5 Workspace tree

| ID | Requirement |
|---|---|
| TREE-1 | Open a folder as a workspace and show it in a side panel |
| TREE-2 | Expand and collapse folders, reading their contents only when needed |
| TREE-3 | Open files from the tree by mouse or keyboard |
| TREE-4 | Create, rename, move and delete files and folders; creating, renaming and moving never replace an existing item; delete goes to the system trash |
| TREE-5 | Reflect changes made outside the editor, automatically where the filesystem reports them, and through a refresh command |
| TREE-6 | Toggle the panel (`F6`) |
| TREE-7 | Right-clicking in the workspace pane opens a menu of actions for the item under the pointer, or for the workspace folder if there is none |
| TREE-8 | Drag a file or folder in the workspace pane onto another folder to move it there |
| TREE-9 | Move the chosen file or folder from the keyboard, with a **Workspace Tree: Move** command |
| TREE-10 | Copy the path of a file or folder, in full or relative to the workspace folder, from the menu or the palette |
| TREE-11 | Drag the right edge of the workspace pane, or move it with the palette. No keys by default. The pane keeps at least 10 columns, and what is beside it at least 20. The width is the same for all tabs and workspaces, and is the usual one again at the next start ([its specification](archive/spec-project-pane-edge.md)) |

[The workspace pane specification](archive/spec-project-pane.md) describes the menu and moving in detail.

Creating, renaming and moving use an operation that fails if the target exists, rather than checking first. If the filesystem cannot do this for a rename or a move, it is refused with a message.

If the trash is unavailable, permanent deletion needs a separate confirmation. The tree shows all files, including hidden and ignored ones. It must not loop on symbolic links that point back to a parent folder. v0.1 supports one workspace folder per window.

### 4.6 Markdown preview

| ID | Requirement |
|---|---|
| MD-1 | Toggle a preview beside the source (`F8`), or in place of it when the window is narrow |
| MD-2 | Render the supported elements listed below |
| MD-3 | Update the preview while typing without slowing the editor; it scrolls with the source |
| MD-4 | Open web links in the browser and relative file links in the editor; show the address when no browser is available |
| MD-5 | Show a placeholder for every unsupported element |
| MD-6 | Drag the edge between the source and the preview, or move it with the palette. No keys by default. Each side keeps at least 20 columns. The share is the same for all tabs, and is a half again at the next start |
| MD-7 | A scroll bar on the right of the preview shows which part is visible, unless all of it is. Dragging its handle, or clicking elsewhere on it, scrolls the preview. The text, its cursor and the focus stay as they are ([its specification](archive/spec-preview-scroll-bar.md)) |
| MD-8 | A preview that the user has scrolled keeps its place until the user scrolls the text, also when its width changes |

**Supported elements**

| Element | Appearance |
|---|---|
| Headings | Colour, weight and underline by level, since font size cannot change |
| Bold, italic, strikethrough | Terminal text styles; colour where a style is unavailable |
| Lists and task lists | Indented, with bullets, numbers or checkboxes |
| Block quotes | Vertical bar in the margin |
| Inline and fenced code | Distinct background |
| Tables | Box-drawing borders, with cell text wrapped to fit |
| Links | Underlined; `Tab` selects the next one, `Enter` opens it, and the address appears in the status bar when selected |
| Horizontal rules | Full-width line |

**Placeholders.** Anything else is replaced by a short, dimmed label that says what was left out:

| Element | Placeholder |
|---|---|
| Image | `[image: alt text (path)]` |
| Mermaid or other diagram block | `[diagram: mermaid]` |
| Mathematics | `[math]` |
| Block of HTML | `[html]` |
| Anything else not supported | `[unsupported: type]` |

- Placeholders never hide a parsing failure: content that is not recognised as Markdown appears as ordinary text.
- For HTML tags within a line, the tags are dropped and the text between them is kept.
- Images are never opened or downloaded.
- The source is always one key away, so a placeholder does not make content unreachable.

### 4.7 Configuration

| ID | Requirement |
|---|---|
| CONF-1 | Settings and key bindings are TOML files under `~/.config/yoke/`, edited in the editor itself and applied on save |
| CONF-2 | An invalid file produces an error message, and the last valid settings stay in use |
| CONF-3 | The `theme` setting names a built-in theme (`terminal`, `dark`, `light`) or one of the user's own. Colours are set only in themes |
| CONF-4 | If there is no settings file when the editor starts, it creates one that sets every setting to its default |
| CONF-5 | A setting changed by a command in the app is also changed in the settings file. Nothing else in the file changes |
| CONF-6 | A theme file overrides selected colours of a built-in theme |
| CONF-7 | A command chooses the theme |
| CONF-8 | Soft wrap is on by default |
| CONF-9 | When the settings file changes on disk, every running editor applies it at once |

[The settings specification](archive/spec-settings.md) has the details.

### 4.8 Keyboard and mouse

| ID | Requirement |
|---|---|
| KEY-1 | Every action with a default shortcut has at least one that works in all the test terminals |
| KEY-2 | Every action is in the command palette, so none depends on a shortcut that a terminal might intercept |
| KEY-3 | The mouse can place the cursor, select text, scroll, switch tabs, use the tree and move the edges of the tree and the preview; every mouse action has a keyboard equivalent, if only in the palette |

Many terminals cannot distinguish `Ctrl+Shift+P` from `Ctrl+P`, treat `Ctrl+H` as Backspace and `Ctrl+M` as Enter, or keep some shortcuts for themselves. This is why some defaults differ from Sublime Text. Finding and replacing use `Ctrl` for the file and `Alt` for the workspace, because Ptyxis cannot tell `Ctrl+Shift+R` from `Ctrl+R` and keeps `Ctrl+Shift+F` for itself. For example, kitty uses `Ctrl+Shift+Left` and `Ctrl+Shift+Right` for its own tabs, so selecting by word has a second shortcut (EDIT-11).

Holding `Shift` usually bypasses the editor's mouse handling and uses the terminal's own selection.

### 4.9 Working over SSH

yoke can run on a remote machine, inside an SSH session, with or without tmux.

| ID | Requirement |
|---|---|
| SSH-1 | Every requirement in section 4 works over SSH and needs no desktop on the remote machine. Copying to the local desktop and opening web links depend on the user's terminal, as described in the Clipboard paragraph and MD-4 |
| SSH-2 | A shortcut whose bytes arrive up to 50 ms apart is still recognised, and never types stray text. `Esc` alone takes effect after that wait |
| SSH-3 | If the connection is lost, unsaved text is kept as a recovery copy (FILE-9) and the program exits |

### 4.10 Dialogs with language models

A tab can hold a dialog with a language model, on the user's own [Ollama](https://ollama.com) server or on DeepSeek's paid service.

| ID | Requirement |
|---|---|
| LLM-1 | A dialog opens in a tab (`F4`), with a header, the messages so far, and a box for the next message |
| LLM-2 | `Enter` sends the message. A command adds a line break instead (`Alt+Enter`) |
| LLM-3 | The reply appears as it arrives, and the editor stays usable meanwhile, in this tab and in others |
| LLM-4 | `Esc` stops a reply at once, also while the server is silent |
| LLM-5 | Ollama and DeepSeek both work, with the same commands. A dialog can change server or model between messages |
| LLM-6 | The header shows the server, the model, thinking, how much of the context is used, and what is happening. It says `remote` if messages may leave the user's network |
| LLM-7 | Dialogs are kept in the user's state folder, one file each, named by the time they began. They can be opened again and continued |
| LLM-8 | **Clear LLM Dialog Logs** deletes them, after asking |
| LLM-9 | The selection, or the current file, can be attached to a message. Nothing from the workspace is ever sent otherwise, unless the user has turned on tools (TOOL-2) in that dialog |
| LLM-10 | A reply can be copied, or opened in a tab of its own, where any part of it can be selected |
| LLM-11 | The API key is never shown, logged, or written by yoke |
| LLM-12 | yoke makes no network request until a dialog needs one |
| LLM-13 | Any part of the messages can be selected and copied, by mouse or keyboard, and so can the whole dialog |
| LLM-14 | A tab in the messages of a dialog is copied as a tab |
| LLM-15 | Text copied from a dialog has no control characters except line ends and tabs |
| LLM-16 | A scroll bar on the right of the messages works like that of the preview (MD-7). At its end, the messages follow a reply as it arrives. A selection stays as it is |
| LLM-17 | The messages keep their place when their width changes, and their end stays in sight if it was |
| LLM-18 | Every dialog begins with a system prompt that says which model it is, and where |
| LLM-19 | It does not change during a dialog, also when the dialog is opened again. Only the name of the model follows when the user changes that: the server has to read the dialog again then anyway |
| LLM-20 | The user can add instructions, in general and for single workspaces. A workspace cannot add any by itself |
| LLM-21 | The user can see exactly what is sent |
| LLM-22 | It is the same for every server, except for that name |
| LLM-23 | A dialog can be exported as one Markdown text, which opens in a tab of its own and can be saved from there, or as one HTML file, which is saved without a tab |
| LLM-24 | An export has every question and reply in order, says who wrote what, and marks replies that were cut off, stopped or failed |
| LLM-25 | Each format has two versions. The summary names attachments and tool calls, but has neither the texts of attachments, nor what tools found, nor thinking, nor the system prompt. The detail has all of these |
| LLM-26 | It does not depend on what is folded on screen |
| LLM-27 | No message can change how those after it are shown |
| LLM-28 | HTML in a message is shown as text, and control characters are replaced as in copied text (LLM-15) |
| LLM-29 | yoke adds nothing that says where the dialog was held: no address of a server, no path of the workspace |
| LLM-30 | Exporting changes neither the dialog nor its file, and sends nothing |
| LLM-31 | The HTML is a single file. It has no scripts, and showing it loads nothing from anywhere |
| LLM-32 | The HTML can be read on narrow and wide screens, light and dark |
| LLM-33 | Nothing that a message contains is lost in the HTML. What cannot be shown as meant, such as a formula or a diagram, is shown as its source |
| LLM-34 | **Copy LLM Dialog** copies the text of the Markdown summary. While a reply arrives, it has what is there so far, marked as still arriving |

**Tools** let the model read the workspace, and propose changes to it.

| ID | Requirement |
|---|---|
| TOOL-1 | A model can list, read and search the files of the open workspace, through tools that change nothing, unless TOOL-11 allows it |
| TOOL-2 | Tools are off, ask or on, for each dialog. New dialogs start with what `llm.toml` says, which is off unless the user changes it |
| TOOL-3 | With `ask`, nothing that a tool found is sent before the user agrees, unless [yolo mode](archive/spec-llm-approval.md#4-yolo-mode) is on |
| TOOL-4 | Tools reach only files in the workspace folder that Git does not ignore, and never yoke's own settings or dialogs |
| TOOL-5 | The dialog shows each call, what it was for, how much it returned and, unfolded, exactly what was sent |
| TOOL-6 | `Esc` stops at once, also while a tool runs. The editor stays usable meanwhile |
| TOOL-7 | A call that fails, or makes no sense, gives the model an error that it can act on |
| TOOL-8 | A question ends by itself after a fixed number of steps, and before the context overflows |
| TOOL-9 | Tools work the same with Ollama and DeepSeek, and a dialog can still change server or model |
| TOOL-10 | Calls and results are kept in the dialog's file, and a dialog that is opened again goes on with them |
| TOOL-11 | A model can propose to replace a piece of a file in the workspace, if the user has allowed changes in that dialog. They are not allowed unless `llm.toml` says so. The same holds for [creating files and replacing all of one](archive/spec-llm-create-file.md), which has TOOL-45 to TOOL-56 |
| TOOL-12 | Nothing changes before the user agrees, whatever the setting for tools is, unless yolo mode is on. All of the change is shown first |
| TOOL-13 | A change is made in a tab, as one undo step for each file, and [saved](archive/spec-llm-create-file.md#2-requirements), unless the file has unsaved text of the user. The tab in front, the cursor and what is being typed stay as they are |
| TOOL-14 | A change is made only to the text that it was shown for. If that has changed, the change is worked out and shown again, or fails |
| TOOL-15 | All changes of a step are made, or none |
| TOOL-16 | What the tools for reading cannot reach cannot be changed, and neither can the rules that say what that is |
| TOOL-17 | The model is told of every change that was made, also after its exchange was stopped or failed, while tools are on |
| TOOL-29 | Every tool is in one toolbox. A model gets only the tools of open boxes |
| TOOL-30 | Each box is `off`, `offer` or `open`, in general and for single workspaces. Unless the user changes it, `workspace` is open, `time` is on offer, and all that need another program are off |
| TOOL-31 | The boxes of a dialog are those of the settings when it began. Choosing them for a single dialog is left out until somebody misses it |
| TOOL-32 | A model sees the name and purpose of each box on offer, and can open one by a call. It never learns of a box that is off |
| TOOL-33 | A box can be open from the first question on, so that a server never has to read a dialog again because of it |
| TOOL-34 | An open box stays open until the dialog ends, also after a question that was stopped or failed, and when the dialog is opened again |
| TOOL-35 | The header names the open boxes besides `workspace`, and the messages show when a model opened one |
| TOOL-36 | Opening a box gives no permission. Tools ask the user as they would without boxes |
| TOOL-37 | The tools for the workspace are the box `workspace`. With it open and nothing on offer, a model gets the same as before there were boxes |
| TOOL-38 | A dialog can have tools without a workspace: `workspace` is then left out, and the other boxes work |
| TOOL-39 | The tools for time use the clock and time zone of the computer that yoke runs on, and those for the current time always say the zone |
| TOOL-40 | A result that has nothing of the user's in it does not cause the question whether to send it |
| TOOL-41 | A question for an external model is shown whole, and sent only after the user has agreed. What is sent is exactly what was shown. This holds for every question, whatever the setting for tools is, unless [yolo mode](archive/spec-llm-approval.md#4-yolo-mode) is on |
| TOOL-42 | The dialog shows that a box in it can send to a third party, and to whom |
| TOOL-43 | An answer from an external model is treated as text from a stranger |
| TOOL-44 | If the proxy does not run or fails, the model and the user are told why, and the dialog goes on |
| TOOL-45 | A model can propose a new text file in the workspace, if the user has allowed changes in that dialog |
| TOOL-46 | Nothing is created before the user agrees, whatever the setting for tools is, unless yolo mode is on. The path and all of the text are shown first |
| TOOL-47 | Once the user agrees, the file is written to disk with the folders that it needs, and its tab comes to the front, unless yolo mode is on |
| TOOL-48 | `create_file` never replaces anything that exists, neither on disk nor in a tab |
| TOOL-49 | A file that the tools could not read if it existed cannot be created, above all one that Git ignores. Neither can one that says what they may read |
| TOOL-50 | The tools see a file that is only in a tab as they would if it were saved |
| TOOL-51 | Saving a new file in the workspace creates the folders that it needs |
| TOOL-52 | A model can propose to replace the whole text of a file that exists, if the user has allowed changes in that dialog and `edit_file` could change that file |
| TOOL-53 | Nothing is replaced before the user agrees, whatever the setting for tools is, unless yolo mode is on. The difference between the old and the new text is shown first |
| TOOL-54 | Only a file that the model has read in full in that dialog can be replaced, and only if its text is still the same |
| TOOL-55 | Once the user agrees, the text is replaced in the tab as one undo step, and saved |
| TOOL-56 | Once the user agrees, a change from `edit_file` is saved too. Only a file with unsaved text of the user is changed and not saved |

TOOL-18 to TOOL-28 are proposed in [the specification of tools for assembler](spec-llm-assembler-tools.md), and are not built.

**Approval** decides what a model may do without a question.

| ID | Requirement |
|---|---|
| APPR-1 | Every action of a model that can need approval is decided in one place. A new tool cannot get around it |
| APPR-2 | The decision is to allow, to refuse, or to ask the user |
| APPR-3 | Yolo mode is turned on and off with one command, for all dialogs. While it is on, no action of a model waits for the user |
| APPR-4 | While yolo mode is on, every dialog says so, where it cannot be missed |
| APPR-5 | Yolo mode takes away questions, not limits: what tools cannot reach today, they cannot reach then |
| APPR-6 | Each action says in the dialog, and in its file, who allowed it |
| APPR-7 | With yolo mode off and no classifier, everything is as before |
| APPR-8 | Approval is by the settings, by the classifier or by yolo mode, for all dialogs. The user can change it in the palette and in `llm.toml` |
| APPR-9 | The classifier is asked only where the settings would ask the user. It can never allow what is `off`, nor what tools cannot reach |
| APPR-10 | It answers allow, refuse or ask, with a reason. The user sees the reason. The model does not |
| APPR-11 | It gets the action as yoke knows it, whole. It does not get what the model wrote to explain it |
| APPR-12 | yoke stays usable while it decides, and `Esc` stops it |
| APPR-13 | If it fails or takes too long, the user is asked |
| APPR-14 | An answer counts only for exactly what it was given, and only while the settings still allow it |
| APPR-15 | The dialog and its file say what the classifier answered, also if it refused, or asked and the user then decided |
| APPR-16 | While the classifier is a stand-in, every dialog says so and names its answer. Nobody can take it for a check |
| APPR-17 | With the answer `ask`, everything is as with the settings alone, except for what the header, the question and the file say |

**The workspace** is the folder that is open.

| ID | Requirement |
|---|---|
| WORK-1 | yoke says *workspace* for the open folder: on the screen, in commands, in settings, to the model and in the documentation |
| WORK-2 | Old names in the settings are not read any more, and get the error for an unknown name ([why](archive/spec-workspace.md#4-a-breaking-change)) |
| WORK-3 | Dialogs from yoke 0.1 are refused with a message that says why, and are not listed. Their files stay where they are |
| WORK-4 | Git's rules apply exactly as before: what Git ignores is not searched, not replaced in, and not reachable for a model |

The details and reasons are in the specifications of [dialogs](archive/spec-llm-dialog.md), [the system prompt](archive/spec-llm-system-prompt.md), [tools](archive/spec-llm-tools.md), [toolboxes](archive/spec-llm-toolboxes.md), [the first boxes](archive/spec-llm-first-boxes.md), [changes](archive/spec-llm-edits.md), [new files](archive/spec-llm-create-file.md), [approval](archive/spec-llm-approval.md), [the wiring for a classifier](archive/spec-llm-classifier.md) and [the workspace](archive/spec-workspace.md).

## 5. Quality targets

These are starting targets, not measurements. Milestone M0 records the reference machine and confirms or revises them.

| Measure | Target |
|---|---|
| Start to an editable screen, run locally | under 50 ms |
| Key press to screen update written to the terminal, 95th percentile, in a highlighted 10 MB file with one cursor | under 16 ms |
| Open a 10 MB file | under 200 ms |
| Memory with one small file open | under 50 MB |
| Largest supported file | 100 MB, using under 3 times the file's size in memory just after opening |
| Longest supported line | 10 MB on a single line, editable but exempt from the key press target |
| Complete workspace search, 10,000 source files totalling 100 MB, already in the disk cache | under 500 ms |
| CPU use when idle | about 0%; redraw only on change |
| Release binary | under 10 MB |

The terminal adds its own delay, which the editor cannot control. Only changed cells are sent, which keeps the editor responsive over SSH.

Highlighting works at every supported file size, but lines over 100 KB are left uncoloured and the status bar says so. Markdown preview may switch off for files over 10 MB, with a status bar message. Typing must still meet the key press target, except in lines longer than a limit set in M0. Files over the supported size are refused with a message.

The first screen never waits for the terminal to answer a query, such as which features it supports. Some terminals do not reply, and `crossterm` can wait up to 2 seconds.

**Safety and privacy.** Our own crates forbid `unsafe` code, except in small, documented modules where a platform requires it. yoke collects no telemetry. It makes no network request unless the user starts [an LLM dialog](archive/spec-llm-dialog.md).

**Accessibility.** All v0.1 functions work from the keyboard. Colour is never the only signal. Text size is set in the terminal. Full-screen terminal programs work poorly with screen readers, and v0.1 does not solve this.

## 6. Architecture

### 6.1 Structure

A Cargo workspace separates editing logic from the interface:

| Crate | Responsibility |
|---|---|
| `yoke-core` | Buffers, selections, edits, undo, in-file search. No interface or file access |
| `yoke-workspace` | File loading and saving, file tree, watching, workspace search |
| `yoke-syntax` | Highlighting and the parsed Markdown model |
| `yoke-tui` | Terminal input, drawing, panels, preview, the messages of a dialog |
| `yoke-llm` | Asking language models |
| `yoke` | The program: configuration, commands and wiring |

Four rules hold the design together:

1. **The interface thread never waits** for disk, search, parsing or another process. Background work reports back by message.
2. **Every action is a named command.** Shortcuts and the palette use the same list.
3. **Every edit is a transaction against a numbered buffer version.** Undo, highlighting and multiple cursors all rely on this.
4. **Background results carry the version they were computed from,** so stale results can be discarded or adjusted.

Text is stored in a rope, a tree structure that keeps edits fast at any file size. Background tasks can take cheap snapshots of it.

### 6.2 Interface toolkit

**Recommendation:** `ratatui` for layout and drawing, with `crossterm` for terminal output and modes, and our own input parser (see below). `ratatui` is widely used, sends only changed cells, and supplies basic building blocks such as lists, tables and scrollbars. `crossterm` switches on mouse reporting and bracketed paste.

We write the editing area, tree, input fields and Markdown preview ourselves. Existing text-area widgets are not designed for multiple cursors, large files or incremental highlighting.

**Alternative considered:** using `crossterm` alone gives more control over drawing, but means rebuilding layout and change tracking. It is the fallback if `ratatui` misses the latency target in M0.

**Known problem: `Shift+F3`.** Several terminals, including Ptyxis, send a sequence that `crossterm` 0.29 mistakes for a cursor-position report. No default shortcut uses `F3` with a modifier key.

**Known problem: `Alt` shortcuts over slow connections.** Terminals send `Alt+S` as `Esc` followed by `s`. If the two arrive separately, `crossterm` 0.29 reports an `Esc` key press and then a typed "s", which breaks SSH-2. M0 reproduced this.

**Decision:** yoke parses terminal input itself, which solves both problems. `crossterm` is still used for output and for switching terminal modes.

### 6.3 Highlighting

yoke highlights with its own scanner, which reads one line at a time. All it carries from one line to the next is a small state, such as "inside a block comment", and it saves that state every 64 lines. To colour the screen it starts from the nearest saved state. After an edit it rescans only until the state matches what was saved before. Scintilla, Lite XL and micro work in a similar way.

M0 first tried `tree-sitter`, which builds a syntax tree of the whole file. That took about 40 times the file's size in memory, for detail that v0.1 does not use. `syntect` needs little memory but was too slow ([measurements](archive/m0-results.md)).

The cost is that yoke maintains its own language rules, and colours do not depend on the deeper structure of the code.

### 6.4 Dependencies

Versions are those in `Cargo.lock` on 2026-12-29. Dialogs with language models need [three more](archive/spec-llm-dialog.md#9-dependencies).

| Purpose | Crate | Version | Notes |
|---|---|---|---|
| Text storage | `ropey` | 1.6.1 | 2.0 is in beta; stay on 1.x. Turn off its default `unicode_lines` and `cr_lines` features, so lines are counted as ripgrep and compilers count them |
| Layout and drawing | `ratatui` | 0.30.2 | |
| Terminal output and modes | `crossterm` | 0.29.0 | `ratatui` 0.30 accepts 0.28 or 0.29 |
| Character boundaries and widths | `unicode-segmentation`, `unicode-width` | 1.14.0, 0.2.3 | |
| Markdown | `pulldown-cmark` | 0.13.6 |  |
| Search | `grep-regex`, `ignore` | 0.1.15, 0.4.35 | Two of the libraries behind ripgrep. `ignore` finds the files that Git would track |
| File watching | `notify` | 9.0.1 | |
| System trash | `trash` | 5.4.2 | For TREE-4 |
| Desktop clipboard | `arboard` | 3.7.0 | Local sessions only, with the `wayland-data-control` feature; OSC 52 is written directly |
| Copying by X11, also on GNOME | `x11rb`, `wl-clipboard-rs` | 0.13.2, 0.9.5 | `arboard` uses them too, but refuses formats that it offers: see [that specification](archive/spec-clipboard.md) |
| System calls | `rustix` | 1.1.7 | Renaming without replacing, for TREE-4; file attributes, for FILE-6; waiting for terminal input |
| Temporary files | `tempfile` | 3.27.0 | |
| Settings files | `toml` | 1.2.3 | |
| Signals | `signal-hook` | 0.4.6 | Our own crates forbid the `unsafe` code that handling signals needs |

The minimum Rust version is 1.96, which the ripgrep libraries require.

In-file and workspace search use the same `grep-regex` matcher, so they accept the same patterns and give the same results. In-file search runs line by line on a background snapshot, which avoids copying the whole file. This is why a pattern cannot span lines in v0.1.

The Rust `regex` family guarantees linear-time matching but has no look-around or backreferences, which Sublime Text users may miss. We accept both limits for v0.1.

## 7. Testing

- **Core:** unit tests, plus property tests that apply random edits and check that undo restores the original text.
- **Files:** tests for failed saves, permissions, symbolic links, invalid UTF-8 and line endings. FILE-6 is tested by forcing failures at each step, for both ways of saving. Round-trip tests check that files with mixed line endings or invalid bytes are never changed silently, and that read-only files are never replaced.
- **Recovery:** tests that kill the editor while typing, run two editors at once, and restore over a file that has changed.
- **Workspace replace:** tests that files changed after a search and files that are not UTF-8 are skipped, and that failures are reported.
- **Markdown:** the CommonMark examples checked against the parsed model, plus stored screen snapshots covering every supported element and every placeholder.
- **Terminal:** screen snapshots at several sizes; automated runs in a pseudo-terminal that check start-up, resizing and terminal restoration after a crash; a manual shortcut check in each test terminal.
- **SSH:** automated runs that deliver every shortcut with its bytes 50 ms apart and that hang up during editing (SSH-2, SSH-3); a manual run of the M0 checks over a real SSH connection.
- **Performance:** automated benchmarks for the section 5 targets, tracked over time.
- **CI:** formatting, `clippy`, tests and a dependency licence and vulnerability check on every pull request.

## 8. Milestones

| Milestone | Outcome | Done when |
|---|---|---|
| M0 Prototype | Showing and editing a 10 MB file in the terminal | Toolkit and default shortcuts confirmed in the test terminals; section 5 targets confirmed or revised |
| M1 Editor | Terminal input, files, recovery copies, editing, tabs, undo, settings | We can use it to edit its own source |
| M2 Search and workspace | In-file find and replace, tree, workspace search and replace | Sections 4.3 to 4.5 pass |
| M3 Highlighting and Markdown | Syntax highlighting and preview | EDIT-8 and section 4.6 pass, including every placeholder |
| M4 Release | Performance work, packaging | Acceptance criteria met |

**M0 also checks,** in each test terminal where it applies:

- every default shortcut in section 4
- `Alt` shortcuts whose bytes arrive separately
- copying, quitting, then pasting into another program, on GNOME with Wayland
- pasting several lines with the terminal's own paste command
- copying over SSH, with and without tmux
- cursor position with wide characters and emoji
- in-file search speed on a 100 MB file, and editing a 10 MB single-line file
- size of the program with highlighting for all languages

### Acceptance criteria for v0.1

1. Every requirement is implemented and has a test or a written manual check.
2. The section 5 targets, as confirmed at M0, are met on the reference machine.
3. No known defect can lose or corrupt user data.
4. The editor has been used for its own development for two weeks.

The owner decided to release on 30 December 2026, before the two weeks of criterion 4 were over.

## 9. Risks

| Risk | Effect | Response |
|---|---|---|
| Terminals differ in keys, colours and mouse support | Shortcuts or display break for some users | Requirements in section 4.8; test in each listed terminal |
| The editor and terminal disagree on a character's width | Misplaced cursor or damaged display | Test wide characters and emoji; redraw command (EDIT-17) |
| Clipboard access fails over SSH or tmux | Copy appears to do nothing | Always set the internal clipboard; never claim that an SSH copy succeeded |
| The terminal closes with unsaved work | Lost edits | Recovery copies (FILE-9) |
| The preview shows too little of image-heavy documents | Preview is less useful | Informative placeholders that name the image and its path |
| Scope grows towards a full IDE | v0.1 never ships | Anything outside section 4 is refused |

## 10. Decisions

| Decision | Choice |
|---|---|
| Name | yoke |
| Interface | Terminal application, not graphical |
| Unsupported Markdown | Shown as placeholders |
| Multiple cursors | Included in v0.1 |
| Syntax highlighting | Included in v0.1 |
| Working over SSH | Required |
| Text encoding | UTF-8 only |
| Language servers and linter integration | Not included |
| Platform | Linux only |
| Terminals | Ptyxis and tmux |
| Licence | MIT |

There are no open questions.
