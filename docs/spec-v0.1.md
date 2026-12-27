# text-editor: v0.1 specification

| | |
|---|---|
| Status | Draft for review |
| Date | 2026-12-27 |
| Owner | David Barkhuizen |

## 1. Summary

text-editor is a small, fast desktop text editor written in Rust. It behaves like Sublime Text: a modeless editor in its own window, with tabs, a project tree, strong search, and settings kept in plain text files. It also renders Markdown natively, without a browser engine.

v0.1 delivers file handling, editing, find and replace (in a file and across a project), the project tree, syntax highlighting, and Markdown preview. Linting follows in v0.2 and language servers in v0.3. v0.1 includes only the groundwork they need.

Decisions that need the owner's input are in [section 12](#12-open-questions).

## 2. Analysis of the brief

| Brief | Interpretation | Release |
|---|---|---|
| Rust, for performance and safety | Rust throughout; measurable performance targets (section 5) | v0.1 |
| Create, load, edit, save, save as | Section 4.1, including protection against data loss | v0.1 |
| Like Sublime Text, not Vim | Modeless editing, standard shortcuts, multiple cursors, command palette | v0.1 |
| Find, and find and replace, in file and project folder | Sections 4.3 and 4.4 | v0.1 |
| Project tree panel | Section 4.5 | v0.1 |
| Native Markdown rendering | Drawn by the editor's own renderer, with no webview | v0.1 |
| Code linting plugins, "ideally" | Run existing linters as external programs (section 7) | v0.2 |
| Discuss language-server integration | Discussed in section 8; recommended | v0.3 |
| "Text-mode based like Sublime" | See below | v0.1 |

**"Text-mode based like Sublime" is ambiguous.** "Text mode" often means running inside a terminal, but Sublime Text is a graphical application. This spec takes the comparison with Sublime as the deciding clue: a native window whose interface is centred on text, with no toolbars or settings dialogs, and configuration in text files.

Markdown preview supports this reading, because a terminal cannot reliably show different font sizes or images. If a terminal application was intended, sections 4.6 and 6.2 change substantially. The core in section 6.1 does not, because it has no dependency on the interface.

**The brief is silent on** syntax highlighting, undo, platforms and crash recovery. The first two are included because a Sublime-like editor is not usable for code without them. Platforms and crash recovery are covered in sections 3 and 4.1.

## 3. Scope

**Platforms.** Linux (Wayland and X11) is the primary platform for v0.1. The code should stay portable, and CI should build for macOS and Windows, but neither is a supported v0.1 release.

**Not in v0.1:**

- Linting and language servers (planned: v0.2 and v0.3)
- Third-party plugins that run inside the editor
- Git integration, debugger, integrated terminal
- Vim emulation
- Remote or collaborative editing
- WYSIWYG Markdown editing: preview is read-only
- Split panes, apart from the Markdown preview
- Compatibility with Sublime Text packages

## 4. Functional requirements

Requirement IDs are stable, so that issues and tests can refer to them. **Must** items define v0.1. **Should** items can slip without blocking the release.

Shortcuts are Linux defaults and can be changed.

### 4.1 Files

| ID | Requirement | Priority |
|---|---|---|
| FILE-1 | Create an untitled buffer (`Ctrl+N`) | Must |
| FILE-2 | Open a file by dialog (`Ctrl+O`), command line, or project tree | Must |
| FILE-3 | Save (`Ctrl+S`); an untitled buffer goes to Save As | Must |
| FILE-4 | Save As (`Ctrl+Shift+S`), confirming before replacing an existing file | Must |
| FILE-5 | Ask to save, discard or cancel when closing a modified buffer | Must |
| FILE-6 | A failed save leaves the original file intact, keeps the buffer modified, and shows the error | Must |
| FILE-7 | Detect changes made by other programs: reload if the buffer is unmodified, otherwise ask | Must |
| FILE-8 | Preserve encoding, byte-order mark, line endings and final newline unless the user changes them | Must |
| FILE-9 | Keep recovery copies of modified buffers, and offer them after a crash | Should |
| FILE-10 | Reopen the previous session's project and tabs | Should |

**Saving.** Write to a temporary file in the same folder, flush it to disk, then rename it over the original. Follow symbolic links to the real file, and keep its permissions. A rename breaks hard links and can lose ownership or extended attributes. Where these cannot be preserved, or the folder is not writable, write in place after making a recovery copy.

**Encoding.** UTF-8 is the default. UTF-16 is recognised by its byte-order mark. Other encodings are detected on a best-effort basis and shown in the status bar, where the user can correct them. If the text contains characters that the file's encoding cannot represent, the save stops and offers UTF-8. Files that look binary are not opened as text without confirmation.

"File CRUD" in the brief lists create, load, edit and save, but not delete. Deleting is handled in the project tree (TREE-4).

### 4.2 Editing

| ID | Requirement | Priority |
|---|---|---|
| EDIT-1 | Modeless insertion, deletion and selection by keyboard and mouse | Must |
| EDIT-2 | Undo and redo, grouped into sensible steps, kept after saving | Must |
| EDIT-3 | Cut, copy and paste through the system clipboard | Must |
| EDIT-4 | Multiple cursors: `Ctrl+D` for the next match, `Ctrl+click` to add one | Must |
| EDIT-5 | Tabs for open files, with a marker for modified ones | Must |
| EDIT-6 | Line numbers, current-line highlight, optional soft wrap | Must |
| EDIT-7 | Automatic indentation; tabs or spaces, detected per file | Must |
| EDIT-8 | Syntax highlighting that never blocks typing | Must |
| EDIT-9 | Unicode-correct cursor movement, and input methods for languages such as Japanese | Must |
| EDIT-10 | Command palette (`Ctrl+Shift+P`), and go to line (`Ctrl+G`) | Must |
| EDIT-11 | Fuzzy file open within the project (`Ctrl+P`) | Should |
| EDIT-12 | Move, duplicate, and comment or uncomment lines | Should |
| EDIT-13 | Column selection, bracket matching | Should |

Initial highlighting covers Rust, Python, JavaScript, TypeScript, JSON, TOML, YAML, HTML, CSS, shell and Markdown. Other files open as plain text.

### 4.3 Find and replace in a file

| ID | Requirement | Priority |
|---|---|---|
| FIND-1 | Find bar (`Ctrl+F`) with results highlighted while typing | Must |
| FIND-2 | Next and previous match (`F3`, `Shift+F3`), with a match count | Must |
| FIND-3 | Options for case, whole word and regular expression | Must |
| FIND-4 | Replace one or all (`Ctrl+H`); Replace All is one undo step | Must |
| FIND-5 | Capture groups in regular-expression replacements | Must |
| FIND-6 | An invalid expression shows an error in the find bar | Must |
| FIND-7 | Limit find and replace to the selection | Should |

### 4.4 Find and replace in a project

| ID | Requirement | Priority |
|---|---|---|
| PROJ-1 | Search all project files (`Ctrl+Shift+F`), with the options in FIND-3 | Must |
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
| TREE-6 | Toggle the panel (`Ctrl+B`) and resize it | Must |
| TREE-7 | Show or hide hidden and ignored files | Should |

If the trash is unavailable, permanent deletion needs a separate confirmation. The tree must not loop on symbolic links that point back to a parent folder. v0.1 supports one project folder per window.

### 4.6 Markdown preview

| ID | Requirement | Priority |
|---|---|---|
| MD-1 | Toggle a preview beside the source (`Ctrl+Shift+M`) | Must |
| MD-2 | Render CommonMark, plus GitHub-style tables, task lists and strikethrough | Must |
| MD-3 | Update the preview while typing without slowing the editor | Must |
| MD-4 | Highlight fenced code blocks | Must |
| MD-5 | Open web links in the browser and relative file links in the editor | Must |
| MD-6 | Show local images | Should |
| MD-7 | Keep source and preview scroll positions in step | Should |

The preview is drawn with the same text and graphics code as the editor. Embedded HTML appears as plain text. Remote images are not downloaded, because opening a document should not make network requests. Diagrams and mathematics are out of scope.

### 4.7 Configuration

Settings, key bindings and colour themes are TOML files under `~/.config/text-editor/`. They are edited in the editor itself and applied on save. An invalid file produces an error message, and the last valid settings stay in use. v0.1 includes one light and one dark theme.

## 5. Quality targets

These are starting targets, not measurements. Milestone M0 records the reference machine and confirms or revises them.

| Measure | Target |
|---|---|
| Cold start to an editable window | under 200 ms |
| Key press to submitted frame, 95th percentile | under 16 ms |
| Open a 10 MB file | under 200 ms |
| Memory with one small file open | under 150 MB |
| Largest supported file | 100 MB |
| First project search results, 10,000 files | under 200 ms |
| CPU use when idle | about 0%; redraw only on change |
| Release binary | under 30 MB |

Highlighting and Markdown preview may switch off for very large files, with a status bar message.

**Safety and privacy.** Our own crates forbid `unsafe` code, except in small, documented modules where a platform requires it. The editor collects no telemetry and makes no network requests.

**Accessibility.** All v0.1 functions work from the keyboard, and text size and contrast are adjustable. Screen-reader support is not a v0.1 commitment, but it affects the choice of interface toolkit (section 6.2).

## 6. Architecture

### 6.1 Structure

A Cargo workspace separates editing logic from the interface:

| Crate | Responsibility |
|---|---|
| `editor-core` | Buffers, selections, edits, undo, in-file search. No interface or file access |
| `editor-project` | File loading and saving, file tree, watching, project search |
| `editor-syntax` | Highlighting and the parsed Markdown model |
| `editor-ui` | Window, input, drawing, panels, preview |
| `text-editor` | The program: configuration, commands and wiring |

Four rules hold the design together:

1. **The interface thread never waits** for disk, search, parsing or another process. Background work reports back by message.
2. **Every action is a named command.** Shortcuts, the palette and later plugins all use the same list.
3. **Every edit is a transaction against a numbered buffer version.** Undo, highlighting, multiple cursors and language servers all rely on this.
4. **Background results carry the version they were computed from,** so stale results can be discarded or adjusted.

Text is stored in a rope, a tree structure that keeps edits fast at any file size. Background tasks can take cheap snapshots of it.

### 6.2 Interface toolkit

This is the decision with the greatest effect on cost.

| Option | Advantages | Disadvantages |
|---|---|---|
| **`winit` + `wgpu` + `cosmic-text`** | Full control over latency, text and memory; small set of concepts | We build every control: tree, tabs, input fields, scrolling |
| **`egui`** | Controls, input and accessibility hooks included; quickest route to a working editor | Its text widget does not suit large files, so the editing area is custom anyway; rich Markdown layout is constrained |
| **`gpui`** | Created for the Zed editor, so proven for this use | Shaped by Zed's needs; heavier dependency |
| **`iced`** | Clean application model | Custom editing area needed; less control over latency |
| **Webview (Tauri, Electron)** | Easiest Markdown and interface work | Conflicts with the lightweight and native goals |

**Recommendation:** `winit` + `wgpu` + `cosmic-text`, with `egui` as the fallback. The editing area and Markdown preview must be custom under either option, and direct control best serves the speed goal. The cost is building the surrounding controls ourselves.

M0 tests this before we commit. Switch to `egui` if the prototype misses the latency or memory target, or if input methods or basic controls prove disproportionately expensive.

### 6.3 Candidate dependencies

Versions are the latest stable releases on crates.io on 2026-12-27, except where noted.

| Purpose | Crate | Version | Notes |
|---|---|---|---|
| Text storage | `ropey` | 1.6.1 | 2.0 is in beta; stay on 1.x |
| Window and input | `winit` | 0.30.13 | 0.31 is in beta |
| Graphics | `wgpu` | 30.x | 31.0.1 is out, but `glyphon` 0.12 requires 30 |
| Text layout | `cosmic-text` | 0.19.0 | Matches `glyphon` 0.12 |
| Text drawing | `glyphon` | 0.12.0 | Connects `cosmic-text` to `wgpu` |
| Highlighting | `tree-sitter` | 0.27.3 | Updates incrementally after each edit |
| Markdown | `pulldown-cmark` | 0.13.6 | Reports source positions, which MD-7 needs |
| Project search | `grep-searcher`, `grep-regex`, `ignore` | 0.1.18, 0.1.15, 0.4.35 | The libraries behind ripgrep |
| File watching | `notify` | 9.0.1 | |
| File dialogs | `rfd` | 0.18.0 | |
| Clipboard | `arboard` | 3.7.0 | |
| Encodings | `encoding_rs`, `chardetng` | 0.8.44, 1.0.0 | |
| Temporary files | `tempfile` | 3.27.0 | |

Upgrades to `wgpu`, `cosmic-text` and `glyphon` must be made together. The minimum Rust version is set at M0; the ripgrep libraries already require 1.96.

In-file and project search should share one regular-expression syntax. The Rust `regex` family guarantees linear-time matching but has no look-around or backreferences, which Sublime Text users may miss. We accept that limit for v0.1.

## 7. Linting (v0.2)

**Recommendation: treat a linter as an external program described by a configuration file.** Most linters already run from the command line, so this supports many of them without a plugin system. For example (the format is illustrative):

```toml
[linter.ruff]
languages = ["python"]
command = ["ruff", "check", "--output-format=json", "--stdin-filename", "{file}", "-"]
input = "stdin"
parser = "ruff-json"
run_on = "save"
```

Built-in parsers would cover a few common JSON formats, with a regular-expression parser for `file:line:column: message` output. Results become diagnostics: a position, severity, message and source, shown as underlines, gutter marks and a problems list. Language servers will feed the same model.

**Security.** Linters execute code, and some load configuration or plugins from the project. Project-supplied commands therefore stay disabled until the user trusts that folder. Commands run directly rather than through a shell, with a time limit.

Plugins that run inside the editor are deferred. If they are needed later, WebAssembly is the leading candidate, because it can be sandboxed and is not tied to one language.

## 8. Language servers (discussion)

The Language Server Protocol (LSP) lets an editor obtain completion, diagnostics, go to definition, hover text and renaming from a separate program, such as `rust-analyzer`.

**In favour:** one integration covers many languages. Servers run in their own process, so a crash does not take the editor down.

**Costs:**

- Servers can use far more memory than the editor itself, often gigabytes on large projects.
- Starting, restarting and stopping servers reliably is a substantial piece of work.
- Servers vary in how they interpret the protocol.
- LSP positions default to UTF-16 units, while our text is UTF-8, so conversion must be exact.

**Recommendation: adopt LSP in v0.3 as an optional feature.** Servers start only for languages the user enables, are never downloaded automatically, and follow the folder trust rule in section 7. Editing never waits for a server.

| Stage | Features |
|---|---|
| First | Document synchronisation, diagnostics, hover, go to definition |
| Second | Completion, find references, document symbols |
| Third | Rename, formatting, code actions |

Linters come first because they are simpler and prove the diagnostics model. They also remain useful afterwards, as not every linter has a server.

v0.1 prepares for this through versioned edits and tested UTF-8 to UTF-16 conversion in `editor-core`. It contains no LSP code.

## 9. Testing

- **Core:** unit tests, plus property tests that apply random edits and check that undo restores the original text.
- **Files:** tests for failed saves, permissions, symbolic links, encodings and line endings. FILE-6 is tested by forcing failures at each step.
- **Project replace:** tests that files changed after a search are skipped, and that failures are reported.
- **Markdown:** the CommonMark examples checked against the parsed model, plus image comparisons for a small sample.
- **Performance:** automated benchmarks for the section 5 targets, tracked over time.
- **CI:** formatting, `clippy`, tests and a dependency licence and vulnerability check on every pull request.

## 10. Milestones

| Milestone | Outcome | Done when |
|---|---|---|
| M0 Prototype | Window showing and editing a 10 MB file | Toolkit chosen; section 5 targets confirmed or revised |
| M1 Editor | Files, editing, tabs, undo, settings | We can use it to edit its own source |
| M2 Search and project | In-file find and replace, tree, project search and replace | Sections 4.3 to 4.5 pass |
| M3 Highlighting and Markdown | Syntax highlighting and preview | EDIT-8 and section 4.6 pass |
| M4 Release | Recovery, performance work, packaging | Acceptance criteria met |

### Acceptance criteria for v0.1

1. Every Must requirement is implemented and has a test or a written manual check.
2. The section 5 targets, as confirmed at M0, are met on the reference machine.
3. No known defect can lose or corrupt user data.
4. The editor has been used for its own development for two weeks.

## 11. Risks

| Risk | Effect | Response |
|---|---|---|
| Building our own controls takes longer than expected | Delays every later milestone | M0 decision point, with `egui` as fallback |
| Input methods, font fallback and right-to-left text are hard to get right | Unusable for some languages | Use `cosmic-text`; test input methods in M0 |
| Graphics drivers are missing or faulty | Editor does not start | Test `wgpu` on a software Vulkan driver in M0; show a clear error |
| `wgpu` start-up time or memory exceeds the targets | Misses the lightweight goal | Measure in M0; consider a CPU renderer |
| Scope grows towards a full IDE | v0.1 never ships | Section 3 exclusions; new features go to later versions |

## 12. Open questions

| # | Question | Assumed in this draft |
|---|---|---|
| 1 | Is this a graphical application like Sublime Text, or one that runs in a terminal? | Graphical |
| 2 | Is Linux alone enough for v0.1? | Yes; macOS and Windows build in CI only |
| 3 | Can linting wait for v0.2? | Yes |
| 4 | Which licence should the public repository use? | None chosen; `MIT OR Apache-2.0` recommended, as is usual for Rust |
| 5 | Is `text-editor` the final name? It is hard to search for and likely to clash with other packages | Working title |

Question 1 should be settled before M0 starts, and question 4 before accepting outside contributions.
