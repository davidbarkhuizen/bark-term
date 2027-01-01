# Workspaces

A workspace is a folder that you open, with everything in it. It needs no file of its own, and no Git. If it is in a Git repository, search and the tools for models leave out what Git ignores.

In the tree, `Enter` opens a file or folder and `Delete` moves it to the trash. Drag a file or folder to another folder to move it; yoke asks first, as a move cannot be undone. Right-click for a menu to create, rename, move or delete, or to copy the path, either in full or from the workspace folder on. The same actions are in the palette, under **Workspace Tree**.

The tree leaves out `.git`, where Git keeps its data. **Workspace Tree: Show or Hide .git** changes that. Before a folder with a Git repository directly in it is deleted or moved, yoke says so. It does not look further down.

Drag the line on the right of the tree to make it wider or narrower; it gets thicker where you can. **Workspace Tree: Usual Width** in the palette puts it back. If less than 80 columns are left, the preview is no longer beside the text until you make the tree narrower.

Workspace search covers the files that Git would track, and uses the unsaved text of open files. When replacing, every change is shown first; `Space` leaves out a match or a file. Files that are open are changed but not saved, so you can undo. Other files are saved at once and cannot be undone.
