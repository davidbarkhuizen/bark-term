# glyphed: v0.1 specification

| | |
|---|---|
| Status | Draft for review |
| Date | 2026-12-27 |
| Owner | David Barkhuizen |
| Licence | MIT |

## 1. Summary

glyphed is a small, fast text editor for the Linux terminal, written in Rust. It brings the feel of Sublime Text to the console: modeless editing, tabs, a project tree, strong search, multiple cursors, and settings kept in plain text files. It also previews Markdown, using placeholders for anything a terminal cannot show.

v0.1 delivers file handling, editing, find and replace (in a file and across a project), the project tree, syntax highlighting, and Markdown preview. Language servers follow in v0.2, and v0.1 includes only the groundwork they need.

The owner's decisions are recorded in [section 11](#11-decisions).

## 2. Analysis of the brief

| Brief | Interpretation | Release |
|---|---|---|
| Rust, for performance and safety | Rust throughout; measurable performance targets (section 5) | v0.1 |
| Create, load, edit, save, save as | Section 4.1, including protection against data loss | v0.1 |
| Text-mode based | Runs in a terminal | v0.1 |
| Like Sublime Text, not Vim | Modeless editing, familiar shortcuts, multiple cursors, command palette | v0.1 |
| Find, and find and replace, in file and project folder | Sections 4.3 and 4.4 | v0.1 |
| Project tree panel | Section 4.5 | v0.1 |
| Markdown rendering | Drawn in the terminal, with placeholders for unsupported content (section 4.6) | v0.1 |
| Code linting plugins, "ideally" | Dropped by the owner | None |
| Discuss language-server integration | Discussed in section 7; recommended | v0.2 |

**Running in a terminal** makes the editor simpler, quicker to start and usable over SSH. In return, it gives up:

- font sizes, images, smooth scrolling and native file dialogs
- some of Sublime's shortcuts, which many terminals cannot send (section 4.8)

**The brief is silent on** syntax highlighting, undo and crash recovery. The first two are included because a Sublime-like editor is not usable for code without them. Crash recovery is included because closing the terminal window or losing an SSH connection ends the editor.

## 3. Scope

**Platforms.** v0.1 supports Linux only.

**Terminals.** The editor must be fully usable in any terminal that supports UTF-8, 256 colours and xterm-style key and mouse input, including inside tmux and over SSH. It uses 24-bit colour and extended keyboard input where the terminal offers them. The minimum size is 80 columns by 24 rows; in a smaller window it asks the user to enlarge it. The test terminals are GNOME Terminal, kitty, Alacritty and tmux.

**Not in v0.1:**

- macOS, Windows, and a graphical version
- The bare Linux console (without a terminal emulator)
- Images in the terminal, even where a terminal supports them
- Language servers (planned: v0.2)
- Linter integration (not planned)
- Third-party plugins that run inside the editor
- Git integration, debugger, integrated terminal
- Vim emulation
- Remote or collaborative editing
- WYSIWYG Markdown editing: preview is read-only
- Split panes, apart from the Markdown preview
- Compatibility with Sublime Text packages

## 4. Functional requirements

Requirement IDs are stable, so that issues and tests can refer to them. **Must** items define v0.1. **Should** items can slip without blocking the release.

Shortcuts shown are defaults and can be changed. Section 4.8 explains how they were chosen.

### 4.1 Files

| ID | Requirement | Priority |
|---|---|---|
| FILE-1 | Create an untitled buffer (`Ctrl+N`) | Must |
| FILE-2 | Open a file by path prompt with completion (`Ctrl+O`), command line, or project tree. On the command line, a folder opens as a project, and a path that does not exist opens an empty buffer that is created on save | Must |
| FILE-3 | Save (`Ctrl+S`); an untitled buffer goes to Save As | Must |
| FILE-4 | Save As (`Alt+S`), by path prompt, confirming before replacing an existing file | Must |
| FILE-5 | Ask to save, discard or cancel when closing a modified buffer | Must |
| FILE-6 | A failed save leaves the original file intact, keeps the buffer modified, and shows the error | Must |
| FILE-7 | Detect changes made by other programs: reload if the buffer is unmodified, otherwise ask. Check again just before saving, because file watching can miss changes | Must |
| FILE-8 | Preserve encoding, byte-order mark, line endings and final newline unless the user changes them | Must |
| FILE-9 | Keep recovery copies of modified buffers, and offer them after a crash, a closed terminal or a lost connection | Must |
| FILE-10 | Reopen the previous session's project and tabs | Should |
| FILE-11 | Work as `$EDITOR`: open the given file, and exit when the user quits | Must |
| FILE-12 | Restore the terminal to its normal state on every exit, including a crash | Must |
| FILE-13 | Close a tab (`Ctrl+W`) and quit (`Ctrl+Q`), applying FILE-5 to each modified buffer | Must |
| FILE-14 | One buffer per file: opening a file again goes to its existing tab, and renaming or deleting it in the tree updates that tab without losing unsaved text | Must |

**Saving.** Write to a temporary file in the same folder, flush it to disk, then rename it over the original. Follow symbolic links to the real file, and keep its permissions. A rename breaks hard links and can lose ownership or extended attributes. Where these cannot be preserved, or the folder is not writable, write in place after making a recovery copy.

**Encoding.** UTF-8 is the default. UTF-16 is recognised by its byte-order mark. Other encodings are detected on a best-effort basis and shown in the status bar, where the user can correct them. If the text contains characters that the file's encoding cannot represent, the save stops and offers UTF-8. Files that look binary are not opened as text without confirmation.

"File CRUD" in the brief lists create, load, edit and save, but not delete. Deleting is handled in the project tree (TREE-4).

### 4.2 Editing

| ID | Requirement | Priority |
|---|---|---|
| EDIT-1 | Modeless insertion, deletion and selection by keyboard and mouse | Must |
| EDIT-2 | Undo and redo, grouped into sensible steps, kept after saving | Must |
| EDIT-3 | Cut, copy and paste through the system clipboard; a paste is one undo step | Must |
| EDIT-4 | Multiple cursors: `Ctrl+D` for the next match, `Alt+Up` and `Alt+Down` to add one above or below. Typing, deleting, moving, selecting and the clipboard act at every cursor; each such edit is one undo step; cursors that meet are merged; `Esc` returns to one cursor | Must |
| EDIT-5 | Tabs for open files, with a marker for modified ones | Must |
| EDIT-6 | Line numbers, current-line highlight, optional soft wrap | Must |
| EDIT-7 | Automatic indentation; tabs or spaces, detected per file | Must |
| EDIT-8 | Syntax highlighting that never blocks typing | Must |
| EDIT-9 | Unicode-correct cursor movement, and correct column widths for wide characters and emoji | Must |
| EDIT-10 | Command palette (`Ctrl+P`, then `>`), and go to line (`Ctrl+G`) | Must |
| EDIT-11 | Fuzzy file open within the project (`Ctrl+P`) | Must |
| EDIT-12 | Move, duplicate, and comment or uncomment lines | Should |
| EDIT-13 | Column selection, bracket matching | Should |
| EDIT-14 | Move by character, word, line and page, and to the start or end of the line or file; the same keys with `Shift` select; Select All (`Ctrl+A`) | Must |
| EDIT-15 | Scroll to keep the cursor visible, including sideways when soft wrap is off | Must |
| EDIT-16 | Switch tabs from the keyboard (`Alt+Left`, `Alt+Right`) | Must |
| EDIT-17 | Move between editor, tree, preview and search results (`F9`); `Esc` closes a prompt and returns to the editor | Must |
| EDIT-18 | Status bar with file name, modified marker, line and column, encoding, and messages | Must |
| EDIT-19 | Show control characters as visible symbols, and never send them to the terminal; this applies to file names, search results and the preview too | Must |

**Clipboard.** In a local session, the editor uses the desktop clipboard directly. Over SSH, it copies with the OSC 52 terminal sequence, which some terminals block, and pastes through the terminal's own paste command. If neither works, copy and paste still work inside the editor, and the status bar says so.

Initial highlighting covers Rust, Python, JavaScript, TypeScript, JSON, TOML, YAML, HTML, CSS, shell and Markdown. Other files open as plain text.

### 4.3 Find and replace in a file

| ID | Requirement | Priority |
|---|---|---|
| FIND-1 | Find bar (`Ctrl+F`) with results highlighted while typing | Must |
| FIND-2 | Next and previous match (`F3`, `Shift+F3`), with a match count | Must |
| FIND-3 | Options for case, whole word and regular expression | Must |
| FIND-4 | Replace one or all (`Ctrl+R`); Replace All is one undo step | Must |
| FIND-5 | Capture groups in regular-expression replacements | Must |
| FIND-6 | An invalid expression shows an error in the find bar | Must |
| FIND-7 | Limit find and replace to the selection | Should |

### 4.4 Find and replace in a project

| ID | Requirement | Priority |
|---|---|---|
| PROJ-1 | Search all project files (`F7`), with the options in FIND-3 | Must |
| PROJ-2 | Show results as they arrive, grouped by file; selecting one opens that line | Must |
| PROJ-3 | Cancel a running search; a new search replaces the old one | Must |
| PROJ-4 | Skip binary files and, by default, files ignored by Git | Must |
| PROJ-5 | Search the unsaved contents of open buffers, not the version on disk | Must |
| PROJ-6 | Preview replacements, and exclude individual matches or files | Must |
| PROJ-7 | Include and exclude filters by file pattern | Should |

**Replacing across files is the riskiest operation in v0.1**, so it follows these rules:

- Nothing changes until the user confirms the preview.
- Files open in the editor are changed in their buffers and left unsaved, so undo works normally.
- Other files are saved using the method in section 4.1.
- A file that changed after the search is skipped and reported.
- The final report lists the files that were changed, skipped or failed.

There is no single undo across unopened files in v0.1, and the confirmation says so.

### 4.5 Project tree

| ID | Requirement | Priority |
|---|---|---|
| TREE-1 | Open a folder as a project and show it in a side panel | Must |
| TREE-2 | Expand and collapse folders, reading their contents only when needed | Must |
| TREE-3 | Open files from the tree by mouse or keyboard | Must |
| TREE-4 | Create, rename and delete files and folders; delete goes to the system trash | Must |
| TREE-5 | Reflect changes made outside the editor | Must |
| TREE-6 | Toggle the panel (`F6`) and resize it | Must |
| TREE-7 | Show or hide hidden and ignored files | Should |

If the trash is unavailable, permanent deletion needs a separate confirmation. The tree must not loop on symbolic links that point back to a parent folder. v0.1 supports one project folder per window.

### 4.6 Markdown preview

| ID | Requirement | Priority |
|---|---|---|
| MD-1 | Toggle a preview beside the source (`F8`), or in place of it when the window is narrow | Must |
| MD-2 | Render the supported elements listed below | Must |
| MD-3 | Update the preview while typing without slowing the editor | Must |
| MD-4 | Highlight fenced code blocks | Must |
| MD-5 | Open web links in the browser and relative file links in the editor; show the address when no browser is available | Must |
| MD-6 | Show a placeholder for every unsupported element | Must |
| MD-7 | Keep source and preview scroll positions in step | Should |

**Supported elements**

| Element | Appearance |
|---|---|
| Headings | Colour, weight and underline by level, since font size cannot change |
| Bold, italic, strikethrough | Terminal text styles; colour where a style is unavailable |
| Lists and task lists | Indented, with bullets, numbers or checkboxes |
| Block quotes | Vertical bar in the margin |
| Inline and fenced code | Distinct background; fenced blocks are highlighted |
| Tables | Box-drawing borders, with cell text wrapped to fit |
| Links | Underlined; the address appears in the status bar when selected |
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
- Selecting an image placeholder opens a local image in the desktop's default viewer, where there is one. Remote images are never downloaded.
- The source is always one key away, so a placeholder does not make content unreachable.

### 4.7 Configuration

Settings, key bindings and colour themes are TOML files under `~/.config/glyphed/`. They are edited in the editor itself and applied on save. An invalid file produces an error message, and the last valid settings stay in use. v0.1 includes one light and one dark theme.

### 4.8 Keyboard and mouse

Many terminals cannot distinguish `Ctrl+Shift+P` from `Ctrl+P`, treat `Ctrl+H` as Backspace and `Ctrl+M` as Enter, or keep some shortcuts for themselves. Three rules follow:

1. **Every default shortcut works in a basic terminal.** This is why some differ from Sublime Text.
2. **Every action is in the command palette,** so none depends on a shortcut that a terminal might intercept.
3. **Sublime's own shortcuts are added as alternatives** (for example `Ctrl+Shift+P` and `Ctrl+Shift+F`) where the terminal supports the kitty keyboard protocol and does not reserve them.

The mouse can place the cursor, select text, scroll, switch tabs, use the tree and resize panels. Every mouse action has a keyboard equivalent. Holding `Shift` usually bypasses the editor and uses the terminal's own selection.

## 5. Quality targets

These are starting targets, not measurements. Milestone M0 records the reference machine and confirms or revises them.

| Measure | Target |
|---|---|
| Start to an editable screen | under 50 ms |
| Key press to screen update written to the terminal, 95th percentile | under 16 ms |
| Open a 10 MB file | under 200 ms |
| Memory with one small file open | under 50 MB |
| Largest supported file | 100 MB |
| First project search results, 10,000 files | under 200 ms |
| CPU use when idle | about 0%; redraw only on change |
| Release binary | under 25 MB, mostly highlighting grammars |

The terminal adds its own delay, which the editor cannot control. Only changed cells are sent, which keeps the editor responsive over SSH.

Highlighting and Markdown preview may switch off for very large files, with a status bar message.

**Safety and privacy.** Our own crates forbid `unsafe` code, except in small, documented modules where a platform requires it. The editor collects no telemetry and makes no network requests.

**Accessibility.** All v0.1 functions work from the keyboard. Themes can use the terminal's own colours, and colour is never the only signal. Text size is set in the terminal. Full-screen terminal programs work poorly with screen readers, and v0.1 does not solve this.

## 6. Architecture

### 6.1 Structure

A Cargo workspace separates editing logic from the interface:

| Crate | Responsibility |
|---|---|
| `glyphed-core` | Buffers, selections, edits, undo, in-file search. No interface or file access |
| `glyphed-project` | File loading and saving, file tree, watching, project search |
| `glyphed-syntax` | Highlighting and the parsed Markdown model |
| `glyphed-tui` | Terminal input, drawing, panels, preview |
| `glyphed` | The program: configuration, commands and wiring |

The separation also leaves room for a graphical version later, without rewriting the core.

Four rules hold the design together:

1. **The interface thread never waits** for disk, search, parsing or another process. Background work reports back by message.
2. **Every action is a named command.** Shortcuts and the palette use the same list.
3. **Every edit is a transaction against a numbered buffer version.** Undo, highlighting, multiple cursors and language servers all rely on this.
4. **Background results carry the version they were computed from,** so stale results can be discarded or adjusted.

Text is stored in a rope, a tree structure that keeps edits fast at any file size. Background tasks can take cheap snapshots of it.

### 6.2 Interface toolkit

**Recommendation:** `ratatui` for layout and drawing, with `crossterm` for terminal input and output. `ratatui` is widely used, sends only changed cells, and supplies basic building blocks such as lists, tables and scrollbars. `crossterm` supports the kitty keyboard protocol, mouse input and bracketed paste.

We write the editing area, tree, input fields and Markdown preview ourselves. Existing text-area widgets are not designed for multiple cursors, large files or incremental highlighting.

**Alternative considered:** using `crossterm` alone gives more control over drawing, but means rebuilding layout and change tracking. It is the fallback if `ratatui` misses the latency target in M0.

### 6.3 Candidate dependencies

Versions are the latest stable releases on crates.io on 2026-12-27, except where noted.

| Purpose | Crate | Version | Notes |
|---|---|---|---|
| Text storage | `ropey` | 1.6.1 | 2.0 is in beta; stay on 1.x |
| Layout and drawing | `ratatui` | 0.30.2 | |
| Terminal input and output | `crossterm` | 0.29.0 | `ratatui` 0.30 accepts 0.28 or 0.29 |
| Character boundaries and widths | `unicode-segmentation`, `unicode-width` | 1.14.0, 0.2.3 | |
| Highlighting | `tree-sitter` | 0.27.3 | Updates incrementally after each edit |
| Markdown | `pulldown-cmark` | 0.13.6 | Reports source positions, which MD-7 needs |
| Project search | `grep-searcher`, `grep-regex`, `ignore` | 0.1.18, 0.1.15, 0.4.35 | The libraries behind ripgrep |
| File watching | `notify` | 9.0.1 | |
| System trash | `trash` | 5.4.2 | For TREE-4 |
| Desktop clipboard | `arboard` | 3.7.0 | Local sessions only; OSC 52 is written directly |
| Encodings | `encoding_rs`, `chardetng` | 0.8.44, 1.0.0 | |
| Temporary files | `tempfile` | 3.27.0 | |

The minimum Rust version is set at M0; the ripgrep libraries already require 1.96.

In-file and project search should share one regular-expression syntax. The Rust `regex` family guarantees linear-time matching but has no look-around or backreferences, which Sublime Text users may miss. We accept that limit for v0.1.

## 7. Language servers (discussion)

The Language Server Protocol (LSP) lets an editor obtain completion, diagnostics, go to definition, hover text and renaming from a separate program, such as `rust-analyzer`.

**In favour:** one integration covers many languages. Servers run in their own process, so a crash does not take the editor down.

**Costs:**

- Servers can use far more memory than the editor itself, often gigabytes on large projects.
- Starting, restarting and stopping servers reliably is a substantial piece of work.
- Servers vary in how they interpret the protocol.
- LSP positions default to UTF-16 units, while our text is UTF-8, so conversion must be exact.

**Recommendation: adopt LSP in v0.2 as an optional feature.** Servers start only for languages the user enables, and are never downloaded automatically. Editing never waits for a server.

**Security.** Some servers run code from the project they analyse; `rust-analyzer`, for example, runs build scripts. Servers therefore stay off in each project folder until the user trusts it.

| Stage | Features |
|---|---|
| First | Document synchronisation, diagnostics, hover, go to definition |
| Second | Completion, find references, document symbols |
| Third | Rename, formatting, code actions |

Diagnostics are the errors and warnings that a server reports. The editor would display them, but would not run separate linters.

v0.1 prepares for this through versioned edits and tested UTF-8 to UTF-16 conversion in `glyphed-core`. It contains no LSP code.

## 8. Testing

- **Core:** unit tests, plus property tests that apply random edits and check that undo restores the original text.
- **Files:** tests for failed saves, permissions, symbolic links, encodings and line endings. FILE-6 is tested by forcing failures at each step.
- **Project replace:** tests that files changed after a search are skipped, and that failures are reported.
- **Markdown:** the CommonMark examples checked against the parsed model, plus stored screen snapshots covering every supported element and every placeholder.
- **Terminal:** screen snapshots at several sizes; automated runs in a pseudo-terminal that check start-up, resizing and terminal restoration after a crash; a manual shortcut check in each test terminal.
- **Performance:** automated benchmarks for the section 5 targets, tracked over time.
- **CI:** formatting, `clippy`, tests and a dependency licence and vulnerability check on every pull request.

## 9. Milestones

| Milestone | Outcome | Done when |
|---|---|---|
| M0 Prototype | Showing and editing a 10 MB file in the terminal | Toolkit and default shortcuts confirmed in the test terminals; section 5 targets confirmed or revised |
| M1 Editor | Files, recovery copies, editing, tabs, undo, settings | We can use it to edit its own source |
| M2 Search and project | In-file find and replace, tree, project search and replace | Sections 4.3 to 4.5 pass |
| M3 Highlighting and Markdown | Syntax highlighting and preview | EDIT-8 and section 4.6 pass, including every placeholder |
| M4 Release | Performance work, packaging | Acceptance criteria met |

### Acceptance criteria for v0.1

1. Every Must requirement is implemented and has a test or a written manual check.
2. The section 5 targets, as confirmed at M0, are met on the reference machine.
3. No known defect can lose or corrupt user data.
4. The editor has been used for its own development for two weeks.

## 10. Risks

| Risk | Effect | Response |
|---|---|---|
| Terminals differ in keys, colours and mouse support | Shortcuts or display break for some users | Rules in section 4.8; test in each listed terminal |
| The editor and terminal disagree on a character's width | Misplaced cursor or damaged display | Test wide characters and emoji; offer a redraw command |
| Clipboard access fails over SSH or tmux | Copy appears to do nothing | Fall back to the internal clipboard and say so |
| The terminal closes with unsaved work | Lost edits | Recovery copies (FILE-9) are a Must |
| The preview shows too little of image-heavy documents | Preview is less useful | Informative placeholders; open images externally |
| Scope grows towards a full IDE | v0.1 never ships | Section 3 exclusions; new features go to later versions |

## 11. Decisions

| Decision | Choice |
|---|---|
| Name | glyphed |
| Interface | Terminal application, not graphical |
| Unsupported Markdown | Shown as placeholders |
| Multiple cursors | Included in v0.1 |
| Linter integration | Dropped |
| Platform | Linux only |
| Licence | MIT |

There are no open questions.
