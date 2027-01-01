# Approval

What a model may do without a question is up to you.

## Yolo mode

**Turn Yolo Mode On or Off** in the palette lets models do everything without asking you, in every dialog, until you turn it off or close yoke. The top row of each dialog then begins with `YOLO`.

- All tools, changes and toolboxes can be used, also those that your settings have `off`, except the boxes of [tool servers](tool-servers.md). Your settings apply again when you turn it off.
- What tools find is sent, and so are questions to brave.ai, searches and addresses of pages. **What was sent cannot be taken back.**
- Files are changed, created and replaced at once. New ones open behind the tab in front. A file with unsaved text of yours is changed or replaced in its tab, but not saved.
- What tools cannot reach stays out of reach: files that Git ignores, files outside the workspace, `.git`, `.gitignore` and yoke's own files.

Each row that yolo mode allowed says `[yolo]`. A file that the model reads can mislead it, and nobody looks before it acts. yoke keeps no earlier versions of your files, so **use a Git repository as the workspace, and commit first**. To have it always, put `approval = "yolo"` at the top of the settings for language models.

## A classifier in place of you

**Change LLM Approval** in the palette lists all the ways to approve what a model does, for all dialogs. Between the settings and yolo mode is a place for a classifier: a program that looks at what you would be asked, and allows it, refuses it, or asks you.

**There is no real classifier yet, only a stand-in that looks at nothing.** It always gives the answer that you choose: `ask` leaves everything to you, as the settings do, `allow` agrees to everything that you would be asked, and `refuse` refuses it. What is `off` stays off. The top row of each dialog says so, for example `STAND-IN: ALLOW`. With `allow`, nobody checks anything, so commit to Git first.

To have it always, put `approval = "classifier"` at the top of the settings, and `stand-in = "ask"`, or another answer, under `[classifier]`.
