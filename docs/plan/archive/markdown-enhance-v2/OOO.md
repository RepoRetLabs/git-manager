---
title: "markdown-enhance-v2 — order of operations"
description: "Archived map for markdown-enhance-v2. The live status is docs/WORKBOARD.md."
version: "1.0.3"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../research/archive/markdown-enhancement/ENHANCEMENTS.md
  - ../../../../kit/rules/workboard.md
last_updated: "2026-10-20"
---

# Markdown enhance v2 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Decisions:** [ENHANCEMENTS.md](../../../research/archive/markdown-enhancement/ENHANCEMENTS.md)

---

## 1. Pending map

No phase is `active`. Done work stays on the board with its commit. This table is everything still pending, in order.

| ID | Group | Status | Exit |
|----|-------|--------|------|
| `md-print` | Print | `done` | **Ctrl+P** opens the system dialog and the page shows the open Markdown file. Print is a primary-menu item and is not on the helper |
| `md-helper` | Helper | `done` | The Editor header holds the group in the rules below. The caret bar is gone |
| `md-nest` | Lists | `done` | Tab on `- `, `- [ ]`, or `1. ` indents that marker by two spaces |
| `md-task` | Lists | `done` | A preview click flips `- [ ]` and `- [x]` in the source. One undo step |
| `md-heads` | Preview | `done` | Heading sizes are 2em, 1.5em, 1.25em, 1em, 0.875em, and 0.85em |
| `md-yaml` | Preview | `done` | Preferences sets the default. The preview can show or hide that file's front matter. The source stays |
| `md-spell` | Spell check | `done` | System spell check is explored from its own segment under `src/`, for every editable text |
| `files-release` | Files | `done` | A Files row is selected on release, and only when the gesture was not a drag |
| `duo-link` | Links | `done` | Last phase. Ctrl+click opens the link in the other of two files. A plain click stays in this half |

`md-bar` (`4f989fdb`), `md-picture` (`e3e06348`), `md-type` (`f35cfbea`), and `md-scroll` (`7dab18ae`) are done.

### `md-print`

The system dialog already opens. The page it would print is blank. The fix draws the open file through the items in `src/markdown/print.rs`. **Ctrl+P** stays. A Print row is added to the primary menu. The helper does not get a print button.

### `md-helper`

The group sits in the Editor header, just left of Viewer, Split, and Editor. It shows while that editor is on screen, including Split, and hides in Viewer. Two open files follow the focused editor.

Print, Markdown Map, Nest, and Demote are not in the group. Bullet, numbered, task, and table leave the right-click menu. Italic and bold stay on that menu.

Every remaining button stays visible. A button that cannot run is grayed, including inside the overflow menu. The group grays when the file is not Markdown, the editor is read-only, or the caret is inside a fence. A narrow header keeps the left buttons and puts the rest under a vertical ellipsis. A grayed button still takes a slot.

| Button | No selection | Selection |
|--------|--------------|-----------|
| Italic, Bold | Insert `*italic*` or `**bold**` at the caret | Toggle the span |
| Bullet, Numbered, Task | Insert one marker at the caret | Prefix each selected line. Numbers count `1.` `2.` `3.` |
| Table | Opens the 5×5 grid | Grayed |
| Picture | Chooses a picture | The selection is the alt text. The chooser still runs |
| Link | Heading link | Web address, repository path, or heading link |

The grid highlights from the top-left cell to the pointer and does not grow past 5 by 5. A click inserts that many columns and rows. The first row is the header, then the separator, then the other rows. A 3×2 is three columns, a header, and one body row. One undo step. Escape or a click outside closes the grid. The table button is also gray inside a fence and while the caret is already on a table row. If the button sits in the overflow menu, the grid opens from that item.

## 2. Where the logic sits

| Phase | Pure edit or formula | Widgets stay here |
|-------|----------------------|-------------------|
| `md-bar` | Existing `src/markdown` marks, lists, and links | Files source view |
| `md-picture` | Image markdown text beside the existing image jail | Format bar |
| `md-type`, `md-scroll` | New module under `src/markdown`, moved from `src/worktree/scroll_sync.rs` | `editor_scroll.rs`, `preview_scroll.rs` |
| `md-print` | `src/markdown/print.rs` | `src/worktree/md_print.rs` and the primary menu |
| `md-helper` | Marks, lists, links, and the image string already in `src/markdown` | Editor header. The caret bar goes away |
| `md-nest` | `src/markdown/lists.rs` | Files source view. The Tools terminal still receives Tab |
| `md-task` | New module under `src/markdown` | Preview click in `md_preview.rs` |
| `md-heads` | Catalog sizes | Preview stylesheet `repo-md-h1` through `repo-md-h6` |
| `md-yaml` | `split_yaml_front_matter` already in `src/markdown/syntax.rs` | Preferences Display, and the preview block |
| `md-spell` | Own segment under `src/`, not inside `src/markdown` | Every editable text |
| `files-release` | `tree_pointer_selects` already names `Release` and ignores it | `src/app/window/files_tree.rs` |
| `duo-link` | Link target rules already in `src/markdown/links.rs` | The other of two open files. A plain click stays in this half |

## 3. `md-bar` brief

### Current state

A right-click on a markdown path adds rows to the text menu. No selection and a caret outside a fence shows bullet, numbered, task, and table. A selection shows italic and bold. Compare views are untouched. A click with no selection moves the caret first. Each row calls the existing command. One undo step.

### Issue

Those actions sit inside the text menu. The follow-on is a short bar at the caret, above it when the space is free and below it when the top edge is too close.

### Fix

The bar uses the Command icons in the research icon map, except the picture button, which is `md-picture`. Each button calls the command that already exists.

### Allow

- The Files source view menu and a new bar widget beside it
- Calls into `src/markdown` marks, lists, links, and inserts
- `CLI-GUIDE.md` and `CHANGELOG.md` when the bar ships

### Deny

- A second implementation of italic, bold, lists, the table, the link, print, or the Markdown Map
- Picture insert, SVG, scroll, print drawing, Tab nest, task clicks, heading CSS, YAML, spell check, and the Files tree
- GTK, VTE, or git2 inside `src/markdown/`
- Compare views

### Exit

- Right-click in the Files markdown editor opens the bar at the caret
- Italic, bold, bullet, numbered, task, table, link, print, Markdown Map, nest, and demote call the commands already in the app
- Compare views do not grow the bar
- One undo step
- `cargo fmt --check`, kit clippy, and `cargo test` for this change

## 4. Still open on later phases

The text-menu section may stay beside the bar. Which buttons ship on the first bar, and how a fence or a selection enables each one, can be settled in `md-bar` without pulling later phases forward. The menu today shows inserts only with no selection and outside a fence, and shows italic and bold only when text is selected.
