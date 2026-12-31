# Exporting LLM dialogs

Proposed on 31 December 2026, and revised on the same day after [the owner's decisions](#11-decisions). Built on the same day: what came out differently is in [section 12](#12-as-built). "Today" means the code at `0531788`.

**[V]** was read in the code of yoke. **[T]** was tried on 31 December 2026, with yoke's own Markdown parser or by counting in the owner's 18 kept dialogs. Everything else is a proposal.

## 1. Summary

**Export LLM Dialog**, in the palette, offers two formats, each in two versions:

| | Summary | Detail |
|---|---|---|
| **Markdown,** to go on working with | Opens in a new tab, with the Save As prompt | The same |
| **HTML,** one finished document to read or pass on | Asks where to save it, and writes the file | The same |

- **The summary** is the conversation: questions, replies, and one line for each tool call. It is a selection, not written by a model.
- **The detail** has all of that, and the system prompt, thinking, the texts of attachments, and what each tool was asked and found.

**Copy LLM Dialog** then copies the same text as the Markdown summary.

No new dependencies, settings or default keys.

Three points shape the design:

1. **Both formats are made from the dialog,** not one from the other. What the user changes in the Markdown is not in the HTML.
2. **In Markdown, a message can swallow all that come after it.** On screen each is laid out by itself. Preventing this is most of the work for Markdown ([section 5](#5-markdown-keeping-messages-apart)).
3. **In HTML, a browser acts on what it finds.** So nothing that a model wrote may reach it as HTML ([section 6](#6-html)).

## 2. What there is today

| Today [V] | Why it is not enough |
|---|---|
| **Copy LLM Dialog** puts the whole dialog on the clipboard | Speakers are bare lines (`You`), so questions and replies run together once it is rendered. It depends on what is folded. Over SSH, the clipboard may not work at all |
| **Open Reply in a Tab** opens the last reply, which can then be saved | One reply, without the question |
| The dialog's own file, `~/.local/state/yoke/dialogs/*.jsonl` | Complete, but JSON, and made for yoke alone |

**Why these two.** Replies are Markdown already. It can be read and shortened as plain text, yoke can preview it, also over SSH, and Git hosts, note programs and other models take it as it is. HTML looks finished in any browser, can fold long parts, and keeps messages apart by itself.

An export is for reading. **yoke does not read one back**: to go on with a dialog, there is **Open LLM Dialog**.

## 3. Requirements

| ID | Requirement |
|---|---|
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

## 4. What the user sees

### The command

`Export LLM Dialog`, named `export-llm-dialog` in the key bindings, without a default key. It is also in the right-click menu of the messages, below Copy All, as **Export**.

| Situation | What happens |
|---|---|
| Not in a dialog | `only in an LLM dialog`, as with other commands |
| Nothing was asked yet | `there is nothing in this dialog yet` |
| A reply is arriving, or a step waits for the user | `a reply is still arriving: wait for it, or stop it`. Half a reply would look like a whole one |
| Otherwise | The list below |

```
Export dialog
  Markdown, summary   opens in a tab
  Markdown, detail    opens in a tab; with file contents and system prompt
  HTML, summary       saves a file
  HTML, detail        saves a file; with file contents and system prompt
```

It is a list as for **Open LLM Dialog**: the arrows and `Enter`, or typing a part of the title. The first is chosen at the start. `Esc` exports nothing.

- **Markdown:** the tab opens beside the dialog, with the Save As prompt over it. `Enter` saves. `Esc` leaves an ordinary unsaved text in the tab, and closing it asks as always.
- **HTML:** the same prompt, without a tab. After saving, the status bar says `exported to ~/code/yoke/2026-12-31-why-does-this-lock.html`. yoke does not open it. `Esc` exports nothing.

A dialog from earlier is opened first, with **Open LLM Dialog**. The message being written and what is attached to it are not part of the export.

### The name

The prompt begins with the workspace folder, or the current folder if there is no workspace, and a name made of the day the dialog began and its first words:

```
Save as: ~/code/yoke/2026-12-31-why-does-this-lock.md
```

Letters and digits of any script stay, in lower case. Everything else becomes a single `-`. The words are cut at 50 characters, between words where possible. If nothing is left, the name is `2026-12-31-dialog.md`. HTML ends with `.html`. The detail has `-detail` before that, so that it does not replace the summary, and is not passed on by mistake.

Both formats ask before they overwrite a file, and report what went wrong, as Save As does today [V]. Neither writes over a file that is open in another tab.

Over SSH, the file is on the remote machine. To see the HTML, it has to be copied from there.

### Copy LLM Dialog

It copies exactly the Markdown summary, and so does **Copy All** in the right-click menu. There is then one form of a dialog as text, in place of two that differ a little.

| | Today [V] | Then |
|---|---|---|
| Speakers | Bare lines | Headings, and questions as quotes |
| An open code block in a reply | Swallows what follows where the copy is rendered | Is closed |
| Thinking and results of tools | Copied if they are unfolded | Never. For those: the detail, or select and copy them |
| While a reply arrives | Copies what is there | The same, with `*[still arriving]*` at the end. Unlike an export, a copy is quickly made again |

The cost: where Markdown is not rendered, the marks are seen, such as `## You`, `>` and `Vec\<String>`.

**Not changed:** `Ctrl+C` copies what is selected as it is on screen. **Copy Reply** copies the model's own Markdown, without the changes of section 5. **Open Reply in a Tab** gives it exactly as it came.

### The summary, in Markdown

````markdown
# Why does this lock?

*31 December 2026*

## You

> Why does this lock?

*Attached: `src/app.rs, lines 10-42` (2 KB)*

## qwen3.6:35b-a3b

I'll look at the caller first.

- `read_file src/main.rs (3 KB)`
- `search_files "lock\(" (1 KB)`

The second `lock()` waits for the first:

```rust
let a = m.lock();
let b = m.lock();
```

## You

> And if I drop it first?

## qwen3.6:35b-a3b

Then it wor

*[stopped]*
````

The HTML has the same parts in the same order.

| Part | In the summary |
|---|---|
| Title | The first words of the first question, up to 50 characters |
| Date | The day the first question was asked, in the user's time zone |
| Speaker | A heading of level 2: `You`, or the model that answered. A change of model is then visible |
| Question | A quote, with its line breaks kept |
| Attachment | Its name, lines and size, as on screen |
| Text before a tool call | As a reply |
| Tool call | One list item, with the words of its row on screen. That includes errors, refusals, `[yolo]` and who decided |
| Changes to files | The same row, such as `edit_file src/app.rs`. The change itself is in the file, and in Git |
| Reply | The model's Markdown, except as in section 5. Its headings keep their level |
| End | `*[cut off by a limit on its length]*`, `*[stopped]*`, `*[failed: why]*`, `*[the model gave no answer]*` or `*[stopped after 20 steps]*`. Whether it is sent next is left out, as it means nothing to a reader |
| Counts of tokens and requests | Left out |

A question that failed and was asked again is there twice, as on screen.

**Why questions are quotes.** They are set apart from replies even where headings are not shown. A quote also ends by itself, so a code block left open in a question cannot go beyond it [T].

**Why replies keep their headings.** Of 56 replies, 10 or fewer have a heading of level 1 or 2, and 16 have one of level 3 [T]. Moving them all down would keep the outline tidy, but changes the model's text and runs out of levels. The quotes still show where each turn begins.

### The detail, in Markdown

It has all of the summary, in the same order, and these in their places:

| Part | In the detail |
|---|---|
| System prompt | After the date, and again where another model took over, as it was sent |
| Text of an attachment | Below its name |
| Thinking | Before the text or the reply that it led to, below the line `*Thinking*` |
| What a tool was asked | Below its row: the arguments as JSON, whole, as the row cuts off long ones |
| A change to a file | In place of the arguments: the lines that go and come, marked `-` and `+`, as a `diff` block. Arguments that cannot be read are shown as they came |
| What a tool found | Below that, exactly as the model got it, also if it is an error |
| Tokens | At the end of each reply: read and written, and the number of requests |

````markdown
- `read_file src/main.rs (3 KB)`

```json
{ "path": "src/main.rs" }
```

```text
1: use std::sync::Mutex;
...
```
````

Each added text is a code block of its own, whose fence is longer than any in the text, as for attachments today [V]. So nothing in it acts as Markdown or HTML, and it cannot end early. The blocks are not folded: Markdown has no folding, and the usual way around that, `<details>`, is HTML, which yoke's preview does not show. The HTML version does fold them.

## 5. Markdown: keeping messages apart

What was tried [T]: a reply with each of these at its end, followed by `## You` and a quote.

| Left open in a reply | What becomes of the messages after it | In the export |
|---|---|---|
| A code block | **All of them become code** | It is closed, with the same marks that opened it |
| `<!--` or `<pre>` | **All of them disappear** | See below: it is no longer HTML |
| `<div>` | Not affected | The same |
| A code block in a list or in a quote | Not affected | Left alone |
| A formula, `$$` | Not affected | Left alone |

This happens in practice: 1 of the 56 replies seems to have a code block that is not closed, as happens when a reply is stopped or cut off.

**HTML becomes visible text.** Wherever the parser finds HTML, in questions and replies, `<` becomes `\<`. HTML in code is not HTML to the parser, and stays as it is. So do links like `<https://example.com>`. There are three reasons:

- Nothing after it can disappear.
- Nothing is lost. Outside code, `Vec<String>` is shown as `Vec` today [T].
- Nothing from a model acts as HTML in the program that shows the export.

The cost: a `<br>` in a table, or `<details>`, is shown as text.

**How it is done.** One function in `yoke-syntax`, which has the parser:

1. Parse, and escape every `<` in the ranges that are HTML. Repeat while HTML is found, as what was inside it is now Markdown. Each round escapes at least one, so it ends.
2. If the text then ends in an open fenced block outside any list or quote, add a line that closes it.

Titles, model names and reasons for a failure are not Markdown, so characters with a meaning there are escaped. Tool rows and names of attachments go into code, with enough backticks around them.

**What remains.** If two replies define the same reference, such as `[1]: https://…`, the first definition holds for both. That is rare, and the addresses can still be read in the source.

## 6. HTML

### What it looks like

One column of comfortable width, in the fonts of the reader's system, with the title and the date on top. Questions are set off from replies by a background. The colours follow the reader's choice of light or dark. The styles are in the file.

| Part | In the HTML |
|---|---|
| Message | An element of its own (`<section>`), so an open code block or formula ends with it |
| Question | As plain text, exactly as typed, with its spaces and line breaks |
| Reply | Its Markdown as HTML. Single line breaks are kept, as on screen, since models often write one item per line |
| Code | In a box that scrolls sideways, without colours. The language stands above it |
| Thinking, system prompt, attached texts, tools (detail) | Folded, with `<details>`, which needs no script. The row that is always shown says what it is and how long |
| Changes to files (detail) | Added and removed lines, marked by `+` and `-` as well as by colour |

### Safety

Everything that did not come from yoke, which includes names of models, files and tools, is escaped before it goes into the file.

| Found in a message | In the HTML |
|---|---|
| HTML, such as `<script>`, `<img>` or `Vec<String>` | Visible text |
| A link to `http`, `https` or `mailto` | A link |
| A link to anything else, such as `javascript:` or `file:`, or to a file by its path | Its words, and the address as text |
| An image | Its description, and its address as a link. It is not loaded: the address could carry private text to a stranger |
| A formula, a diagram, a footnote | Its source |

As a second guard, the file tells the browser to load nothing and run nothing:

```html
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
```

### How it is made

`yoke-syntax` gets a second function, which writes HTML from the events of the Markdown parser. Two shorter ways were looked at [V]:

| Way | Why not |
|---|---|
| The HTML writer of `pulldown-cmark` | It is switched off in yoke, and needs one more package. It passes on HTML, images and any link, so every event would have to be filtered anyway |
| The tree that the preview uses | It has only labels such as `[math]` or `[diagram: mermaid]` in place of what a terminal cannot show, so the source would be lost |

For this, the parser runs without formulas, footnotes and metadata, which leaves their source as text.

## 7. Privacy

| Risk | What is done |
|---|---|
| Files that tools read, and attached files, go along unnoticed | The summary leaves them out, and names them. It is the first choice in the prompt |
| **The detail has them whole,** and the user's own instructions from the system prompt | The user chooses it each time, the list says what is in it, and the file's name says `-detail` |
| **The HTML is not seen before it is saved,** and folded parts are easy to overlook afterwards | The detail says below its title that it has file contents, thinking and the system prompt. A folded row says how long its text is |
| Something private is taken out of the Markdown, and is still in the HTML | The README says that both come from the dialog. To pass on a shortened version, use the Markdown |
| **The conversation itself can quote them** | Nothing can be done by rule. Markdown is seen in the tab before saving, HTML is not. The README says so |
| Dialogs are readable only by the user, but a saved export has the usual rights of a new file [V] | Accepted: it is made to be passed on. The README says so |
| Saved in the workspace, it can be committed, and models with tools can read it | Accepted, as with any file. The path can be changed in the prompt |
| A model can write an image with an address that carries private text. yoke does not load images, but another program may when it shows the Markdown | HTML: never loaded. Markdown: left alone, as images can be meant. The README says so |

## 8. Changes to the code

| Where | Change |
|---|---|
| `yoke-syntax/src/markdown.rs` | The function of section 5 |
| `yoke-syntax/src/markdown/html.rs` (new) | The function of section 6, which turns one message into HTML |
| `yoke/src/export.rs` (new) | Makes a list of parts from `&[Exchange]`, for either version, and the name. Two writers turn the parts into Markdown and into HTML, so both formats always have the same contents. It knows nothing of the interface, so tests need no app |
| `yoke/src/dialogs.rs` | `Exchange` gets the time of its question. **The files have it already, but it is dropped when they are read** [V]. The format and its version stay |
| `yoke/src/app/dialog.rs` | The command, with its checks. `row`, `label` and `first_words` are shared with the export |
| `yoke/src/prompt.rs` | Actions for the four choices, and a prompt for the path of the HTML. The list exists [V] |
| `yoke/src/disk.rs` | A job that saves a text without a tab. Save As needs a document today, but the writing below it, `yoke_workspace::save`, does not [V] |
| `yoke/src/app.rs` | Runs the command, using `add_untitled` for Markdown. `ask_where` takes a suggested path. For HTML: the question before overwriting, and the result |
| `yoke/src/app/messages.rs`, `yoke/src/command.rs` | The menu item and the entry in the palette. `copy_dialog` uses the Markdown summary, and `Dialog::text` goes |
| `README.md`, `spec-v0.1.md`, `checks.md` | The command and section 7, LLM-23 to LLM-34, and their tests |

The text is made in the interface's thread, like that of Copy LLM Dialog, and written on the thread for files. The HTML is made when the format is chosen, so a reply that arrives while the prompt is open is not in it. The longest dialog so far is 38 KB [T].

**The same for every provider:** only the name of the model differs.

## 9. Tests

- A dialog with an attachment, steps, a change of model and each kind of end gives exactly the expected text, in both versions of both formats.
- Folding and unfolding makes no difference, also to Copy LLM Dialog, whose text is that of the Markdown summary.
- Copied while a reply arrives, the text ends with the mark for that. Copy Reply and a selection are copied as before.
- For each row of the table in section 5, and for HTML inside HTML: parsed again, the Markdown has every speaker's heading and every question.
- `Vec<String>` is still there after parsing. HTML in code is unchanged.
- Thinking, results of tools, texts of attachments and the system prompt are not in the summary, and are whole in the detail.
- yoke adds the server's address and the workspace's path to neither.
- For each row of the safety table in section 6, in a question, a reply, a title, and the names of a model, a file and a tool: the HTML has no element or address that yoke did not write.
- For the texts of `commonmark-spec.txt`, which the parser's tests use already: every element of the HTML is closed, and only elements and attributes from a fixed list are in it.
- Formulas, diagrams and footnotes are in the HTML as source.
- The HTML refers to no other file or address except in links.
- In the detail, a result with code fences and HTML in it stays inside its block.
- Control characters and marks that change the direction of text are replaced.
- Names: other scripts, only punctuation, a long first word, several lines.
- The date is that of the first question, also for a dialog that was opened again.
- Each row of the table in section 4. `Esc` in the prompt keeps the tab for Markdown, and writes nothing for HTML. An existing file is not overwritten without asking, nor one that is open.

By hand: export a real dialog in all four ways. Look at the Markdown with `F8` and on GitHub. Look at the HTML in Firefox and Chromium: narrow and wide, light and dark, and with the network panel open.

## 10. Order of work

1. The function for Markdown in `yoke-syntax`, with its tests.
2. The time in `Exchange`, and `export.rs` with the parts and the Markdown.
3. The command, the list and the prompt, and Copy LLM Dialog. **Markdown can be used from here on.**
4. The function for HTML, with its tests, and the styles.
5. Saving without a tab.
6. The documents.

## 11. Decisions

By the owner, on 31 December 2026:

| | Question | Decision |
|---|---|---|
| 1 | Only the conversation, or everything? | **Both are offered:** summary and detail |
| 2 | A tab with a Save As prompt, or straight to a file? | **The tab,** for Markdown |
| 3 | Markdown, HTML or PDF? | **Markdown and HTML.** Markdown is good for working with, HTML as a single document. Only the Markdown opens. PDF is not part of this: either format can be printed to PDF with other programs |
| 4 | Is the HTML made from the dialog, or from the Markdown in the tab? | **From the dialog.** From the tab, changes would be in it, and it would work for any Markdown file, but folding and the separation of messages would be lost |
| 5 | Is HTML in a message shown as text, in both formats? | **Yes,** it is escaped and never rendered. A model that wants to deliver HTML can do so as a file, with `create_file` |
| 6 | Does Copy LLM Dialog copy Markdown too? | **Yes,** the summary |
| 7 | When is it built? | In a session of its own, after this specification |

Not proposed: PDF, colours for code in the HTML, opening the HTML in a browser, exporting several dialogs at once or straight from the list, exporting a selection (Copy does that), a setting for the folder, and importing.

## 12. As built

| Section | Difference | Why |
|---|---|---|
| 4 | The Markdown in the tab counts as unsaved text, and has a recovery copy. A text that yoke opens in a tab of its own did not until now | Otherwise, closing the tab would not ask |
| 5 | Three dashes that text follows directly become four | Some programs, and yoke's preview, take everything from there to the next three dashes for metadata, and leave it out |
| 6 | The parser runs with formulas, and writes their source | Without them, `$a_1*b*c$` would lose its marks |
| 6 | `\(` and `\[` keep their backslash | Models write formulas that way, and Markdown would drop it |
| 6 | The definition of a footnote, or of a link that nothing uses, is shown as text | Markdown leaves it out |
| 6 | The whole line after the marks of a code block stands above it, not only the language | Nothing is lost |
| 7 | An address in the reason for a failure is replaced by `(address left out)` | It can be that of the user's own server (LLM-29) |
| 4 | Quitting waits for the HTML to be saved | A question before overwriting, or a failure, would not be seen |

By hand, with a made-up dialog: the Markdown was rendered by GitHub, and the HTML by WebKit: narrow and wide, light and dark, folded and open. WebKit loaded nothing but the file, and ran no script. **Not looked at in Firefox or Chromium:** Firefox is not installed on the computer that was used, and Chromium did not start there.
