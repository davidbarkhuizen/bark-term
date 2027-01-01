# Archive

Specifications, results and plans of finished work. They say why something was built as it is, and how it was at that time, with paths and lines of the code from then. They are no longer kept up to date.

**What holds today** is in [the specification](../spec.md), which has every requirement, in [the architecture](../architecture.md), and in [the checks](../checks.md).

| Document | About | Requirements | Built |
|---|---|---|---|
| [plan-v0.1.md](plan-v0.1.md) | The brief, milestones, risks and decisions for v0.1 | | 30 December 2026 |
| [m0-results.md](m0-results.md) | The first prototype: speed, toolkit, keys | Targets of section 5 | 27 December 2026 |
| [spec-project-pane.md](spec-project-pane.md) | Menu of the project pane, and moving files | TREE | 28 December 2026 |
| [spec-editor-menu.md](spec-editor-menu.md) | Menu in the text | EDIT-19, EDIT-20 | 29 December 2026 |
| [spec-settings.md](spec-settings.md) | Settings file and themes | CONF-3 to CONF-9 | 29 December 2026 |
| [spec-llm-dialog.md](spec-llm-dialog.md) | Dialogs with language models, and the two servers | LLM-1 to LLM-17 | 29 December 2026 |
| [spec-llm-tools.md](spec-llm-tools.md) | Tools with which a model reads the project | TOOL-1 to TOOL-10 | 29 December 2026 |
| [spec-llm-edits.md](spec-llm-edits.md) | Changes that a model proposes | TOOL-11 to TOOL-17 | 29 December 2026 |
| [workplan-review-fixes.md](workplan-review-fixes.md) | Seven bugs from a review of the code | | 29 December 2026 |
| [spec-clipboard.md](spec-clipboard.md) | Windows line ends, and copying from dialogs | EDIT-22 to EDIT-24, LLM-14, LLM-15 | 30 December 2026 |
| [spec-preview-scroll-bar.md](spec-preview-scroll-bar.md) | Scroll bar of the Markdown preview | MD-7, MD-8 | 30 December 2026 |
| [spec-project-pane-edge.md](spec-project-pane-edge.md) | Movable edge of the project pane | TREE-11 | 30 December 2026 |
| [spec-llm-toolboxes.md](spec-llm-toolboxes.md) | Boxes of tools, which a model opens itself | TOOL-29 to TOOL-36 | 30 December 2026 |
| [spec-llm-first-boxes.md](spec-llm-first-boxes.md) | The boxes `workspace`, `time` and `external-llm` | TOOL-37 to TOOL-44 | 30 December 2026 |
| [spec-llm-system-prompt.md](spec-llm-system-prompt.md) | The system prompt, and the trials behind it | LLM-18 to LLM-22 | 30 December 2026 |
| [spec-workspace.md](spec-workspace.md) | *Workspace* in place of *project* | WORK | 30 December 2026 |
| [spec-llm-approval.md](spec-llm-approval.md) | Who approves what a model does, and yolo mode. The classifier has [a specification of its own](spec-llm-classifier.md) | APPR | 30 December 2026 |
| [spec-llm-create-file.md](spec-llm-create-file.md) | Creating files, and replacing all of one | TOOL-45 to TOOL-56 | 31 December 2026 |
| [spec-llm-classifier.md](spec-llm-classifier.md) | The wiring for an approval classifier, with a stand-in. A real one is not built | APPR-8 to APPR-17 | 31 December 2026 |
| [spec-llm-export.md](spec-llm-export.md) | Dialogs as Markdown and as HTML | LLM-23 to LLM-34 | 31 December 2026 |
| [spec-llm-pdf.md](spec-llm-pdf.md) | Reading PDF files, by a tool server | TOOL-62 to TOOL-68 | 31 December 2026 |
| [spec-llm-fetch.md](spec-llm-fetch.md) | Searching the web and fetching pages, by a tool server | TOOL-70 to TOOL-78 | 31 December 2026 |
| [spec-llm-tool-limit.md](spec-llm-tool-limit.md) | How many steps a question may have, or no limit | TOOL-79 to TOOL-83 | 31 December 2026 |
| [spec-llm-recovery.md](spec-llm-recovery.md) | Interrupted questions, waiting for a server, and a warning before the limit. The trial with real models has not been held | LLM-41 to LLM-51, TOOL-84 to TOOL-86 | 31 December 2026 |
| [spec-llm-context-share.md](spec-llm-context-share.md) | A mark before the user's text, and the share of the context in the top row | LLM-35 to LLM-40 | 31 December 2026 |
| [spec-llm-delete-move.md](spec-llm-delete-move.md) | Longer texts, appending, and moving files, also to the trash | TOOL-87 to TOOL-97 | 31 December 2026 |
| [spec-launcher.md](spec-launcher.md) | An icon and a launcher for the desktop | DESK-1 to DESK-4 | 31 December 2026 |
| [spec-last-location.md](spec-last-location.md) | Opening the last workspace or file again | LAST-1 to LAST-6 | 31 December 2026 |
| [spec-llm-mark-only-in-box.md](spec-llm-mark-only-in-box.md) | The mark before the user's text only in the message box | LLM-35 | 31 December 2026 |
| [spec-hide-git.md](spec-hide-git.md) | Hiding `.git` in the tree, and a warning for repositories | TREE-12, TREE-13, CONF-10 | 1 January 2027 |

When a feature is built, its requirements go into the specification, and its own document comes here.
