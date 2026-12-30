# Windows line ends, and copying from dialogs

For release 0.1. Proposed and built on 30 December 2026. [Section 10](#10-decisions) says what the owner decided. "Today" means the code at `4ca1ffe`.

## 1. Summary

Two checks were left for 0.1: pasting text with Windows line ends (CRLF), and copying from a dialog to the desktop's clipboard. Both work today in the usual cases. Trying them also found four defects:

| | Defect | Where |
|---|---|---|
| 1 | Pasting CRLF text with tmux's own paste command doubles every line end | Any file, in tmux |
| 2 | Text copied from a CRLF file leaves yoke with CRLF, which causes defect 1 when it goes through tmux | Any CRLF file |
| 3 | Code that is selected in a dialog is copied with spaces instead of tabs. A Makefile copied that way does not work | Dialogs |
| 4 | Control characters in a reply are shown as symbols, but Copy Reply and Copy LLM Dialog copy them as they are | Dialogs |

One smaller thing: `Ctrl+C` in the text with nothing to copy says nothing, so it looks as if it had worked.

There is one new setting, with a command to change it: whether copied text has Linux or Windows line ends. There is no new dependency and no new key.

## 2. What was tried

On 30 December 2026, with a debug build of `4ca1ffe`. The desktop was a private X server, so the real clipboard was not touched. A second yoke pasted what the first one copied, and saved it.

**Pasting `a`, `b`, an empty line and `c`, into a file with LF:**

| Way | Copied text | Result |
|---|---|---|
| tmux 3.6, `paste-buffer -p`, which is what its paste key does | LF | Right |
| The same | CRLF | **Wrong:** `a\n\nb\n\n\n\nc\n\n` |
| The same with `-r`, which leaves line ends alone | CRLF | Right |
| VTE 0.84, the library of Ptyxis | CRLF | It sends one CR for each line end, which yoke reads correctly |
| Copied in a yoke in tmux from a CRLF file, pasted in another with tmux | CRLF | **Wrong**, doubled as above |
| `Ctrl+V` through the desktop's clipboard | CRLF | Right |

**Copying from a dialog that was opened again:**

| Way | Reached the other program | Remarks |
|---|---|---|
| Copy LLM Dialog | Yes | Control characters were copied as they are |
| Copy Reply | Yes | The same |
| `F9`, `Ctrl+A`, `Ctrl+C` | Yes | Tabs became spaces |
| Pasting after the first yoke had quit | No | This X server has no clipboard manager, which would keep the text. For copies from files, check 2 passed on the real desktop |

**Not tried:** copying from a dialog on the real Wayland desktop, and over SSH. Section 8 has checks for them.

## 3. Requirements

| ID | Requirement |
|---|---|
| EDIT-22 | A paste has as many line ends as the text that was copied, also with tmux's paste command where yoke can ask that tmux |
| EDIT-23 | Text that is copied for other programs has Linux line ends (LF) or Windows line ends (CRLF), as the user chooses. Linux is the default. Pasting it in yoke gives the line ends of the file it goes to |
| EDIT-24 | Copying or cutting when there is nothing to copy says so, and keeps the clipboard |
| LLM-14 | A tab in the messages of a dialog is copied as a tab |
| LLM-15 | Text copied from a dialog has no control characters except line ends and tabs |

What the main specification says stays true: in pasted text, CR, LF and CRLF all become the ending of the file.

## 4. Pasting with tmux (EDIT-22)

**Cause.** tmux replaces each LF in its buffer with CR, and leaves the CR before it. So CRLF arrives as two CR. yoke takes a lone CR as a line end, as it must, because that is how terminals send one.

**It cannot be seen in what arrives.** `a`, CRLF, `b` arrives exactly like `a`, an empty line, `b`. Halving the line ends would remove the empty lines between paragraphs, which is worse than today. So yoke must not guess.

**tmux knows.** It lists its buffers with their sizes, and gives out the text of each. That took about 10 ms.

yoke asks only if all of this is true:

- it runs in tmux (`TMUX` is set)
- the paste has two CR in a row, and no LF
- the paste goes to a text, not to a one-line field, which only takes the first line

Then:

1. The clipboard's thread runs `tmux list-buffers -F '#{buffer_size} #{buffer_name}'`, and keeps the buffers that have exactly as many bytes as the paste.
2. For each of these, newest first, it runs `tmux show-buffer -b NAME`, and replaces each LF with CR, as tmux does.
3. The first that is then identical to the paste is the original. yoke pastes it instead, with the usual change of line ends.
4. If none is identical, the paste goes in as it arrived.

| Situation | Result |
|---|---|
| CRLF text in a tmux buffer | Right |
| LF text with empty lines | Right, as today. The original is found, and has the same line ends |
| Two buffers fit, one with CRLF and one with empty lines | The newest is taken. This is very rare |
| The buffer was deleted while pasting (`paste-buffer -d`) | As today |
| The outer terminal's paste command, in tmux | tmux passes it on. No buffer fits, so it goes in as it arrived, which is right |
| tmux does not answer within 1 second | It goes in as it arrived |
| yoke on another machine over SSH, with tmux on the user's own | As today: yoke cannot ask that tmux. Text that was copied in yoke is right, unless the user chose Windows line ends |

**While it waits**, keys and further pastes are held back and then used in order, as with `Ctrl+V` (`Wait::Paste`). The paste is still one undo step. It goes to the tab and the cursors that it was made for.

The texts of buffers are only compared. They are never shown, logged or kept, as one may be a password.

## 5. Copying line ends (EDIT-23)

**Today**, text from a CRLF file goes out as it is. Pieces copied at several cursors are joined with LF, so the result can even be mixed.

**New:** every line end in what yoke sends, to the desktop and to the terminal, becomes the kind that the user chose, whatever the file has. yoke's own copy stays as it is. A lone CR is not a line end in yoke, and stays.

**Choosing.** In `settings.toml`:

```toml
copy-line-ends = "linux"  # or "windows"
```

- **Copy with Linux or Windows Line Ends**, in the palette, changes from one to the other. It has no key of its own, but can be given one in `keys.toml`.
- The status bar says `copies now have Windows line ends`, or `Linux`.
- As with soft wrap, the change is kept in the file, and applies at once in every open yoke (CONF-5, CONF-9). A file without the setting means `linux`.
- It applies from the next copy on. What is on the clipboard already does not change.
- It applies to everything that yoke copies, also from dialogs.
- It does not change files: their line ends stay as they are (FILE-8), and so does what a paste in yoke gives.

**With `windows`**, text pasted by tmux in another program can have doubled line ends, as in section 4. In yoke it is right wherever yoke can ask tmux. The comment in the settings file and the README say so.

**Comparing.** `Clipboard::paste` compares the desktop's text with yoke's own copy, to see whether another program has copied something since. It must now ignore the kind of line end on both sides. This also helps if a clipboard manager changes line ends: today yoke then forgets which piece belongs to which cursor.

**What is lost:** with `linux`, a program that takes pasted text byte by byte no longer gets the CRLF of the file. That is what `windows` is for. The mixed line ends of a mixed file are not copied in either case.

## 6. Copying from dialogs

**Tabs (LLM-14).** Messages are laid out with spaces in place of tabs, and the selection copies what was laid out. Instead, a tab becomes a piece of its own, which is drawn as spaces and copied as a tab:

- It is one character for the arrows, the mouse and the selection. A selection has all of it or nothing.
- It is as wide as today, so nothing moves on the screen.
- If a tab is where a row breaks, it is copied once.
- Blanks that a very narrow window leaves out are not copied: at the end of a line, or before a first word that does not fit beside them. This was so for spaces already, and does not apply to code blocks.
- In Markdown outside code, a tab looks like `␉`, as before, and is copied as a tab.
- It applies to code blocks and to the user's own messages. The preview of Markdown files uses the same layout, but has no selecting.

**Control characters (LLM-15).** A reply comes from outside. An escape sequence in it could end the paste early in a careless terminal, and the rest would then run as if the user had typed it. Ptyxis replaces these characters itself, but not every program does. So Copy Reply and Copy LLM Dialog change the text first:

| In the text | Copied as |
|---|---|
| Tab | The same |
| LF, CRLF, CR | A line end, of the kind chosen in section 5 |
| Other control characters, such as escape, bell and NUL | The symbol that is on the screen, such as `␛` |
| Characters that change the direction of text (U+202A to U+202E, U+2066 to U+2069) | `·`, as on the screen. They can make a command look like another one |
| Everything else, also the joiners in emoji | The same |

- A selection already copies the symbols, as they are what is on the screen.
- **Open Reply in a Tab** still has the text exactly as it came, as nothing leaves yoke. EDIT-16 shows such characters there. Copying from that tab gives what is in it, as for any file.
- The dialog's file does not change either.

**What does not change.** Copy LLM Dialog and Copy Reply give Markdown, and a selection gives what is on the screen. The status bar says `copied` once the desktop has the text, and `copy sent to terminal` over SSH.

## 7. Copying nothing (EDIT-24)

`Ctrl+C` and `Ctrl+X` on an empty last line, in an empty message box or in an empty prompt say `nothing to copy`. The clipboard keeps what it has, as today. In the messages, `nothing is selected in the messages` stays.

## 8. Tests

CI has no desktop, no tmux with a buffer that matters, and no network. The tests keep away from the real clipboard, as today.

**Automated:**

- **Asking tmux:** a small program named `tmux` in the test's own folder answers with made-up buffers. CRLF; LF with empty lines; no buffer that fits; a wrong size; two that fit; a program that fails, or hangs for longer than the limit; text that is not ASCII
- **When it is asked:** not outside tmux, not without two CR in a row, not for a one-line field
- **Meanwhile:** typing and a second paste stay in order; one undo step; the tab and the cursors are those of the paste
- **Copying:** from LF, CRLF and mixed files, with both values of the setting, only the chosen kind goes out, never CR twice; pasting back gives one piece for each cursor, also if the desktop changed the line ends
- **The setting:** the command changes it, says so and keeps it in the file; a wrong value is reported like that of any other setting; an old file without it still works
- **Tabs:** at the start, in the middle and at the break of a row; a selection from and to a tab; by mouse and by arrows; rows look the same as before
- **Control characters:** each row of the table in section 6, for both commands; Open Reply in a Tab is unchanged
- **Nothing to copy:** the text in the status bar, and the clipboard afterwards

**By script, before each merge that touches this:** the two runs of section 2 again, in a private tmux and on a private X server.

**By hand, in Ptyxis, locally:**

| Check | Expected |
|---|---|
| Select part of a reply with the mouse, press `Ctrl+C`, and paste it into a desktop program | The text, with tabs |
| Copy LLM Dialog, quit yoke, and paste | The whole dialog |
| Copy text with Windows line ends in another program. Paste it with `Ctrl+V`, with the terminal's own paste command, and in tmux | No extra empty lines |
| Choose Windows line ends, copy, and look at the bytes in another program (`wl-paste \| od -c`). Change back | `\r\n` at each line end, then `\n` |
| Over SSH, copy from a dialog in a terminal that accepts OSC 52 | The text. In Ptyxis nothing is copied, as documented |

These become checks 13 to 17 of the checks by hand in [checks.md](../checks.md).

## 9. Changes and order of work

| File | Change |
|---|---|
| `yoke/src/config.rs`, `command.rs` | The setting and the command |
| `yoke-tui/src/clipboard.rs` | The chosen line ends for others; comparing without the kind of line end; a request that asks tmux, and its answer |
| `yoke/src/app.rs` | `Event::Paste` asks first if section 4 says so; `nothing to copy` |
| `yoke-tui/src/preview.rs`, `preview/select.rs`, `dialog.rs` | A tab as a piece of its own |
| `yoke-tui/src/view.rs` | The function that makes a text safe to copy, beside `printable` |
| `yoke/src/app/messages.rs`, `app/dialog.rs` | Both commands use it |

| PR | Contents | Done when |
|---|---|---|
| 1 | EDIT-22, EDIT-23, EDIT-24 | The tests pass, and the tmux run of section 2 is right in every row |
| 2 | LLM-14, LLM-15 | The tests pass, and the run on the X server gives tabs and symbols |
| 3 | README, the main, the settings and the dialog specification, `docs/checks.md` | Each requirement has a row, and the checks by hand are done or listed as not done |

PR 1 is #66 and PR 2 is #67. The checks by hand are not done yet: [checks.md](../checks.md) lists them. The owner does the checks by hand, as they use the real clipboard.

## 10. Decisions

The owner decided 2 and 5 on 30 December 2026. The others are proposals to which the owner had no objection.

| # | Question | Decision |
|---|---|---|
| 1 | Pastes that tmux has doubled: ask tmux, guess, or only document it? | **Ask tmux.** Guessing destroys empty lines, and documenting leaves files wrong |
| 2 | Which line ends does copied text have? | **The user chooses Linux or Windows.** Linux is the default, as Windows line ends cause the problem of section 4 |
| 3 | Control characters in copied replies: symbols, or remove them? | **Symbols.** It is what the screen shows and what a selection copies, and the user sees that something was there |
| 4 | Also change the characters for the direction of text? | **Yes**, the nine in section 6. Arabic and Hebrew are readable without them. The marks U+200E and U+200F stay |
| 5 | All of it in 0.1? | **Yes** |

## Pasting into browsers on GNOME

Found on 30 December 2026, with 0.1.4: text that was copied in yoke could not be pasted into Brave.

- **Cause.** GNOME has no Wayland interface for programs in a terminal to set the clipboard, so yoke uses X11, and GNOME passes that on. `arboard` 3.7.0 offers text as `UTF8_STRING`, `text/plain;charset=utf-8` and `text/plain;charset=UTF-8`, but answers only the first. Programs that ask for another one get nothing. GNOME Shell then logs `Format text/plain;charset=UTF-8 not supported`.
- **Known there** as [issue 260](https://github.com/1Password/arboard/issues/260). Its fix, pull request 261, is not released.
- **Change.** yoke offers the text itself by X11, and answers every format that it offers (`crates/yoke-tui/src/clipboard/x11.rs`). `arboard` still reads the clipboard, and writes it on desktops with the Wayland interface. If a release has the fix, this file can go.
- **Tested** by `every_format_that_is_offered_is_answered`, on an X server of its own (`Xvfb`), and by script in a private GNOME 50 session: from yoke in Ptyxis to Brave 1.101 with Wayland and with X11, also after yoke had ended. With 0.1.4, the same script pasted nothing with Wayland.
