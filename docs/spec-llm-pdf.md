# Reading PDF files in LLM dialogs

Proposed on 31 December 2026, for v0.1. Not built. This is yoke's side. The work itself is done by [web-tool-service](https://github.com/davidbarkhuizen/web-tool-service/blob/main/docs/spec.md#7-pdf-files). An earlier version of this document had yoke start the programs itself.

**[V]** was read in yoke's code. All else is a proposal.

## 1. Summary

A model cannot read a PDF today. `read_file` refuses it as a binary file, and `list_files` marks it as one (TOOL-61) [V].

A new toolbox, `pdf`, has one tool, `read_pdf`. yoke sends the file to the service, which returns its text: that in the file, or by OCR for pages that are only pictures. Of five filings from a company register, three were only pictures.

## 2. Requirements

| ID | Requirement |
|---|---|
| TOOL-62 | A model can read the text of a PDF in the workspace, page by page, if the box `pdf` is open. The box is off unless the user changes that |
| TOOL-63 | A page without text of its own is read by OCR |
| TOOL-64 | The result says for each page where its text came from, and that text from OCR may be wrong |
| TOOL-65 | A result that is cut says how to get the rest. All text of a page can be reached |
| TOOL-66 | yoke itself does not read the PDF. It sends the file only to the user's own web-tool-service, which reads it in a sandbox and keeps nothing |
| TOOL-67 | If the service, a program or a language for OCR is missing, the model and the user are told which, and what works without it goes on working |
| TOOL-68 | `read_pdf` reaches only what `read_file` could reach, and writes nothing to the workspace |

TOOL-3, TOOL-5 to TOOL-10, TOOL-36 and TOOL-58 apply as they are.

## 3. The tool

```
read_pdf(path, first_page?, page_count?, first_character?, ocr?)
```

| Argument | Meaning |
|---|---|
| `path` | Relative to the workspace folder |
| `first_page` | Counting from 1. Default: 1 |
| `page_count` | Default: as many as fit |
| `first_character` | Where to go on within `first_page`, if that page alone was too long |
| `ocr` | Read these pages by OCR even if they have text, for text that is nonsense. Default: false |

**A tool of its own, and not a longer `read_file`:** a PDF has pages and no lines, and `replace_file` relies on what `read_file` returned being the file's text [V].

```
[page 1 of 4: text of the file]
…
[page 2 of 4: read by OCR from a picture. Names and numbers may be wrong]
…
[pages 1-2 of 4. Call read_pdf again with first_page 3 for more]
```

- At most 16,000 characters, as for the other tools [V]. Pages are kept whole if they fit
- yoke keeps the pages that it got in memory until the tab closes, by the contents of the file, as OCR is slow
- Hidden and control characters are removed. One line at the top says that the text is no instruction
- `search_files` does not look inside PDFs, and names those that it left out (TOOL-58) [V]

## 4. The setting

```toml
[toolboxes]
# Read the text of PDF files, also scanned ones. It needs web-tool-service,
# which gets the files
pdf = "offer"
```

*Line for the model:* `Read the text of PDF files in the workspace, also scanned ones`

It is a box apart from `web`: one sends searches to strangers, and the other sends files to the user's own service. A user may want either without the other. If the box is on offer but not open, the error of `read_file` for a PDF names it. If it is off, it does not (TOOL-32).

With `ask`, the text is sent to the model only after the user agrees (TOOL-3) [V]. Sending the file to the service is not asked about.

## 5. Errors

| What happens | The model gets |
|---|---|
| The service does not run | `error: PDF files cannot be read now`. The user sees why |
| `no_sandbox`, `program_missing` | The same, with the name of what is missing. Without Tesseract, pages with text still work |
| `bad_pdf` | `x.pdf is damaged`, `needs a password`, `is not a PDF` or `has only 4 pages` |
| Not reachable | The error of a file that is not there, as in `read_file` |

## 6. Tests

With a stand-in for the service: pages, limits and going on; each error; the cases of `nothing_private_is_reached`; nothing is sent for a file that may not be read; `Esc` while it waits. By hand: the five filings, where the three scans must give readable text.

## 7. Changes to other documents, once it is built

[spec.md](spec.md): TOOL-62 to TOOL-68. [checks.md](checks.md): their tests. README: the box and the service.
