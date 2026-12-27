# M0 prototype: results

Status: automated checks done, and GNOME checked locally and over SSH; other terminals and tmux still to do.

Reference machine: AMD Ryzen 7 3700U, 5.2 GiB of memory available to Linux, NVMe disk, kernel 7.0, Rust 1.101. Measured on 2026-12-27 with `tools/measure.py`, using files already in the disk cache. Times stop when the program writes its output, so they leave out the terminal's own delay.

## Targets

| Measure | Target | Measured | Result |
|---|---|---|---|
| Start to an editable screen | under 50 ms | 7 ms median, 17 ms worst | Met |
| Key press to screen update, highlighted 10 MB file, 95th percentile | under 16 ms | 1.5 ms | Met |
| Open a 10 MB file | under 200 ms | 40 ms | Met |
| Memory with one small file open | under 50 MB | 8 MB | Met |
| Memory for a 100 MB file, just after opening | under 300 MB | 120 MB, with a 219 MB peak while loading | Met |
| 10 MB on a single line | editable | 1.0 ms per key press, 95th percentile | Met |
| Processor use when idle | about 0% | 0.0% | Met |
| Program size, with all grammars | under 25 MB | 10.5 MB | Met |
| Project search, 10,000 files | under 500 ms | not built yet | M2 |

The prototype has fewer features than v0.1 will, so expect these figures to rise.

In-file search of a 100 MB file took 38 ms for plain text with no matches, 158 ms for an expression with 192,000 matches, and 1.8 s for one with 11.5 million matches. It runs in the background and can be cancelled.

## Findings

**1. Highlighting uses about 40 times the file's size in memory.** The colours also take a while to appear, although typing is never held up.

| Highlighted file | Memory | Time until coloured |
|---|---|---|
| 1 MB | 46 MB | 0.4 s |
| 2 MB | 84 MB | 0.7 s |
| 5 MB | 198 MB | 1.9 s |
| 10 MB | 390 MB | 3.6 s |

The specification now switches highlighting off above 2 MB instead of 10 MB. The prototype has no limit, so that it can be measured.

**2. `Alt+S` can type an "s" into the text.** When the two bytes of the shortcut arrive 50 ms apart, as they can on a slow connection, `crossterm` reports `Esc` and then "s". This is the problem predicted in section 6.2. Working over SSH is a requirement (SSH-2), so M1 will parse terminal input itself. That also fixes the `Shift+F3` problem.

**3. `ratatui` is suitable.** It met every target with room to spare. No change is needed.

**4. Highlighting Markdown needs two grammars.** The prototype uses only the one for block structure, so bold text and links are not coloured. This belongs in M3.

**5. Flags can leave a stray character on screen.** Run inside GNOME's terminal library (VTE 0.84), the prototype was edited with several kinds of emoji on screen:

- GNOME draws a joined emoji such as 👩‍👩‍👧 6 columns wide and ❤️ 1 column wide, where glyphed expects 2. The rest of the line stays correct.
- When a line containing a flag moves left by one column, part of the old flag stays on screen until that part of the line is redrawn. The text itself is not affected.

This breaks EDIT-9. M1 will redraw the whole line when it changes and contains such characters, with a test that runs in the same library.

## Still to check in real terminals

The checker passes in a simulated terminal, with all 58 default shortcuts recognised. All 58 also work in GNOME's terminal. Others may keep some for themselves, so run this in kitty, Alacritty and tmux. The SSH run had no network delay, so it does not cover the split shortcuts in finding 2:

```
cargo run --release -- --check
```

It asks for each shortcut in turn, then checks the mouse, pasting, character widths and the clipboard. It prints a report at the end.

| Terminal | Shortcuts | Mouse | Paste | Widths | Clipboard after exit |
|---|---|---|---|---|---|
| GNOME (VTE 0.84, local) | 58 of 58 | Works | Works; line ends arrive as CR | 6 of 8 agree | Works |
| kitty | | | | | |
| Alacritty | | | | | |
| tmux | | | | | |
| GNOME (VTE 0.84), over SSH to the same machine | 58 of 58 | Works | Works; line ends arrive as CR | 6 of 8 agree | Not copied, as expected: VTE ignores OSC 52 |
| Over SSH, in tmux | | | | | |

M0 is done when this table is filled in and any failing shortcuts have been replaced.
