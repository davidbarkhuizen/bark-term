# Voice input

Proposed on 31 December 2026. **Not built, and not planned to be for now:** the owner wants the specification only at this point, as finished programs for dictation exist ([decisions](#decided-by-the-owner)). "Today" means the code at `09ae51e`.

**[V]** was read in the code of yoke. **[S1]** and so on were read in a source, listed in [section 16](#16-sources), on 31 December 2026. **[A]** is assumed. Nothing was tried: no sound was recorded and no model was run, so everything about how well it works waits for [section 14](#14-trying-it-first).

## 1. Summary

The user holds Space in an empty message box, speaks, and lets go. The speech becomes text in the box, where it can be read and corrected. `Enter` sends it, as always.

| | Recommended |
|---|---|
| **Starting** | Hold Space in an empty box. To add to a text: tap Space, then hold it. Everywhere else: a command in the palette |
| **Recording** | `arecord`, started as a program, which writes to yoke and not to disk |
| **Transcribing** | A speech server of the user's own, on this machine or in their network, by one common request: `POST /v1/audio/transcriptions` |
| **Which server** | The user's choice. Suggested: NeMo-Speech.cpp with the model Parakeet TDT 0.6B v3. whisper.cpp and Ollama understand the same request |
| **New dependencies** | None |

Four points shape the design:

1. **Voice is another way of typing.** It gives text, and nothing after that depends on it, on the model or on the provider.
2. **The microphone is on only while the user holds a key, or after a command,** and yoke shows it.
3. **Speech goes only to an address that is near.** Audio is never written to disk by yoke.
4. **It is off until the user names a server.** Until then Space, and all else, is as today.

**Not included:** speaking replies aloud, commands by voice, a word that wakes it, text that appears while speaking, downloading models, and starting the server.

## 2. Requirements

| ID | Requirement |
|---|---|
| VOICE-1 | The user can speak a text in place of typing it. It becomes ordinary text that they can change |
| VOICE-2 | Holding Space starts voice input **only when the message box of a dialog is empty** (decided by the owner). It never does in a file |
| VOICE-3 | Space is typed at once, always. Typing is never delayed, and no space is lost, unless a recording starts |
| VOICE-4 | When a recording starts, the spaces that started it are taken out again |
| VOICE-5 | Tapping Space and then holding it adds speech **at the end** of what is in the box (decided by the owner) |
| VOICE-6 | A command in the palette starts and stops voice input, in message boxes and in files. It has no default key |
| VOICE-7 | The microphone is never on unless the user has started it. While it is on, yoke shows it in every tab, in words and not only by colour |
| VOICE-8 | `Esc` discards what is being recorded or transcribed |
| VOICE-9 | A recording ends by itself after 5 minutes |
| VOICE-10 | A transcript is never sent by itself, also not in yolo mode. `Enter` sends it once the user has seen it |
| VOICE-11 | Audio goes only to the configured server, which must be on this machine or on a private network, and never to a model that this server runs elsewhere |
| VOICE-12 | yoke never writes audio to disk, and forgets it once there is a transcript or an error |
| VOICE-13 | A transcript is treated as text from a stranger: without control characters, and never as a command |
| VOICE-14 | The user can go on working meanwhile. The text goes to the tab where it was started |
| VOICE-15 | Everything is the same for each LLM provider, and for each speech server |
| VOICE-16 | If yoke runs on another machine than the terminal, it does not open that machine's microphone unless the user has set a recorder |

## 3. What the user sees

```
 yoke 0.3.0  spec.md  Why does this lock?                  ● MIC ON 0:07 ▂▅▃▁
 Ollama at localhost:11434 9% (tools: ask)  3k of 32k  qwen3  think: off
   ...
   The second `lock()` waits for the first.
 ──────────────────────────────────────────────────────────────────────────────

 Let go of Space to finish, Esc discards
```

- **The mark is at the right end of the top row,** over the tabs, in the colour for warnings. It is there in every tab, also when a prompt covers the bottom row and in a narrow window.
- **The bars show how loud it is.** They prove that the right microphone hears the user.
- **The bottom row** says how to finish and how to discard. If it was started by the command: `Enter or Start or Stop Voice Input finishes, Esc discards`.

| State | Top row | Meaning |
|---|---|---|
| Held for a moment | nothing; the bottom row says `keep holding Space to speak` | The microphone is still off |
| Recording | `● MIC ON 0:07 ▂▅▃▁` | |
| Transcribing | `transcribing 0:02` | The microphone is off |

`MIC ON` goes away when the recorder has really ended, not when it was asked to.

**The text comes once, at the end.** Text that appears while speaking would need another protocol for each server, changes under the user's eyes, and is less accurate: a streaming model from the same maker has 6.4% wrong words, where one for whole recordings has 4.1% [S9].

## 4. Holding Space

### Can it work?

**Yes, but not by waiting for the release of the key in the terminals that yoke is made for.** An ordinary terminal sends a space when the key goes down, more of them while it repeats, and nothing when it is let go. There is a newer way that reports releases, the kitty keyboard protocol [S1]:

| | Reports releases |
|---|---|
| kitty, foot, Ghostty, Alacritty, WezTerm, and others | Yes [S1] |
| Ptyxis, and others that use VTE | No. The request for it is open [S2] |
| tmux, whatever terminal it is in | No. A pull request is open [S3], and tmux 3.9 is about to be released without it. Its code for reading keys has no place for the kind of event [S3] |

So in Ptyxis and tmux, **the repeats of the key have to stand in for holding it.** This has been done: Claude Code's dictation works by holding Space, and also recognises it by rapid repeats [S4]. (It sends the audio to a server of its maker, so it is a model only for the keys.)

### How a held Space is told from a tap

| Desktop | Before the first repeat | Between repeats |
|---|---|---|
| GNOME | 500 ms | 30 ms [S5] |
| sway | 600 ms | 40 ms [S5] |
| X server | 660 ms | 40 ms [S5] |

These are defaults, and users change them. People are slower than repeats: on average there are 239 ms between two keys, and about 120 ms for fast typists [S6].

The rule, in an empty box:

1. **The first Space is typed at once,** as today. A tap is therefore a space, also in an empty box, and costs no time.
2. **If more follow, they are typed too.** yoke notes when each arrived.
3. **It is a hold** when at least 150 ms passed between the first and the second, and then two follow at most 80 ms apart. The microphone goes on, and the spaces are taken out.

That is about 560 ms after the key went down on GNOME, 680 ms on sway and 740 ms on X. The 150 ms keep apart what a slow connection delivers in one go.

- **The beginning is lost if the user speaks at once.** They have to wait for `MIC ON`. Opening the microphone at the first Space would avoid that, but would open it at each tap, against VOICE-7. So it is not done.
- **Times are taken by the thread that reads the terminal.** Today, events carry no time [V]. If they were timed later, a slow moment in yoke would look like a pause.
- **A pasted text never counts,** as terminals mark pastes, and yoke reads them as one event [V].

### When it ends

**When no Space has arrived for 300 ms.** That is ten missed repeats on GNOME. The microphone stays on this much longer, which does no harm: people let go early, and the last word is kept.

- **If a gap in the middle is longer,** the recording ends too early. What was said until then is transcribed. The spaces that go on arriving still belong to the same press: they are ignored until there has been a gap of 300 ms, also if the text lands meanwhile. This is the only time that Space types nothing in a box with text.
- **Another key ends it too,** as keyboards then repeat that key and not Space. The key does what it always does. `Esc` discards, and `Enter` only finishes.
- **A question from yoke that appears meanwhile** does not end it. yoke looks at Space before the question does.
- **While yoke is transcribing,** Space does nothing in that box.
- **Less than half a second** counts as a mistake: nothing is transcribed, and yoke says `too short: hold Space while you speak`.

### Where it does not work

| | What happens | Then |
|---|---|---|
| Repeating is turned off, as some do for accessibility | Only one Space arrives. It is typed, and the microphone stays off | The command |
| Repeats are set slower than 80 ms | Spaces are typed | The command |
| Over SSH with uneven delays | It may end early, or not start | [Section 9](#9-over-ssh-and-in-tmux) |

### Terminals that report releases

yoke would send `CSI > 2 u` at the start and `CSI < u` at the end. `crossterm` 0.29 has commands for both and a type for presses, repeats and releases [S1], but yoke reads the keyboard with its own parser [V], so that is where the work would be.

- **Only the flag for kinds of event** (2) is turned on. The one for clear key codes (1) would send `Esc` and all keys with `Ctrl` and `Alt` in a form that yoke ignores today [V], so all of them would stop working until the parser knows it.
- **Also with flag 2 alone the parser must change first.** It leaves out what follows a colon [V]. The release of an arrow or function key, such as `CSI 1;1:3 A`, would then count as a second press, and each arrow would move twice.
- In kitty, a pressed or repeated Space still arrives as a plain space, and only its release as `CSI 32;1:3 u` [S1]. `Enter`, `Tab` and `Backspace` report no release [S1]. That others do the same is assumed [A].
- **What it would bring:** an exact end, and holding with repeats turned off. The start would not be faster, as a tap must still be told from a hold.

**Recommendation: repeats only, at first.** They work in the test terminals and in the others. Releases can be added later without a change to anything else.

### What counts as empty

**A box is empty if there is nothing in it that could be sent.** That is the test that `Enter` uses today: spaces, tabs and line ends alone are not sent [V].

- **Only spaces or line ends:** empty. Otherwise a stray tap would leave a box that looks empty, and in which holding does nothing but type more spaces. The transcript takes the place of what is there.
- **An attachment but no text:** empty. Attachments are listed above the box and are not in it [V]. Speaking about an attached file is one of the main uses.
- **With any other character,** holding Space types spaces, as today.

## 5. Adding to a text

After the first transcript the box is no longer empty, so holding Space only types spaces. The owner's suggestion is a double tap of Space, which appends speech to what is in the box. There are two forms of it:

| | **Tap, then hold** | **Two taps** start, and another tap, `Enter` or `Esc` ends |
|---|---|---|
| Ends | By letting go, like the first gesture | By something that the user must remember |
| Needs | Repeats of the key | Nothing. It works in every terminal |
| Long texts | Space is held all the time | Hands are free |
| A microphone left on | Not possible for longer than the key is held | Possible, up to 5 minutes |
| Starts | About 560 ms after the second press on GNOME | At once, or after 300 ms with the limits below |
| **False starts** | Only by typing a space and then holding the next one | **Each time that somebody types two spaces** |

**Two taps cannot be made safe by their timing.** Who writes two spaces after a full stop taps Space twice, exactly as the gesture asks. At 15 words a sentence that would be about 66 times in 1,000 words. It becomes rare only with two more conditions: nothing typed for 700 ms before, and nothing for 300 ms after. Then a pause for thought at the end of a sentence is still enough to open the microphone.

**Decided by the owner: tap, then hold.** It is the owner's double tap with the second one kept down. The meaning is the same as in an empty box: *the microphone is on while Space is down.*

- **It is recognised** by two presses 80 to 350 ms apart with nothing between them, and then the rule of section 4 for the second. A single held Space never fits, as its second space comes after the long delay and the rest quickly. Two taps never fit, as nothing repeats.
- **It works in an empty box as well.** The tap leaves a space, and a box with only a space is empty. So the user can always use the same gesture.
- **It is no fallback** where holding cannot be recognised, as it needs repeats too. The command is.
- **What can still go wrong:** a list or code in a message, where somebody types a space and at once holds the next to indent. The mark appears, they let go, and nothing is transcribed if it was under half a second. The cost is a moment of microphone, and the spaces have to be typed again. Nothing is sent to any LLM.

If the trials show that false starts are not rare, there is no gesture for adding, and the command does it.

### The two spaces

- They are typed at once. When the recording starts, they are **taken back, not deleted:** the box is as if they had never been typed.
- **Undo** has no step for them. That needs a new function in `yoke-core`. Undoing the last step would not do, as a space belongs to the same step as the word before it [V], and that word would go too.
- **If the first space replaced a selection,** the selected text comes back, and is selected again. Text that could be redone before cannot be any more, as after any typing.

### Where the text lands

- **At the end of the box,** wherever the cursor was. If the gesture was made in the middle of the text, the spaces are taken out there, and the speech still goes to the end.
- **One space** goes between, unless the box ends with a space or a line end already. yoke never adds a line end by itself.
- **The cursor** is then after the new text, and that is in sight, so that the user can read it, go on or send. If they typed or moved the cursor since the recording ended, it stays where they put it.
- **It is one undo step.** `Ctrl+Z` takes the transcript away and puts the cursor back.

## 6. The command, and what happens meanwhile

**Start or Stop Voice Input** and **Discard Voice Input** are in the palette. Neither has a default key. Whoever wants one can write `voice = "f5"` in `keys.toml`.

- **In a message box** the text goes to the end, as in section 5. **In a file** it goes to the cursor, like a paste: one undo step, and not saved. A read-only file is refused before the microphone goes on.
- **`Enter` finishes** what the command started, and sends nothing. While yoke is transcribing for a box, `Enter` there says `not sent: still transcribing`.
- **For half a second after a transcript has landed, `Enter` does not send.** The user may have pressed it before they could see the text. yoke does the same for questions that appear by themselves [V].

| Meanwhile, the user | |
|---|---|
| types | It is typed as usual. After the command, the recording goes on |
| changes the tab | Recording goes on, the mark stays, and the text goes to the tab where it began. That tab does not come to the front |
| closes that tab, or quits | The microphone goes off, and the speech is discarded |
| starts a second recording | Refused, also while the first is being transcribed |
| presses `Esc` | The first that applies: close a prompt, discard the speech, stop a reply, and so on. This adds one step to EDIT-14. To stop a reply while speaking, `Esc` is pressed twice |

A reply that is arriving does not matter. The next question can be spoken meanwhile.

**Toggling as the main way** was the first idea, as it needs nothing from the terminal. It takes more keys, and a microphone can be forgotten. **Stopping at silence** cuts off people who think while they speak, and is left out.

## 7. Recording

**Recommended: yoke starts a program and reads from it.**

```
arecord -q -t raw -f S16_LE -r 16000 -c 1
```

It gives 16,000 samples a second on one channel, which is what the models take. Five minutes are 9.6 MB, in memory.

| | For | Against |
|---|---|---|
| **`arecord`** (alsa-utils) | One command line for PipeWire, PulseAudio and bare ALSA. In the default desktop of Ubuntu 24.04, with the plugin that leads to PipeWire [S7] | With PipeWire but without its plugin, it may find the device busy |
| `pw-record` (PipeWire) | Native, and in the same desktop | Its options differ: version 1.0.5, in Ubuntu 24.04, has no `--raw`, and writes raw sound to a pipe by itself. Newer ones, from 1.4 on, have it, and without it put a header before the sound [S7] |
| `parecord` (PulseAudio) | Works with PipeWire too | Not in the default desktop of Ubuntu |
| `cpal` 0.18.2, a Rust library, Apache-2.0 | No other program. Lists devices | Building needs `libasound2-dev` [S8]. The program would then need `libasound` to start [A], also on a server without sound. `cargo install` and CI need one more package |

- **The size of the program** stays as it is. It is at 9.0 MB, with a limit of 10 [V].
- **The microphone** is the one that the desktop uses. There, the user picks it in the sound settings. yoke has no list of its own. Another can be named in the setting `recorder`.
- **Stopping:** yoke asks the program to end, reads what is left, and kills it if it has not ended after a second. If yoke itself is killed, the pipe breaks, and the recorder ends at its next write [A].
- **Without a microphone** the recorder fails, and yoke shows its first line. If no sound arrives within 2 seconds, yoke stops and says so. If all of it is zero: `the microphone is silent: is it muted?`.
- **If nothing was loud enough to be speech,** it is not sent to the server. Whisper makes up text for sounds without speech: in one study in 40% of 301,317 recordings, with "thanks for watching" among the most frequent [S10].

## 8. Transcribing

**Recommended: a server, spoken to by one request that several engines understand.**

```
POST /v1/audio/transcriptions      multipart/form-data
  file = speech.wav     response_format = json     model, language: if set
→ {"text": "Why does this lock?"}
```

yoke has servers already: it knows how to ask one, stop it and explain its errors [V]. The engine is then the user's choice, and changing it changes two lines in the settings. In a field where the best model changes every few months, that matters more than which one is best today.

### The engines

Wrong words and speed are from one test [S9]: English sentences read aloud (FLEURS), models at 8 bits, on the processor of a laptop from 2020 without its graphics. "13.7×" means that 13.7 seconds of speech take one. That test uses an engine of its own, so others will differ. Dictation of technical text will be worse for all.

| Engine and model | Wrong words | Speed | Model | Languages | Licence: code, model | Alive | To install |
|---|---|---|---|---|---|---|---|
| **NeMo-Speech.cpp, Parakeet TDT 0.6B v3** | 4.8% | 13.7× | 0.71 GB | 25 European | Apache-2.0, CC-BY-4.0 | From NVIDIA. New: since July 2026, 0.4.0 on 24 December [S11] | One archive of 9 MB, and the model |
| whisper.cpp, small.en | 6.1% | 6.3× | 0.25 GB | English | MIT, MIT | Very. 1.9.6 in November [S12] | `apt install whisper.cpp` from Ubuntu 26.04 on [S12], if that has the server, which was not checked. Built from source on 24.04, and a model |
| whisper.cpp, large-v3-turbo | 4.4% | 1.4× | 0.83 GB | About 100 | MIT, MIT | The same | The same |
| Ollama, `gemma4:e2b` | Not in this test. The larger E4B has 13.2% in another, where Parakeet has 7.0% [S13] | Unknown | 4.3 GB or more | Many | MIT, Apache-2.0 | Very | Nothing, if it runs already, but the model |
| Ollama, `lfm3-audio` | Unknown | Unknown | 1.7 GB | 18 | MIT, its own licence | The same | The same |
| faster-whisper, by a server such as speaches | As Whisper | About as whisper.cpp [S14] | As Whisper | As Whisper | MIT, MIT | Yes | Python and its packages, or a container |
| Vosk, small English | 9.9% on easier recordings | Not in this test | 40 MB | Over 20 | Apache-2.0, by model | Code yes, last release April 2024 [S14] | Python, or its own server with another protocol |
| Moonshine, streaming medium | 7.9% | 9.7× | 0.28 GB | 10 | MIT, MIT for most | Yes, 0.1.6 in November [S14] | A library. It has no such server that was found |

**Memory:** whisper.cpp states 852 MB for small and 3.9 GB for large [S12]. For Parakeet, about the size of its file is assumed [A], to be measured in the trial.

**Suggested: NeMo-Speech.cpp with Parakeet TDT 0.6B v3.** It is nearly as accurate as the large Whisper models and ten times as fast without a GPU. It listens only on its own machine unless told otherwise [S11].

```
nemo-speech serve --asr-model parakeet-tdt-0.6b-v3.q8_0.gguf      # port 8080
```

Its weak points: the project is half a year old, the model knows only European languages, and it cannot be given a list of words ([section 11](#11-technical-words)). For other languages, the README suggests whisper.cpp:

```
whisper-server -m ggml-small.bin -l auto --inference-path /v1/audio/transcriptions
```

### Can Ollama do it?

**Yes, today,** with models that take audio, by this same request [S15]. No second server is needed. Three things speak against suggesting it first:

- **Accuracy,** as far as it is known. These are general models. For the related E4B, somebody reports made-up text in place of a transcript [S15].
- **Memory.** If there is not enough for a second model, Ollama unloads one that is idle [S15]. That can be the model of the dialog, which then has to be loaded again and has to read the whole dialog again.
- **It can run models elsewhere.** Audio for such a model goes on to that place [S15]. yoke has to prevent this: [section 10](#10-privacy-and-safety).

It is worth a place in the trial, as it would be the simplest for those who have it.

### Why not in the process, or as a program for each recording?

- **Linked into yoke,** by `whisper-rs` (now on Codeberg) or ONNX Runtime: building needs CMake, a C++ compiler and clang, where a C compiler is enough today. The program would pass its limit of 10 MB [A]. The engine is chosen for the user, GPUs need their own builds, and a crash in it ends the editor.
- **A program such as `whisper-cli`:** it loads the model anew each time, has options of its own for each engine, and mostly wants a file, so audio would go to disk.

## 9. Over SSH, and in tmux

**The problem:** yoke then runs on another machine than the microphone. A terminal passes on keys and text, not sound.

yoke can tell, also in tmux: it asks tmux for this already when copying [V]. Then it refuses, and never records in the room where the other machine is:

```
yoke runs on another machine, and cannot hear you. See "Voice over SSH" in the README
```

| | Works |
|---|---|
| yoke on this machine, with or without tmux | Yes |
| yoke in tmux here, joined over SSH from elsewhere | Refused, although there is a microphone |
| yoke on another machine, over SSH | Refused, unless `recorder` is set |
| The same, with `recorder = ["ssh", "desk", "arecord", …]`, where `desk` is the computer with the microphone | It should [A]. It needs an SSH server on that computer, and a key without a password prompt |
| A program for dictation on the user's own computer, which types into any window | Yes, without yoke |

- **The speech server** is looked for from where yoke runs, not from where the user sits.
- **Holding Space over SSH** depends on even delays. If the trials say no, only the command is offered there, by the same test.
- **If tmux is detached while the user holds Space,** the repeats end, and so does the recording. After the command, only the 5 minutes end it, as yoke is not told.

## 10. Privacy and safety

**The microphone**

- It goes on by one of the gestures or the command, and by nothing else: no setting, no model, no file in a workspace.
- It goes off when Space is let go, by the command, `Enter`, `Esc`, closing the tab, quitting, an error, or after **5 minutes**. What was said until then is transcribed. The limit is for a forgotten microphone, and it keeps the audio small: Ollama puts uploads over 32 MB in temporary files, and 5 minutes are 9.6 MB [S15].

**The audio**

- yoke keeps it in memory only, and writes none to disk, to its log of dialogs or to recovery copies. As with all memory, the system can move it to swap.
- **The server** can do as it likes. In the code of whisper.cpp, sound goes to a file only with `--convert` [S12]. yoke sends the fixed name `speech.wav`, which tells nothing in a server's messages.
- **Over the network** it is as open as a dialog with Ollama is today, without encryption unless the address begins with `https`.

**Where it may go**

- **The address must be near:** this machine, a private address, a name without a dot, or one that ends in `.local`. This is the test behind `remote` in the header today [V], but here it refuses and does not only warn. As today, a name is judged by its form, and not by where it leads.
- **No proxy and no redirect** is followed, as for Ollama today [V].
- **For Ollama, yoke asks first where the model runs.** It lists its models with that mark, which yoke reads for dialogs already [V]. If the model runs elsewhere, or is not in the list, nothing is sent. This question goes out when the recording starts, so a server that cannot be reached is reported before the user has spoken for long.
- What another server passes on, yoke cannot know. The README says so.

**The transcript**

- **It is shown before it is sent,** like everything that the user types. There is no setting to send it at once.
- **In yolo mode the same holds.** That mode is about what a *model* does, and sending a message is what the *user* does. It matters more there: after `Enter` nobody asks any more, and a word that was heard wrongly can become a change to a file.
- **It is text from a stranger.** Control characters are taken out, line ends and rows of spaces become one space (whisper.cpp puts a line end after each piece [S12]), and more than 20,000 characters are refused. So a transcript cannot send itself, and cannot do anything in a terminal.
- **Other voices are heard too:** a colleague, or a video. What they say lands in the box, and the user sees it there.
- **Nothing in it is a command.** "Delete that" is typed as it is.
- Once it is in the box, it is kept like typed text: in a recovery copy, and in the dialog's file when it is sent.

## 11. Technical words

Speech models write what they have heard often. `ratatui`, `num_ctx` and `src/app/dialog.rs` are not among that. Expected are ordinary words that sound alike, and names without their capitals and underscores [A].

| | A list of words |
|---|---|
| Whisper, all engines | Yes, as an introduction of up to 224 tokens (`prompt`). It makes such words more likely, and guarantees nothing [S16] |
| Parakeet TDT in NeMo-Speech.cpp | No. The field is accepted and has no effect with this model [S11] |
| Gemma 4 in Ollama | No. The field is ignored [S15] |

**Recommendation: no list at first.** The reader of these messages is mostly an LLM, which often understands `rata tui`. For names of files, attaching them or typing them stays better. If the trial shows that it matters, a setting `words` could be sent as `prompt`, the same for each server, and the README would say which use it. Words would come from the user's settings only, not from the workspace.

## 12. Settings

In `llm.toml`, where yoke's other servers are:

```toml
[voice]
# Your own speech server, here or in your network. Without this, voice input is off.
address = "http://127.0.0.1:8080"
# For a server with several models, such as Ollama
# model = "gemma4:e2b"
# Leave out to let the server decide
# language = "en"
# Writes 16-bit samples, 16000 a second, one channel, to its output
# recorder = ["arecord", "-q", "-t", "raw", "-f", "S16_LE", "-r", "16000", "-c", "1"]
```

- `recorder` is a program and its arguments, not a line for a shell. It is the user's own setting: `llm.toml` is out of reach for models [V].
- An older yoke refuses the file with this section, as with others [V].
- Without `address`, the command says how to set it, and Space is not watched at all.

## 13. Errors

| Case | What yoke says |
|---|---|
| No server is set | `voice input needs a speech server: see [voice] in llm.toml` |
| The address is not near | `llm.toml: voice: address must be on this machine or your own network` |
| The model runs elsewhere | `not sent: Ollama runs gemma4:31b-cloud elsewhere` |
| The recorder is missing | `cannot record: arecord was not found. Install alsa-utils, or set recorder` |
| It fails | `cannot record:` and its first line, safe to show |
| No sound, only silence, too short | As in sections 4 and 7 |
| The server is not reached, answers with an error, or takes over 2 minutes | `not transcribed:` and the reason, as for dialogs |
| It answers with no words | `no words were heard` |

After an error from the server **the recording is kept until the next one, or until the tab closes,** and the command offers to try again. Nobody wants to say five minutes twice. This is the only case in which audio outlives its request, and it stays in memory.

## 14. Trying it first

Before anything is built in the editor. **First the keys,** as the design rests on them. `yoke --check` gets a step that asks the user to hold and tap Space, and prints the times.

| | What | Goes on if |
|---|---|---|
| 1 | Hold Space 50 times for 1 to 20 seconds. In Ptyxis, and in tmux in Ptyxis | All 50 are recognised, and none ends early |
| 2 | The longest gap between repeats in row 1, also while yoke draws a long reply | Under 150 ms, half of the 300. Otherwise the 300 is raised, to 500 at most |
| 3 | From the press to the start, with the desktop's defaults | Under 800 ms, and the users find the wait bearable |
| 4 | Tap, then hold, 50 times | At least 48 are recognised |
| 5 | **False starts:** 5,000 words of ordinary messages, by at least two people, one of whom types two spaces after a full stop, with lists and indented code. Only times are kept, not text | None by holding, and at most 1 by tap and hold |
| 6 | The same text with two taps as the gesture, with and without the two conditions of section 5 | For comparison. Over 1 in 5,000 words rules it out |
| 7 | Rows 1 and 4 over SSH, in a local network and over a mobile connection | At most 1 of 50 fails. Otherwise only the command over SSH |

If row 1 fails, holding Space is not built, and the command is the way. If only row 4 or 5 fails, the command does the adding.

**Then the speech,** with `arecord` and `curl`, and no code in yoke. 40 sentences as one would say them to a model, half of them with technical words, by at least two speakers. With Parakeet, Whisper small and large-v3-turbo, and Ollama:

| | What | Goes on if |
|---|---|---|
| 8 | Words that are right, in the ordinary sentences | At least 95% |
| 9 | Technical sentences that an LLM understands as they are | At least 16 of 20 |
| 10 | From letting go to the text, for 15 seconds of speech, without a GPU | Under 3 seconds |
| 11 | From starting `arecord` to its first sound. Whether the last word is whole | Under 200 ms, and always |
| 12 | Memory of the server | Recorded, and under 1.5 GB for the one suggested |
| 13 | Whether the desktop shows that the microphone is in use | Recorded |

If no engine passes rows 8 to 10, voice input is not built. If another passes better than Parakeet, only the README changes. **For comparison,** the same sentences with a finished program for dictation, such as Handy or Voxtype. If that is good enough, nothing needs to be built.

## 15. Building it

### Structure

| Where | Change |
|---|---|
| `yoke-tui/src/input.rs` | The time of each event |
| `yoke/src/voice.rs` (new) | The gestures, as a small machine that gets times and keys and knows nothing else. The recorder, loudness, cleaning the text |
| `yoke-llm/src/transcribe.rs` (new) | The request, the WAV header, the answer, stopping. The test for a near address and where a model runs are there already |
| `yoke-core/src/buffer.rs` | Taking back typed text without a step in the history |
| `yoke/src/app.rs` | `Message::Voice`, keys, `Esc`, time limits |
| `yoke/src/app/dialog.rs` | Appending, and when `Enter` does not send |
| `yoke/src/draw.rs` | The mark in the top row |
| `yoke/src/command.rs`, `llm.rs` | Two commands. The section `[voice]` |

**Dependencies: none new.** Processes, WAV headers and multipart bodies are a few lines each, and `ureq` and `serde_json` are there [V]. `deny.toml` and CI stay as they are. yoke ships no model and no engine, so their licences do not bind it.

As everywhere, the interface waits for nothing: the recorder and the request have threads of their own, and results carry a number, so that late ones are dropped.

### Tests

None needs a microphone, a model or sound in CI.

- **Gestures,** with made-up times: taps, holds with the defaults of each desktop, two spaces after a full stop, indenting, bursts, gaps, repeating turned off, other keys in between
- **The box:** empty, spaces only, line ends only, an attachment only, text; the spaces are gone; undo, also with a word before them, a selection and several cursors
- **Landing:** at the end, with one space or none; the cursor, also if it was moved; in a file; one undo step
- **The recorder:** a shell script in its place, as the tests for tmux do today [V]: it sends sound, silence, nothing, an error, ends early, or does not end
- **The request:** a small server in the test, as for dialogs: each answer in section 13, a slow one, one that is stopped, and one with control characters
- **Nothing is sent** to an address that is not near, or for a model that runs elsewhere
- **`Enter`:** while recording, while transcribing and just after, also in yolo mode: no message leaves
- **Meanwhile:** other tab, closed tab, quitting, a question that appears; the recorder has ended each time
- **Nothing on disk:** after a recording, no new file in yoke's folders or the temporary one
- **The mark:** in each tab, with a prompt open, and in 80 columns
- **By hand:** section 14 again, in Ptyxis, tmux and over SSH

### Order of work

If the owner decides to build it:

| PR | What | Done when |
|---|---|---|
| 1 | Times of events, the gestures, and the step in `--check` | Rows 1 to 7 are done, and their results are in [checks.md](checks.md) |
| | The trial of speech, without code | Rows 8 to 13 are done, and the owner has decided to go on |
| 2 | The request, and `[voice]` | It passes its tests, and nothing in the editor uses it yet |
| 3 | The recorder, the command, the mark, `Esc` and `Enter` | VOICE-1, VOICE-6 to VOICE-16. **Usable** |
| 4 | Holding Space in an empty box | VOICE-2 to VOICE-4 |
| 5 | Tap and hold, to add | VOICE-5 |
| 6 | README, the specification for v0.1, checks | Each requirement has a row |

Later, if they are missed: key releases, and a list of words.

### Decided by the owner

| Point | Decision |
|---|---|
| Local only | No audio and no transcript goes to a third party. The user's own network is fine |
| Where holding Space works | Only in an empty message box |
| What a double tap is for | Speech that is appended at the end of the text in the box |
| How a double tap ends | By letting go: tap, then hold. Two quick taps would open the microphone for everybody who types two spaces after a full stop |
| Whether to build it | Not now. Handy and Voxtype transcribe locally and type into any window, also over SSH, and are to be tried first. What speaks for building it later: on GNOME with Wayland they need extra tools or rights to type [S17], they cannot tell an empty box from a full one, and some can press `Enter` themselves |

### Open questions

For when it is built. The text above assumes the recommendations.

| | Question | Recommendation |
|---|---|---|
| 1 | Is holding Space the way to talk? | **Yes,** to be confirmed by rows 1 to 3. It rests on the repeats of the key, and needs about half a second before one can speak |
| 2 | Does a box with only spaces or line ends count as empty? | **Yes,** as it looks empty and could not be sent |
| 3 | Which server is suggested? | **NeMo-Speech.cpp with Parakeet,** unless the trial says otherwise. Ollama if having one server matters more than accuracy |
| 4 | May the address be outside a private network, for example in a VPN with public-looking addresses? | **No, at first.** It is the only guard against a mistyped address |
| 5 | Does the command work in files too? | **Yes.** It costs little, and comments and Markdown are text as well |
| 6 | A default key for the command? | **No.** Space is the key, and the palette is the fallback |
| 7 | Is 5 minutes the right limit? | **Yes.** Longer speech is hard to check before sending it |

## 16. Sources

All read on 31 December 2026.

| | What | Where |
|---|---|---|
| S1 | The kitty keyboard protocol, who has it, and how kitty encodes keys. `crossterm` 0.29 | https://sw.kovidgoyal.net/kitty/keyboard-protocol/, https://github.com/kovidgoyal/kitty/blob/master/kitty/key_encoding.c, https://docs.rs/crossterm/0.29.0/crossterm/event/struct.KeyboardEnhancementFlags.html |
| S2 | VTE: open, last changed on 10 September 2026 | https://gitlab.gnome.org/GNOME/vte/-/issues/2601 |
| S3 | tmux: open pull request, and the code that reads keys. 3.9-rc is from 30 December 2026 | https://github.com/tmux/tmux/pull/5615, https://github.com/tmux/tmux/blob/master/tty-keys.c, https://github.com/tmux/tmux/releases |
| S4 | Holding Space in Claude Code | https://code.claude.com/docs/en/voice-dictation |
| S5 | Repeating keys: GNOME, sway, X server | https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/blob/master/schemas/org.gnome.desktop.peripherals.gschema.xml.in, https://github.com/swaywm/sway/blob/master/sway/input/keyboard.c, https://gitlab.freedesktop.org/xorg/xserver/-/blob/master/xkb/xkbAccessX.c |
| S6 | Times between keys, 168,000 people, 2018 | https://www.pokristensson.com/pubs/DhakalEtAlCHI2018.pdf |
| S7 | What Ubuntu 24.04 installs. `pw-cat` in 1.0.5 and today. | https://releases.ubuntu.com/noble/ubuntu-24.04.4-desktop-amd64.manifest, https://gitlab.freedesktop.org/pipewire/pipewire/-/blob/1.0.5/src/tools/pw-cat.c, https://gitlab.freedesktop.org/pipewire/pipewire/-/blob/master/src/tools/pw-cat.c |
| S8 | `cpal` | https://github.com/RustAudio/cpal |
| S9 | Wrong words, speed and size of 57 models, by the makers of Handy | https://models.handy.computer/ |
| S10 | What Whisper makes of sounds without speech, January 2025 | https://arxiv.org/html/2501.11378v1 |
| S11 | NeMo-Speech.cpp: releases, API, lists of words. The model | https://github.com/NVIDIA/NeMo-Speech.cpp, https://github.com/NVIDIA/NeMo-Speech.cpp/blob/main/docs/api.md, https://github.com/NVIDIA/NeMo-Speech.cpp/blob/main/docs/asr/configuration.md, https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3 |
| S12 | whisper.cpp: memory, server and its code, the package in Ubuntu | https://github.com/ggml-org/whisper.cpp, https://github.com/ggml-org/whisper.cpp/blob/master/examples/server/server.cpp, https://launchpad.net/ubuntu/+source/whisper.cpp |
| S13 | Reported results of the Open ASR Leaderboard, as of 30 December 2026 | https://www.codesota.com/benchmarks/eval-cards/open-asr |
| S14 | faster-whisper, speaches, Vosk, Moonshine | https://github.com/SYSTRAN/faster-whisper, https://github.com/speaches-ai/speaches, https://alphacephei.com/vosk/models, https://github.com/alphacep/vosk-api/releases, https://github.com/moonshine-ai/moonshine |
| S15 | Ollama: audio, its request, its code, loading several models, a report about E4B | https://docs.ollama.com/capabilities/audio, https://docs.ollama.com/api/openai-compatibility, https://github.com/ollama/ollama/blob/main/server/transcription.go, https://docs.ollama.com/faq, https://github.com/ollama/ollama/issues/16584, https://ollama.com/library/lfm3-audio |
| S16 | The introduction for Whisper | https://developers.openai.com/cookbook/examples/whisper_prompting_guide |
| S17 | Handy, Voxtype | https://github.com/cjpais/Handy, https://github.com/peteonrails/voxtype |
