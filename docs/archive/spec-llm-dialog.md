# LLM dialog

Agreed on 29 December 2026, for release 0.1, and built. "Today" means the code before that, at `e85268d`. Revised the same day after an independent review.

## 1. Summary

A new kind of tab holds a dialog with a large language model. The model runs on a local [Ollama](https://ollama.com) server or on DeepSeek's paid service. Local models are the goal. DeepSeek is what gives usable speed until there is hardware for them, so the two are equal from the first pull request on, and both are tested at every step.

The pattern comes from [yoke-python-poc](https://github.com/davidbarkhuizen/yoke-python-poc), a Python harness for Ollama. This is a rewrite in Rust, not a port line by line. Where Rust or yoke has a better way, that is used. yoke-python-poc itself does not change, and keeps its workflows based on specifications.

| Wanted | What exists already |
|---|---|
| Replies that appear as they are written | One event loop, fed by worker threads through a channel. A reply is one more worker |
| A box to write messages in | `Document`, with undo, clipboard and several cursors |
| Replies shown as formatted text | The Markdown preview's `Sheet`. It shows control characters as symbols, so a reply cannot send any to the terminal |
| Choosing a server or model | The list that Change Theme uses |
| Dialogs kept on disk | The state folder that holds recovery copies |

Four points shape the design:

1. **A server can be silent for minutes.** Ollama sends nothing while it loads a model and reads the messages. Stopping must work during that time.
2. **Some of the servers are on the internet.** What is sent to DeepSeek leaves the machine, costs money, and needs a secret key. Ollama is not always local either: it can pass messages on to cloud models.
3. **A dialog is not a file.** Save, close, quit and "modified" need rules of their own.
4. **Replies are not trusted.** They are shown, and nothing in them is ever run or written to a file by itself. Changes that a model proposes are made in a tab, if the user agrees, and are left unsaved.

Tools came later, and have [a specification of their own](spec-llm-tools.md).

**Not included:** workflows based on specifications, images, other services, a panel beside the code, and searching old dialogs. Changing files came later too, and has [a specification of its own](spec-llm-edits.md).

## 2. Requirements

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
| LLM-9 | The selection, or the current file, can be attached to a message. Nothing from the project is ever sent otherwise, unless the user has turned on [tools](spec-llm-tools.md) in that dialog |
| LLM-10 | A reply can be copied, or opened in a tab of its own, where any part of it can be selected |
| LLM-11 | The API key is never shown, logged, or written by yoke |
| LLM-12 | yoke makes no network request until a dialog needs one |
| LLM-13 | Any part of the messages can be selected and copied, by mouse or keyboard, and so can the whole dialog |
| LLM-14 | A tab in the messages of a dialog is copied as a tab |
| LLM-15 | Text copied from a dialog has no control characters except line ends and tabs |
| LLM-16 | A scroll bar on the right of the messages works like that of [the preview](spec-preview-scroll-bar.md). At its end, the messages follow a reply as it arrives. A selection stays as it is |
| LLM-17 | The messages keep their place when their width changes, and their end stays in sight if it was |

KEY-2 and KEY-3 apply: every action is in the command palette, and every mouse action has a key.

## 3. The tab

```
 yoke >  app.rs  dialog: Why does this lock?
 DeepSeek (remote)  12k of 1M  deepseek-flash  think: high              <- header
 You
   Why does this lock?
   [attached: src/app.rs, lines 10-42]
 deepseek-flash
   ▸ thinking: 1204 characters
   The second `lock()` waits for the first...
 ──────────────────────────────────────────────────
 And if I drop it first?                                                <- message box
 dialog  1:24
```

- **Header.** One row, with what matters most first, as a narrow window cuts off the end. While waiting it shows what is happening and for how long: `loading the model 0:42`, `reading the messages 0:12`, `thinking 0:08`, `replying`.
- **Messages.** The user's own are shown exactly as written, not as Markdown, so that pasted code stays as it is. Replies are shown as Markdown, except that single line breaks are kept: models often write one item per line without making a list. Each message is laid out by itself: a code block that is never closed then cannot swallow the messages after it, and new text means laying out one message, not the whole dialog.
- **Thinking** is shown while it arrives. Once the answer begins, one row gives its length. That row is a link: a click on it, or `Tab` and `Enter`, shows the text below it or hides it again. The rows above stay where they are. The text is also in the dialog's file.
- **Scrolling.** The messages stay at the end while a reply arrives, unless the user has scrolled up. Scrolling to the end takes them along again.
- **Message box.** At least 3 rows, and as many as the text needs up to a third of the tab.
- **Keys.** `F9` takes the messages as one more stop after the box, where the preview is in other tabs. There, the movement keys scroll, and `Tab` and `Enter` choose and open links, as in the preview. Anything typed or pasted there goes to the box, and so does the keyboard. `Esc` in a dialog does the first that applies: close a prompt, stop the reply, return to the box, return to one cursor. Today `Esc` in a panel returns to the editor before anything else, so stopping must be tried first.
- **Title.** The first words of the first message.
- **One at a time.** While a reply is arriving, sending does nothing except say so. Two requests would cost twice.

**Commands**

| Command | Default key | |
|---|---|---|
| New LLM Dialog | `F4` | |
| Open LLM Dialog | | Lists the dialogs of the current project first, newest first, with their age |
| Send Message | `Enter` in the box | No key of its own |
| Add Line to Message | `Alt+Enter` | Only in the box |
| Stop Reply | `Esc` | No key of its own: Return to One Cursor does this first |
| Change LLM Server, Change LLM Model, Change LLM Thinking, Change LLM Tools | | For this dialog |
| Attach Selection or File to LLM Dialog | | In a file: to the dialog that was in front last, or a new one. In a dialog: from the file that was in front last |
| Copy Reply, Open Reply in a Tab | | The last one |
| Copy LLM Dialog | | All of it. In the right-click menu it is called Copy All |
| Open LLM Settings | | |
| Clear LLM Dialog Logs | | |

A key has one command everywhere, whatever is in front. So `Enter` stays Insert Line Break, and the box takes that command as Send Message, as the preview takes it as "follow the link" today. A user who gives Insert Line Break another key moves sending with it.

Terminals do not tell `Shift+Enter` from `Enter`, so it cannot be used. `F4` and `Alt+Enter` work in the test terminals ([checks](../checks.md#checks-of-language-models)).

**Selecting in the messages.** Dragging selects, and a right-click opens a menu with Copy, if something is selected, and Copy All.

- *By keyboard,* `F9` goes to the messages. `Left`, `Right` and their word-wise forms show a cursor there, which all movements then move; until then, the arrows scroll. With `Shift` they select. `Ctrl+A` selects all, and `Ctrl+C` copies. `Esc` ends the selection, and the next one goes back to the box. While a reply arrives, `Esc` stops that first.
- *What is copied* is what is on screen, but lines that were only broken to fit the window are whole again, and bars beside quotes are left out.
- *Copy All* takes the Markdown of the replies instead, and the rows of tool calls and thinking. What is folded is left out.
- *Tabs and control characters* are described in [line ends and copying](spec-clipboard.md).
- A link opens when the button is released, as a selection may begin on it.
- While something is selected, a growing reply does not scroll. The selection ends if its rows change, as when a row above it is unfolded, or when something goes to the box.

**What a dialog does not do.** Save, Save As, Reload, Find, Replace and the preview do nothing there except say so in the status bar. Save All passes over dialogs.

**Closing and quitting.** The messages are kept already, so nothing is asked about them. A message that was written but not sent is asked about, with Discard or Cancel. A reply that is still arriving is stopped, and what has arrived is written to the dialog's file first, marked as stopped. Its question does not go back to the box then, so it does not count as unsent.

## 4. Structure

| Where | What |
|---|---|
| `yoke-llm` (new crate) | Servers, what they say about their models, requests, streams, errors. Knows nothing about files or the interface |
| `yoke/src/dialogs.rs` (new) | The files of dialogs, on a thread of their own |
| `yoke/src/app/dialog.rs` (new) | The tab: state, commands, keys and mouse |
| `yoke/src/document.rs` | `dialog: Option<Dialog>`, beside `preview`. The document's own buffer is the message box |
| `yoke-tui/src/dialog.rs` (new) | Lays out the messages on a worker thread, each by itself, and joins them into one `Sheet`. The page around it, with its scrolling and links, is that of the preview |
| `yoke/src/llm.rs` (new) | Reads `llm.toml` and the key |

Keeping the dialog inside `Document` leaves alone the code that needs only a buffer and a view, and all that passes over tabs without a path: watching, project search, and renames in the tree. The alternative, an enumeration of kinds of tab, is cleaner but touches some 80 places. These need a case for dialogs:

| Where | Today, for a tab without a path | For a dialog |
|---|---|---|
| `is_unused` | True until the first edit, and opening a file then replaces the tab | Never |
| `modified` | The text differs from what was saved | The box is not empty |
| `name` | `untitled` | The title |
| `save`, Save All, `advance` when closing | Offers to save it to a file | Never offers it; asks about an unsent message as in section 3 |
| `keep` | Unsaved text gets a recovery copy | The same. After a crash an unsent message is offered as an untitled text, without its attachments |

After a message is sent, the box gets a new `Buffer`. Undo then cannot bring the sent text back.

**The crate's interface**

```rust
pub struct Request {
    pub server: Server,            // kind, address, key
    pub model: String,
    pub think: Option<String>,     // as the server names it; none for its default
    pub context: Option<u32>,      // Ollama only
    pub messages: Vec<Message>,
}

pub enum Event {
    Waiting(Phase),        // loading the model, reading the messages
    Thinking(String),
    Text(String),
    Done(Usage, Ending),   // complete, or cut off by a limit
    Stopped,
    Failed(String),        // in words, for the user
}

/// Starts a thread. `report` is called for each event; it returns false to stop.
pub fn ask(request: Request, report: impl FnMut(Event) -> bool + Send + 'static) -> Stop;

impl Stop { pub fn stop(&self); }   // dropping it stops too

/// These two wait for the server's answer.
pub fn models(server: &Server) -> Result<Vec<Model>, String>;
pub fn details(server: &Server, model: &str) -> Result<Details, String>;   // remote, context, levels of thinking
```

`Server` is an enumeration with two kinds, not a trait: there are two, and both are ours. The kinds differ in how a request is written, how a line of the stream is read, and what happens in the silence. All else is shared.

Events carry the dialog's id, so that those for a closed one are dropped (architecture rule 4). A dialog has one request at a time, and each ends with one last event, so requests need no number. Text that arrives faster than the screen is drawn is joined up by the loop, which already handles all waiting messages before drawing. The message that is arriving is laid out on a worker thread, as the preview is, and only the latest state counts. The time in the header needs a deadline each second in `App::deadline`, or the loop would sleep until the next message.

Each request has an `Agent` of its own, as shutting one down is final.

**Where tools would fit.** `Event` gets a `Call`, and `Message` gets a result. Nothing is added for this now. [Their specification](spec-llm-tools.md), also for release 0.1, has the details.

## 5. The two servers

| | Ollama | DeepSeek |
|---|---|---|
| Address | `http://localhost:11434`, or as set | `https://api.deepseek.com` |
| Request | `POST /api/chat` | `POST /chat/completions` |
| Key | None | `Authorization: Bearer` |
| Stream | One JSON object per line | Server-sent events: `data:` lines, ended by `data: [DONE]` |
| Thinking arrives in | `message.thinking` | `delta.reasoning_content` |
| Thinking is set by | `think`: true, false, or one of `thinking.values` from `POST /api/show` | `thinking.type` and `reasoning_effort`: `low`, `high`, `max` |
| Silence | Nothing is sent, for minutes | `: keep-alive` comments |
| Token counts | `prompt_eval_count`, `eval_count` in the last object | `usage` in the last chunk, asked for with `stream_options.include_usage` |
| The end | `done: true` | `finish_reason`, then `[DONE]` |
| Models | `GET /api/tags` | `GET /models` |
| Size of the context | `num-ctx` in `llm.toml`, or `serving_context_length` from `POST /api/show` | `context_window` in `GET /models` |
| Levels of thinking | `thinking.values` from `POST /api/show` | `effort.supported_levels` in `GET /models`, and off |

The facts are from the documentation of [DeepSeek](https://api-docs.deepseek.com) and [Ollama](https://docs.ollama.com) on 29 December 2026. Its models are `deepseek-flash` and `deepseek-v4-pro`, both with a context of 1,048,576 tokens. Model names, prices and limits change, so none is written into the program except the default model.

**What is sent.** The whole dialog, each time: both servers keep nothing between requests. Earlier thinking is sent too, to both servers. DeepSeek needs it in a dialog [with tools](spec-llm-tools.md#9-the-servers), and ignores it in others. For Ollama, the model's template decides what to use.

**Stopping.** `ureq` 3.6 can shut down a connection from another thread. A test program did this while the server was silent before the reply, silent in the middle of it, and silent over TLS. The blocked thread came back in under 1 ms each time, and in the two cases without TLS the server was seen to lose the connection. Looking up a name and connecting cannot be interrupted, so each has a limit of 10 seconds; the tab does not wait for them, and a late answer is dropped.

Stopping closes the connection. DeepSeek's documentation does not say whether it then also stops charging. [It does](../checks.md#checks-of-language-models), by the balance in the account.

**Noticing a dead server**

- *DeepSeek* sends something at least now and then. If nothing at all arrives for 60 seconds, the connection is lost.
- *Ollama* can be silent for a good reason. While it is, before the reply or in the middle of it, yoke asks it for its loaded models (`/api/ps`) every 2 seconds on a second connection. The answer says whether the model is still loading, for the header. If there is no answer for 60 seconds, the server is gone, and the request is stopped. yoke-python-poc used TCP keepalive for this. Asking needs no socket options.
- The answer to `/api/ps` shows that the server is alive, not that it is getting anywhere with this request. As a last resort, a request with an hour of silence is stopped, as in yoke-python-poc. The time in the header lets the user decide sooner.

**Endings and errors**

| Case | What happens |
|---|---|
| Complete | The question and the reply are part of the dialog |
| Cut off by a limit (`length`) | The same, with a warning |
| Ended for another reason: `content_filter`, `insufficient_system_resource`, `aborted`, or one we do not know | As for a failure, with the reason |
| Ollama reports an error in the middle of a reply: a line with `error`, while the status stays 200 | A failure, with its text |
| Stopped, failed, or the stream ended without its end mark | What arrived stays on screen, marked. The question and the reply are not sent again as part of the dialog, and the question returns to the box if that is empty |
| Cannot connect; connection lost | One line that names the server |
| 401, 402, 429, 500, 503 from DeepSeek | One line in words: wrong key, no credit left, too many requests, server error, server busy |
| Another error status | The status, and the start of the server's own message |

Nothing is tried again by itself: with DeepSeek, that would cost money unseen.

**Context.** The header shows the tokens used by the last request and reply, against the size of the context. From 80% it says `nearly full`, and the status bar says that a new dialog may be needed. When Ollama's context is full it drops the oldest messages and says nothing.

**Safety of requests**

- **Proxies.** By default `ureq` sends everything through a proxy named in the environment, and to a plain HTTP address in clear text. Requests to Ollama never use one. Requests to DeepSeek do, as some networks need it; the proxy sees only encrypted data.
- Redirects are not followed, so neither the key nor the messages can be passed on to another address.
- The key is only sent over HTTPS.
- Certificates are always checked. There is no setting to turn this off.

**When it says `remote`.** Always for DeepSeek. For Ollama, if either is so:

- The address is not this machine or a private network: not `localhost`, a loopback or private IP address, a name that ends in `.local`, or a name without a dot.
- The model is a cloud model: `/api/tags` gives a `remote_host` or `remote_model` for it. Ollama does not promise that all of them have one, so the list also shows each model's name as the server gives it, and yoke never chooses a model by itself.

## 6. Settings

A new file, `~/.config/yoke/llm.toml`, which Open LLM Settings offers as a template until it is saved. `settings.toml` is not used, for two reasons: an older yoke refuses a file with a setting it does not know, and the code that changes one setting adds a new one after the last value, which would be inside a table.

```toml
# Settings for dialogs with language models. New dialogs use them.

# The server: "deepseek", or "ollama" for your own.
server = "deepseek"

[deepseek]
# The key does not go here, but in deepseek.key beside this file, which only
# you may be able to read, or in the variable DEEPSEEK_API_KEY.
model = "deepseek-flash"
# off, low, high or max
think = "high"
# Whether the model may list, read and search the files of the open project.
# What it finds is sent to DeepSeek. off, ask (before each step) or on
tools = "off"

[ollama]
address = "http://localhost:11434"
# Leave out to choose from the models that the server has.
# model = ""
# off, on, or a level that the model has. Leave out for the model's own default.
# think = "on"
# The size of the context, in tokens. Leave out for the model's own.
# num-ctx = 32768
# The same as above, for what is sent to this server.
tools = "off"
```

- A change made with the commands is for that dialog only. The file sets what new dialogs start with.
- The file is read when a dialog is opened or started, and not watched. Saving it in yoke also applies it to dialogs that have not begun.
- A new model that does not have the level of thinking in use gets its own default.
- Without a model, sending shows the list of models that the server has.
- An error in it is shown in the header, and stops new messages, not the editor. The next try to send reads the file again.

**The key** is read from the environment variable `DEEPSEEK_API_KEY` or, failing that, from the file `~/.config/yoke/deepseek.key`. It is not a setting, as people publish their settings. If other users can read the key file, yoke refuses it and says how to fix it. If there is no key, the message says both ways to give one.

## 7. Dialogs on disk

They go in `dialogs` in the state folder: `$XDG_STATE_HOME/yoke/dialogs/`, by default `~/.local/state/yoke/dialogs/`. Recovery copies are in the folder above. The code that lists those only looks at names with a dot, so it passes over `dialogs`.

- **Names** are the time that the dialog began, in UTC: `20261229T140322Z.jsonl`. A second one in the same second gets `-2`. UTC needs no time zone data, and names stay in order when clocks change. The list shows ages, not names.
- **Private.** The folder has mode 0700 and the files 0600.
- **Format.** One JSON object per line. The first has the format's version and the project folder. Each later one is a message with its time: a question with its server, model and thinking setting, or a reply with its text, thinking, token counts, and how it ended. Attachments are kept as they were sent.
- **Writing.** Lines are only ever added: the question when it is sent, the reply when it ends. After a crash, at most the reply that was arriving is lost. A last line that is incomplete is removed. When a dialog is opened again, a question without a whole reply is shown, marked, and not sent as part of the dialog, as for a stopped one. A file is created by the first message, so an empty dialog leaves nothing.
- If writing fails, the dialog goes on, and the status bar says that it is not being kept.
- **Two editors.** An open dialog's file is locked. Opening it in a second yoke says that it is open elsewhere; opening it again in the same one shows its tab. After locking, the editor checks that the file is still there, as it may just have been cleared.
- **Going on.** A dialog that is opened again keeps its last server, model and thinking, whatever new dialogs start with. Otherwise one held on the user's own server could go to DeepSeek without a word. The address is always the one in `llm.toml`.
- **Current project** means the folder in the project tree, or else the folder yoke was started in.

**Clear LLM Dialog Logs** says how many there are and their size, and offers Delete or Cancel. It covers all projects. Dialogs that are open, here or in another yoke, are left alone, and the result says so: each file is locked before it is deleted. Files are deleted, not moved to the trash, as the reason to clear them may be what they contain. Recovery copies of unsent messages are not touched.

Nothing is deleted by age. The files are small.

## 8. Attachments and privacy

- What is attached is listed with its size in the line above the message box, and below the question once it is sent. Several selections are attached one by one. `Backspace` at the start of the box removes the last one.
- The text is taken from the open tab, so unsaved changes are included. It is copied when it is attached, and later changes do not alter it.
- It is sent before the question, as a code block with the file's name relative to the project. For a file outside the project, that is only its name.
- If a question comes back to the box, so does what was attached to it.
- More than 256 KB is refused. On a slow local server even 16 KB, some 4,000 tokens, takes about a minute to read at the 70 tokens a second measured for yoke-python-poc.

The v0.1 specification said that the editor "makes no network requests". It now says that it makes none unless the user starts an LLM dialog, and points here.

## 9. Dependencies

| Crate | For | Notes |
|---|---|---|
| `ureq` 3.6, without default features | HTTP and TLS | Blocking, so no async runtime |
| `rustls` with `ring` | The cryptography for TLS | Compiles some C |
| `serde_json` | Requests, streams, files | Used through `Value`, without derive macros |

`deny.toml` must allow two more licences: `BSD-3-Clause` (`subtle`) and `CDLA-Permissive-2.0` (the list of certificate authorities in `webpki-roots`). Together they bring 29 packages into `Cargo.lock`.

**Size.** The limit for what this adds was 3 MB, and 10 MB for the whole program. With `aws-lc-rs`, the default of `rustls`, the program grew from 6.2 to 10.5 MB; with `ring`, to 8.4 MB. The tab and all the rest brought it to 8.7 MB. So it is `ring`, although `rustls` marks it as deprecated: it has no post-quantum key exchange. Someone who records what is sent to DeepSeek today, and has a large quantum computer one day, could then read it. Changing back takes a few lines.

## 10. Tests

**CI never uses the network or a key.** A fake server inside the tests listens on a local port and plays back a script: chunks, pauses, errors and lost connections. Each case runs for both kinds of server unless it belongs to one. The rule that a key needs HTTPS has a test of its own, and an address for tests inside the crate gets past it:

- a reply with and without thinking; characters split between chunks; keep-alive comments
- stopping before the first chunk, in the middle, and while connecting
- every row of the table of endings in section 5; a redirect is not followed, and a proxy in the environment gets nothing meant for Ollama
- what counts as `remote`: addresses, names and cloud models
- a server that is silent but alive goes on, and a dead one is noticed (with short limits)
- the key is in no error, no log line and no file
- files: written and read back, an incomplete last line, two in one second, modes, two editors, clearing with one open
- the tab: sending, stopping, switching tabs during a reply, closing, quitting, resizing

**Against the real servers.** `yoke --ask SERVER` reads questions from standard input, one per line, and prints each reply and its token counts. The questions form one dialog. `Ctrl+C` stops a reply as `Esc` does in the tab, and ends the program if none is arriving. A list in [checks.md](../checks.md) is gone through for both servers in every pull request that touches the crate, and its results are recorded there:

1. A short question. The reply streams.
2. A second question that refers to the first.
3. Stopping while it waits, and while it replies.
4. A wrong key (DeepSeek); a server that is switched off (Ollama).
5. A question long enough to see the counts grow.

## 11. Order of work

All of it is merged. One pull request at a time, each merged before the next began, as in [the last workplan](workplan-review-fixes.md).

| PR | What | Done when | Merged |
|---|---|---|---|
| 1 | The crate: both servers, streams, stopping, errors, with the fake server; `llm.toml`, the key, and `--ask` | The tests of section 10 for the crate pass; both real servers answer and stop; the size is measured | #37 |
| 2 | The tab: box, messages, sending, stopping, closing and quitting, and a header with the server, the model and `remote` | A dialog of several messages works with both | #38 |
| 3 | The rest of the header, changing server, model and thinking, and Open LLM Settings, which makes `llm.toml` | LLM-5 and LLM-6 | #40 |
| 4 | Keeping, opening and clearing dialogs | LLM-7 and LLM-8 | #39 |
| 5 | Attaching, copying, opening a reply in a tab | LLM-9 and LLM-10 | #41 |

PR 4 was built before PR 3. Later came showing past thinking (#42), keeping single line breaks in replies (#44), selecting in the messages (#58), and copying tabs and control characters (#67).

## 12. Decisions

| | Question | Decision |
|---|---|---|
| 1 | Rust, or yoke-python-poc as it is? | Rust, with yoke-python-poc's pattern. One program to install, and yoke-python-poc prints as it goes, so it would need much change |
| 2 | Tab or panel? | A tab. A panel beside the code can come later, and would hold the same dialog |
| 3 | Which servers? | Ollama and DeepSeek |
| 4 | Where are dialogs kept? | In yoke's state folder under the home folder, named by time, with a command to clear them |
| 5 | Tools? | Not at first. They came before the release, with [a specification of their own](spec-llm-tools.md) |
| 6 | What was left out after the review? | A header that can be clicked, copying single code blocks, and clearing one project's dialogs only |
| 7 | What does `Enter` do in the box? | It sends. `Alt+Enter` adds a line without sending |
| 8 | Is an exchange that was stopped or failed sent again as part of the dialog? | No, as in yoke-python-poc. It stays on screen, marked. If it changed files, it is sent: the model could otherwise change them again. *Replaced on 31 December 2026: completed steps are always kept, see [interruptions](spec-llm-recovery.md)* |
| 9 | Which cryptography for TLS? | `ring`, for its size (section 9) |

There are no open questions.
