# Hiding `.git` in the workspace tree, and a warning for repositories

Agreed on 1 January 2027, and built. "Today" means `main` at `1c761b0`. Paths are below `crates/`. **[T]** was tried with yoke 0.8.0 on made-up repositories. **[C]** was read in the code. **[A]** is assumed.

## 1. Summary

The tree leaves out everything called `.git`, and a command shows it again. The questions before deleting and moving say when the folder holds a Git repository. The first makes the second necessary: a folder that holds only `.git` will look empty.

Decided by the owner: hide by name, folder or file, at any depth, and nothing else; hidden by default; a command without a key; look for `.git` directly in the folder only; release as 0.9.0.

## 2. Requirements

| ID | Requirement |
|---|---|
| TREE-12 | The tree leaves out every file and folder called `.git`. **Workspace Tree: Show or Hide .git** changes that. No key by default |
| TREE-13 | The questions before deleting and moving say when the folder has a `.git` directly in it, or when yoke cannot tell. The Move command asks too in these cases |
| CONF-10 | The setting `show-git` says whether the tree shows `.git`. It is `false` by default |

## 3. Setting and command

| | | Why |
|---|---|---|
| Setting | `show-git = false` | Short, and true or false like `soft-wrap` |
| Command in `keys.toml` | `toggle-git` | Like `toggle-wrap` and `toggle-tree` |
| Title in the palette | Workspace Tree: Show or Hide .git | Found with the other tree commands, and worded like **Show or Hide Workspace Tree** |
| Messages | `.git is now shown in the workspace tree`, `.git is now hidden in the workspace tree` | They say where, as search leaves it out in any case |

- **In the file that yoke creates,** the setting comes last, with the comment `# Show .git, where Git keeps its data, in the workspace tree.`
- **The command works like Turn Soft Wrap On or Off:** it applies at once, and writes with `change_setting` (`yoke/src/app.rs:2046`) [C]. It works without a workspace and with the tree hidden, as the setting is for all workspaces. If it cannot be written, the choice stays in use and the message says so, as today.
- **Other running yokes** of 0.9.0 follow the file at once (CONF-9), and their trees change too. They say `settings applied from the file`, as today.
- **Three ways lead to a change:** the command, the file changed by another program (`follow_file`), and the file saved in a tab (`apply_config`, `app.rs:1387`). The last does not go through `follow_file` [C]. The tree must change in all three.
- **An older yoke refuses the whole file** once `show-git` is in it [T]:
  - One that is running says `settings file not applied: there is no setting "show-git"`. It keeps the settings that it has, but can no longer write any.
  - One that starts says `default settings used: …`. So the theme and all else are the defaults too.
  - This is so for every new setting, and does not change here. An existing file gets the line only when the command is used. The release notes say: restart every yoke first.

## 4. What the tree shows

The rule is for the name of a row, exactly `.git`. It is the same as in search (`yoke-workspace/src/search.rs:95`) [C].

| Case | Result |
|---|---|
| Folder, file, link, broken link, at any depth | Hidden |
| `.gitignore`, `.github`, `bare.git`, other hidden or ignored files | Shown, as today |
| `.GIT` | Shown. On Linux it is another name. On a disk that ignores case, Git may use it; the questions then find it, as they ask the disk for `.git` [A] |
| `.git`, or a folder in it, opened as the workspace | Shows its contents, as today [T]. The workspace folder is not a row, and the user asked for it |
| The workspace folder is a repository | Its `.git` is hidden. The tree cannot delete, move or rename the workspace folder itself [C], so no question is needed |
| A folder or workspace that holds only `.git` | Looks like an empty one. A mark or message would be noise; the question before deleting is what protects |

**How the user learns of it:** from the palette, the comment in the settings file, the guide, the release notes, the questions of section 5 and the messages of section 6. There is no row, count or mark in the tree: it would cost as much room as `.git` does.

**When `.git` becomes hidden:**
- What is open in it is closed, and its folders are no longer watched. Otherwise each commit would make yoke list them again. When `.git` is shown again, it is closed.
- If the cursor was on `.git` or in it, it goes to the folder that holds `.git`. In the workspace folder it goes to the first row. If a closed folder hides the one that holds `.git`, it goes to that closed one. Otherwise it stays on its item.
- **An open tab of a file in `.git` stays,** with its text, saving and watching. Tabs do not depend on the tree [C].
- If the tree was scrolled further than it is now long, it scrolls back, so that its last rows are in sight.
- A drag that began there ends, as it does for a row that is gone (`rebuild`) [C]. For one from elsewhere, the folder under the pointer is worked out again. A menu that is open for something in `.git` says that `.git` is hidden, and does nothing. A question that is open stays, as it names its path.
- **Refreshing** changes nothing: the listing still has `.git`, and only the rows leave it out. So the command needs no disk.

## 5. Questions

| Directly in the folder | Phrase |
|---|---|
| `.git` is a folder | `, with its Git repository and history,` |
| `.git` is a file or a link (submodule, worktree) | `, a checkout of a Git repository,` |
| yoke may not look | `, which cannot be checked for a Git repository,` |
| No `.git`, or the item is a file or a link | None. The question is as today |

The phrase comes straight after the name of the folder:

| Action | Question, for a folder `app` with a repository |
|---|---|
| Delete | `Move the folder ~/code/app, with its Git repository and history, to the trash?` |
| Delete, without a trash | `The trash cannot be used: …. Delete ~/code/app, with its Git repository and history, forever?` |
| Drag | `Move app, with its Git repository and history, to src?` |
| Move command | The same as for a drag, once the folder is typed |

The keys and answers stay: `[m] Move to trash`, `[f] Delete forever`, `[m] Move`, `[Esc] Cancel`. A question that does not fit in one row takes more, as today [C].

- **Why "a checkout" for a file.** The history is elsewhere, so the question must not say that it goes along.
- **Why the third phrase.** A folder without the right to enter it (mode 600) can still be moved to the trash [T]. Without the phrase, the question would look like an all-clear. Only "not found" and "not a folder" count as no `.git`.
- **Why nothing for a link.** Deleting or moving a link leaves the folder that it leads to where it is [C].
- **The Move command asks only if there is a phrase.** Today it asks nothing: it moved a repository at once, and a worktree of it then failed with "not a git repository" [T]. For all else the typed folder is clear enough. The phrase does not go in the label, as that would leave little room for the path. Reasons why something cannot move come before the question, but for a name that is taken there: only the disk knows that, and says so after the answer, as for a drag.
- **Renaming asks nothing, as today.** The folder stays where it is, nothing is lost, and the old name can be typed again. It can break worktrees, as a move can, but the owner asked for deleting and moving.

**The look** is made anew for each question, on the interface thread. It reads no folder: it asks about the item and the `.git` in it, and nothing further.
- *Why not remember it from the listing:* yoke does not watch a closed folder, so a later `git init` in it would be missed.
- *Why not on the disk thread:* the architecture says that the interface never waits for the disk. But these actions already ask the disk there, for the real paths (`real`, `check_move`) [C]. A question that comes later needs a request, an answer and rules for what is pressed meanwhile. That is too much for one look. On a disk that does not answer, yoke would wait, as it can today.

## 6. Creating and renaming to `.git` while it is hidden

Both stay possible. A move keeps the name, so it cannot make a new `.git`. Moving something *into* `.git` by typing the path works as today, and says `moved a to .git/hooks`.

| Event | Message |
|---|---|
| A file or folder `.git` was created, or something was renamed to it | `.git is hidden: to see it, use Workspace Tree: Show or Hide .git` |
| Renaming, and there is one | `app/.git already exists, but is hidden` |
| Creating, and there is one | `~/code/app/.git: File exists (os error 17), but is hidden` |

- Without the added words, the last two would speak of something that the user cannot see. The first part is as today [C; creating T].
- A new file `.git` opens in its tab, as today. After renaming an open folder, section 4 holds for the cursor, and for closing and watching.
- yoke remembers a new item until it is listed, to choose it then (`wanted`). It must not do so for a hidden one: the cursor would jump to it much later, when `.git` is shown.

## 7. What does not change

- **Search, replace and the tools of models.** They do not use the tree's rows, and leave `.git` out already, whatever `show-git` says [C]. PROJ-4, WORK-4 and LAST-3 stay as they are.
- **The questions for models,** which move and delete files only [C], and **the open-file prompt,** which still opens `.git/config`.

## 8. Changes to the code

About 100 lines without tests [A]. No new dependency, and no change in `yoke-workspace`.

| Where | Change |
|---|---|
| `yoke/src/config.rs` | `show_git`, in all places that `soft_wrap` has |
| `yoke/src/command.rs`, `app.rs`, `app/settings.rs` | The command. The tree follows in `apply_config` and `follow_file` |
| `yoke/src/app/tree.rs` | `add_rows` leaves the rows out. Hiding closes what is open below, moves the cursor, and watches anew. `renamed` and `wanted` as in section 6. One function for the phrase, used by all four questions, and one for the question that a drag and the Move command share |

## 9. Tests

| Proves | With |
|---|---|
| Only `.git` is hidden | A folder, a file and a link, at the top and nested; `.gitignore`, `.github`, `bare.git` and `.GIT` are there; `.git` as the workspace shows its contents; a refresh changes nothing |
| The command works and is kept | Both ways, in the file, with no workspace, and with the tree hidden. The file has nothing else changed |
| The tree follows the setting | Changed by another yoke, and saved in a tab |
| Hiding cleans up | Open folders in `.git` are no longer watched, and are closed when shown again. The cursor: on `.git`, in it, nested, and elsewhere. An open tab of `.git/config` stays and can be saved |
| Deleting says what is lost | Each row of the first table of section 5, a link to a repository, a plain folder and a file with today's exact words; the same for deleting forever. `.git` hidden and shown |
| Moving says it too | By drag and by command. The command moves a plain folder without a question. `Esc` moves nothing. A move that cannot be done says why, and does not ask |
| The name `.git` can be used | Creating a file and a folder, renaming an open folder to it, and all three when it exists. Nothing in it is watched. Showing `.git` later does not move the cursor |
| Search and tools do not change | The present tests, and one search with `show-git = true` |

The test for a folder that yoke may not enter fails as root, who may enter all.

**By hand, as check 22:** *Open a repository that has another one in a folder. No `.git` is in the tree. Press `Delete` on that folder: the question names its repository. Press `Esc`. Move it with **Workspace Tree: Move**: yoke asks. Show `.git` from the palette: it appears, also in a second yoke. Quit and start again: it is still there.*

## 10. Changes to the documents

| Document | Change |
|---|---|
| `docs/spec.md` | The three requirements. "The tree shows all files, including hidden and ignored ones" becomes: "The tree shows all files, including hidden and ignored ones, but `.git` only if the user wants it (TREE-12)." |
| `docs/guide/workspaces.md` | New: "The tree leaves out `.git`, where Git keeps its data. **Workspace Tree: Show or Hide .git** changes that. Before a folder with a Git repository directly in it is deleted or moved, yoke says so. It does not look further down." |
| `docs/guide/settings.md` | The setting in the list of all settings, and the command in the list of those that change the file |
| `docs/checks.md` | Rows for TREE-12, TREE-13 and CONF-10, and check 22 |
| `docs/releases.md` | 0.9.0: "Hides `.git` in the workspace tree, and says when a folder that you delete or move holds a Git repository. Restart every running yoke: older ones refuse the new setting" |
| `docs/archive/` | This document, once it is built, and its row in the README there |

## 11. Left out

| What | Why |
|---|---|
| Other hidden or ignored files | Decided. `.github`, `.gitignore` and `.env` are worth seeing |
| Repositories further down, and bare ones such as `bare.git` | Decided: only a direct look. A walk can be slow. The guide says so |
| A question of its own for `.git` itself | It must be shown first, and its name is in the question |
| Refusing to delete, or repairing worktrees and submodules | yoke has no Git integration, and the user may mean it |

There are no open decisions for the owner.
