# The plan for v0.1

Written on 27 December 2026. Until 31 December 2026 this was part of the v0.1 specification, which is now [the specification](../spec.md) and [the architecture](../architecture.md). "Section 3" to "section 6" mean sections of that document, [as it last was](https://github.com/davidbarkhuizen/yoke/blob/v0.2.3/docs/spec-v0.1.md).

## The brief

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

## Milestones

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

## Risks

| Risk | Effect | Response |
|---|---|---|
| Terminals differ in keys, colours and mouse support | Shortcuts or display break for some users | Requirements in section 4.8; test in each listed terminal |
| The editor and terminal disagree on a character's width | Misplaced cursor or damaged display | Test wide characters and emoji; redraw command (EDIT-17) |
| Clipboard access fails over SSH or tmux | Copy appears to do nothing | Always set the internal clipboard; never claim that an SSH copy succeeded |
| The terminal closes with unsaved work | Lost edits | Recovery copies (FILE-9) |
| The preview shows too little of image-heavy documents | Preview is less useful | Informative placeholders that name the image and its path |
| Scope grows towards a full IDE | v0.1 never ships | Anything outside section 4 is refused |

## Decisions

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

The toolkit was `ratatui` from the start. Using `crossterm` alone was the fallback if it had missed the target for key presses in M0.
