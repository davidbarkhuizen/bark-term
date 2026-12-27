# M0 prototype: results

Status: complete. The decisions and problems found here are carried into M1.

Reference machine: AMD Ryzen 7 3700U, 5.2 GiB of memory available to Linux, NVMe disk, kernel 7.0, Rust 1.101. Measured on 2026-12-27 with `tools/measure.py`, using files already in the disk cache. Times stop when the program writes its output, so they leave out the terminal's own delay.

## Targets

| Measure | Target | Measured | Result |
|---|---|---|---|
| Start to an editable screen | under 50 ms | 10 ms median, 14 ms worst | Met |
| Key press to screen update, highlighted 10 MB file, 95th percentile | under 16 ms | 1.3 ms | Met |
| Open a 10 MB file | under 200 ms | 44 ms | Met |
| Memory with one small file open | under 50 MB | 5 MB | Met |
| Memory for a 100 MB file, just after opening | under 300 MB | 120 MB, with a 219 MB peak while loading | Met |
| 10 MB on a single line | editable | 0.9 ms per key press, 95th percentile | Met |
| Processor use when idle | about 0% | 0.0% | Met |
| Program size, with highlighting for all languages | under 10 MB | 3.4 MB | Met |
| Project search, 10,000 files | under 500 ms | not built yet | M2 |

The prototype has fewer features than v0.1 will, so expect these figures to rise.

In-file search of a 100 MB file took 32 ms for plain text with no matches, 156 ms for an expression with 192,000 matches, and 1.9 s for one with 11.5 million matches. It runs in the background and can be cancelled.

## Findings

**1. A syntax tree is the wrong tool for highlighting, so it was replaced.** The first version used `tree-sitter`, which keeps an entry for every word and symbol in the file. The prototype now uses a scanner of its own that reads line by line (specification, section 6.3).

| 10 MB Rust file | `tree-sitter` | Own scanner |
|---|---|---|
| Memory for the whole program | 390 MB | 16 MB |
| Until the program is idle after opening | 3.6 s | under 0.1 s |
| Program size | 10.5 MB | 3.4 MB |

`syntect`, a line-by-line library, was also tried on a 2 MB file. It used little memory but took 3 to 12 seconds, depending on its regular expression engine.

The scanner works at every supported size. Jumping straight to the end of a file means scanning all of it first, in the background: 0.4 s for 10 MB and 3.5 s for 100 MB. Until then, the text is shown without colours.

To check accuracy, its comments and strings were compared with `tree-sitter` on about 3,900 real files found on the reference machine, and the mistakes this showed were fixed. In the last run for each language:

| Language | Files | Text that differs |
|---|---|---|
| Rust, Python, JSON, CSS | 1,428 | 0.000% |
| JavaScript | 298 | 0.005% |
| YAML | 63 | 0.058% |
| Shell | 289 | 0.29% |
| TypeScript | 77 | 0.5% |
| HTML | 261 | 0.9% |
| TOML | 300 | 1.0% |

The HTML, TOML and TypeScript figures are mostly deliberate or come from the comparison itself: scripts inside HTML are now coloured, TOML headings have one colour, and the comparison counted the type name `string` as a string. Markdown has unit tests but was not compared. Known limit: in shell, quotes nested inside `"$(...)"` are not followed.

**2. `Alt+S` can type an "s" into the text.** When the two bytes of the shortcut arrive 50 ms apart, as they can on a slow connection, `crossterm` reports `Esc` and then "s". This is the problem predicted in section 6.2. Working over SSH is a requirement (SSH-2), so M1 will parse terminal input itself. That also fixes the `Shift+F3` problem.

**3. `ratatui` is suitable.** It met every target with room to spare. No change is needed.

**4. Flags can leave a stray character on screen.** Run inside GNOME's terminal library (VTE 0.84), the prototype was edited with several kinds of emoji on screen:

- GNOME draws a joined emoji such as 👩‍👩‍👧 6 columns wide and ❤️ 1 column wide, where glyphed expects 2. The rest of the line stays correct.
- When a line containing a flag moves left by one column, part of the old flag stays on screen until that part of the line is redrawn. The text itself is not affected.

This breaks EDIT-9. M1 will redraw the whole line when it changes and contains such characters, with a test that runs in the same library.

**5. Copying can go to the wrong place in a tmux session that is used both locally and over SSH.** glyphed decides whether it is remote from variables that tmux keeps from when the session was started. The internal clipboard always works. M1 should ask tmux instead.

## Terminal checks

Made with `cargo run --release -- --check`, which asks for each default shortcut in turn, then checks the mouse, pasting, character widths and the clipboard.

| Terminal | Shortcuts | Mouse | Paste | Widths | Clipboard after exit |
|---|---|---|---|---|---|
| Ptyxis 50.1 | 58 of 58 | Works | Works; line ends arrive as CR | 6 of 8 agree | Works |
| Ptyxis 50.1, over SSH to the same machine | 58 of 58 | Works | Works; line ends arrive as CR | 6 of 8 agree | Not copied, as expected: Ptyxis ignores OSC 52 |
| tmux 3.6a in VTE 0.84, default settings | 58 of 58 | Works | Works; line ends arrive as CR | 8 of 8 agree | Not tested |

The Ptyxis checks were made by hand. The tmux check was automated: real tmux ran inside VTE, the library that Ptyxis uses, with the key codes that VTE sends.

Neither SSH nor tmux was tested with network delay beyond the split-shortcut test in finding 2.
