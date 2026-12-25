---
title: "Zip one selected path"
description: "Working text for Compress on one file or folder, with a name prompt and a background zip."
version: "1.4.1"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../../ARCHITECTURE.md
  - path: ./p3-reveal.md
last_updated: "2026-12-25"
---

# Zip one selected path

Working text for Compress on one file or one folder. The zip is written beside that item while the rest of the app stays usable.

## Do

**Compress** sits directly under **New folder** in that same section, on the file menu and the folder menu. A many-row selection and empty space do not show it. It has no shortcut.

The command asks for the output name before any file is reserved. The prompt is the same for a file and a folder. The entry starts as `<basename>.zip`, with the characters before `.zip` selected. Cancel, Escape, and closing the prompt do nothing. A bad name stays on the prompt: empty, a path, `.`, `..`, `.git`, `.git-mgr`, the source name itself, a name that already exists, or a destination inside the source folder. A missing `.zip` suffix is added. `Readme.ZIP` keeps that spelling. The zip is one name in the parent of the selection.

A symlink that leaves the worktree does not open the prompt. The toast is "That link points outside this repository." The selected `.git` path does not open the prompt. The toast is "That folder is not compressed."

Only one zip runs at a time. A second **Compress** toasts "A zip is already being written." and does not open the prompt.

The accepted name is reserved at once as an empty file, so the row appears in its normal sort place. The archive is written to a hidden sibling (`*.gm-partial`) and takes the reserved name only when the zip is complete. The partial is not a tree row. The work stays off the GTK thread. The tree, other files, and the editor stay usable. There is no modal progress window.

The placeholder is a file row. Its name uses the insensitive color, including while the row is selected. It does not use the gitignore dim. A thin accent bar runs along the bottom of that row. The bar pulses while the size is still being counted, then fills from left to right by uncompressed bytes read. A known fraction does not go back to a pulse. The placeholder can be selected. It cannot be renamed, deleted, opened, or compressed. Its menu keeps **New file** and **New folder**. Double-click and Enter do not open it. Other rows keep their menus.

Selecting the placeholder shows one status page. The zipper icon is `package-x-generic-symbolic`, dimmed like the repository report. The zip name is the only title. There is no description, second progress bar, file list, path, speed, or method. Under the title, two centered bands use the same caption-over-value figures as Repository data. The first band is Status ("Scanning…" then "Compressing…"), Remaining, and Source (the selected item's name, with a trailing slash when that item is a folder). The second band is Read ("{read} of {total}", or "Scanning…" until the total is known), Written ("{zip so far} of {read so far}"), and Ratio ("{N}%", "Under 1%", or "—"). Remaining stays "Estimating…" until one second of writing has a fraction, then "Less than a second", "About N seconds", "About N minutes", or "About N hours". Sizes use the Properties byte format. **Cancel** is the only button. It sits at the bottom of the preview, in the same place as Repository search, so the icon, title, and figures stay centered with that report. A later refresh updates those values in place. Closing the preview does not cancel. Selecting another row shows that row. Coming back rebuilds the page. **Cancel** stops the worker, deletes the partial and the reserved name, and toasts "Compression canceled."

A git status refresh while the zip is selected keeps that row selected and leaves the card up. It does not open the reserved file. Partial-file writes do not refresh the tree.

A folder zip stores that folder name and the jailed descendants. A file zip stores that file. `.git` is skipped. A symlink is not followed. A symlink that stays inside the worktree is stored as a link. A symlink that leaves is omitted. Ignored files under the selection are included. This does not call the library archive writer.

Failure deletes the partial and the reserved name, drops the row, and toasts "Could not compress: {reason}." The partial must not remain as a finished zip. If a partial file cannot be deleted, the toast says it is still there. Success keeps the same row, clears the bar and the job color, and does not toast. The row is rebuilt when the job ends, even if that path was already in the list, so the accent line does not stay. The preview stays on the same zipper page. Status becomes **Files** (how many files are stored) and Remaining becomes **Saved** (how much smaller the zip is than those files). Source stays, and names the folder or file stored in the zip. A folder name ends with `/`. The second band becomes **Uncompressed**, **Compressed** (the zip on disk), and **Ratio** ("{N}%", "Under 1%", or "—"). **Extract** replaces **Cancel** and stays at the bottom of the preview. The sizes are read off the GTK thread. A zip that cannot be read shows "—" in each value. Other binary files keep the binary page. Closing the repository or opening another one stops the worker and deletes the partial with no toast.

A finished file whose name ends in `.zip` shows **Extract** in the **Compress** slot, under **New folder** in that same section. Folders, other files, many-row selections, and empty space keep the current verbs and do not show Extract. The context menu still has **Open** for the system handler.

**Extract** makes a folder beside the zip. The folder name is the zip name without `.zip`. If that name is already taken, the folder is `<name>-1`, then `<name>-2`, using the first free name. `.git` and `.git-mgr` are not used. The write stays off the GTK thread. Compress and Extract share one job. A second request toasts "A zip is already being written."

The zip preview keeps `package-x-generic-symbolic`. Its button says **Extract** and runs that same action. Other binary files keep **Open** and `folder-documents-symbolic`. An archive path that would leave the new folder is refused. If extraction does not finish, the new folder is removed. A folder that cannot be removed is named in the toast.

## Done when

- Compress is under New folder, in that section, on a file and on a folder.
- Many-row and empty space do not show Compress.
- The name prompt appears for a file and for a folder, and a bad name does not start the job.
- An existing destination is left untouched.
- A path that would leave the worktree is refused, and `.git` is not stored.
- The placeholder row is gray, with a bar that advances from left to right, while the rest of the app stays usable.
- Selecting that row shows the two figure bands (Status, Remaining, Source, then Read, Written, Ratio) and Cancel.
- Cancel and failure remove the partial. Success leaves `<name>.zip` beside the item.
- After success, the accent line and the gray name are gone, and the preview shows Files, Saved, Source, then Uncompressed, Compressed, Ratio, and Extract.
- A `.zip` file menu shows Extract under New folder, and its preview button says Extract.
- Extract creates `<name>` beside the zip, or `<name>-N` when that name is taken.
- The checks named on the workboard pass for this edit.
