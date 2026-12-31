# From project to workspace

Proposed on 30 December 2026, for v0.2. Built. "Today" means the code at `0caf12b`.

## 1. Summary

yoke calls the folder that is open a *project*. That suggests more than there is: a project file, a language, a build, or a Git repository. There is only a folder. From now on it is called a **workspace**.

**A workspace is the path of a folder, its root.** Everything in the folder belongs to it.

- It has no file of its own, no name besides the folder's, and no type.
- It need not be a Git repository. If it is in one, **everything that yoke does with Git stays**: search, replace and the model's tools leave out what `.gitignore` and Git's other rules exclude, and `.git` itself. Outside a repository nothing is ignored, and yoke says so, as today.
- A window has one workspace, or none, as today.

**This changes names, and nothing else that yoke does.** But the old names are not read any more, which is [a breaking change](#4-a-breaking-change).

## 2. Requirements

| ID | Requirement |
|---|---|
| WORK-1 | yoke says *workspace* wherever it says *project* today: on the screen, in commands, in settings, to the model and in the documentation |
| WORK-2 | Old names in the settings are not read any more, and get the error for an unknown name ([section 4](#4-a-breaking-change)) |
| WORK-3 | Dialogs from yoke 0.1 are refused with a message that says why, and are not listed. Their files stay where they are |
| WORK-4 | Git's rules apply exactly as before: what Git ignores is not searched, not replaced in, and not reachable for a model |

## 3. What is renamed

| Where | Today | Then |
|---|---|---|
| Commands | Find in Project, Replace in Project, Stop Project Search, Close Project Search Results | Find in Workspace, and so on |
| | Show or Hide Project Tree, Project Tree: … | Show or Hide Workspace Tree, Workspace Tree: … |
| Names of commands for keys | `find-in-project`, `replace-in-project` | `find-in-workspace`, `replace-in-workspace` |
| Messages | `no project: open a folder with …` | `no workspace: open a folder with …` |
| Toolbox, also in `--boxes` | `project` | `workspace` |
| `llm.toml` | `[[toolboxes.projects]]`, `[[prompt.projects]]` | `[[toolboxes.workspaces]]`, `[[prompt.workspaces]]` |
| For the model | "the user's project", "Relative to the project folder" | "the user's workspace", "Relative to the workspace folder" |
| Code | `yoke-project`, `tools::Project`, `llm/projects.rs`, `app/project.rs` | `yoke-workspace`, `tools::Workspace`, `llm/workspaces.rs`, `app/workspace.rs` |

**Not renamed**

- The names of the tools. None of them contains the word.
- The IDs of requirements, such as PROJ-1. Tests and checks refer to them.
- The documents in the archive, which say how things were.
- *Project* where it means something else, such as another person's project.

**Two other uses of the word**

- Cargo calls the crates of this repository a workspace. That is only in the build files and the README, where it is clear.
- The [assembler specification](../spec-llm-assembler-tools.md) calls the folder that its service builds in a workspace. That is not the user's folder, so there it becomes *build folder* throughout, a name that it uses already.

## 4. A breaking change

Old names are **not** read any more. The owner decided this on 30 December 2026. It keeps the code free of two names for one thing.

**The version becomes 0.2.0.** Before 1.0, a change that breaks something raises the second number.

What matters is that nothing old is half understood:

- **Settings.** An old name is an unknown name, and gets the error for that, such as `there is no toolbox "project"`. yoke does not rewrite the user's file.
- **Dialogs** get version 3. Those of version 1 and 2 are refused with `this dialog is from yoke 0.1, and only that can open it`, and are not listed. Without the new version they would open, but without their tools for files, and without a word. The files stay where they are.
- An older yoke says that a new dialog is from a newer one.

The README has a table of what to change.

## 5. Tests

- The tests of today pass with only the names in them changed
- An old name in the settings, and a dialog of version 2
- The tests for ignored files pass unchanged but for names, in search, replace and each tool
- No text on the screen, in a tool or in a template contains "project". A test checks the commands, the tools and the templates
- With both servers: one question each that needs a file read, to see that the new descriptions work

## 6. Order of work

One pull request for the code and the documents. The release is another, as always.

This comes before [`create_file`](spec-llm-create-file.md), which uses the new names.

## 7. Decisions

| | Question | Recommended |
|---|---|---|
| 1 | *Workspace* in place of *project*? | **Yes.** Proposed by the owner on 30 December 2026 |
| 2 | Go on reading the old names? | **No.** Decided by the owner on 30 December 2026: a breaking change, with the version to match |
| 3 | Rename the crate too? | **Yes.** Two words for one thing would confuse whoever reads the code |
| 4 | Keep what yoke does with Git? | **Yes.** Decided by the owner on 30 December 2026 |
| 5 | Workspace Tree, or File Tree? | **Workspace Tree.** It is the smaller change |
