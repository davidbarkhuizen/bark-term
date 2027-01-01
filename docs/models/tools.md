# Tools of a model

**Tools** let the model list, read and search the files of the open workspace, and look at the clock. They are off until you turn them on, with **Change LLM Tools** for one dialog or in the settings:

| | |
|---|---|
| `off` | The model sees only what you send |
| `ask` | yoke shows what the model's tools found, and sends it if you agree: `s` sends, `a` sends and stops asking in this dialog, `r` refuses. `Esc` closes the question, so that you can look at the results first; `Enter` in the box asks again |
| `on` | What they find is sent at once |

Each call is a row that shows, when you open it, exactly what the model got. Tools do not reach files that Git ignores, files outside the workspace, or yoke's own settings and dialogs. In a folder without Git nothing is ignored, and yoke says so. They do not know which files are secret: one that Git tracks can be sent. A question ends after 20 steps, or as many as `max-steps` in the settings says: press `Enter` in the empty box to go on, or send another message. In a step, the model uses one or more tools. It is told when 5 steps are left, so that it can finish or stop at a good place. In a dialog that used tools, a web link shows its address and asks before it opens.

## Changing files

**Allow or Stop LLM Edits** lets the model also propose to change, create, replace, move and delete files, if tools are on. It does so for one dialog, and is off at first. You see each change in full, and nothing happens until you agree: `c` makes and saves everything of the step, `r` refuses it, and `Esc` lets you look first. To agree in advance, there is [yolo mode](approval.md#yolo-mode).

- **Changes** are made in tabs, and **saved at once**. `Ctrl+Z` in the tab takes them back, one step for each file, and you then save it again. A file with unsaved text of yours is changed but not saved, and the question says so.
- **A new file** is written with the folders that it needs, and opens in front. `Ctrl+Z` does not delete it. The model cannot create a file where one exists.
- **The whole text of a file** can be replaced only if the model has read all of it in that dialog. You see every line that goes or comes.
- **Deleting** moves a file to the trash of your desktop, where you can get it back; `Ctrl+Z` does not. You see all of its text first. Its tab closes. If the trash cannot be used, the file stays.
- **Adding a file to another** puts all of its text at the end. To merge files, the model also deletes the old ones, in the same step.
- **Moving** a file, or giving it another name, never replaces another one. Its tab goes along. Folders can be neither moved nor deleted.
- A file with unsaved text of yours is neither moved nor deleted, and nothing is deleted in the same step as a change that would stay unsaved.

If one file cannot be written, nothing of that step is made. yoke keeps no earlier versions of your files, so **a Git repository is recommended as the workspace**, with your work committed.

If you stop a reply after a change was made, `Enter` in the empty box goes on best. If you ask the same question again instead, a small model may propose the same change once more: refuse it, or a line may be there twice. The path in a row opens the file at the change. Look closely at files that are run later, such as build scripts: a file that the model has read can mislead it. Files that tools cannot reach cannot be changed, and neither can `.gitignore`, which says what the model may see. A new file cannot be put where Git ignores it or outside the workspace. Look at the path of a new file too, as some programs run what is merely there, such as `build.rs` or `conftest.py`. No program can be run.
