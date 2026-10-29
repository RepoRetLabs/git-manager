---
title: "Markdown enhancement follow-ons"
description: "Decision record for markdown-enhance-v2. Live phase status is docs/WORKBOARD.md."
version: "0.5.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - README.md
  - PLAN.md
  - ../../../../data/icons/Adwaita/README.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-20"
---

# Markdown enhancement follow-ons

Decision record for `markdown-enhance-v2`. The execution map is [the archived annex](../../../plan/archive/markdown-enhance-v2/OOO.md). This file is not a second board and not a product contract.

**Version:** 0.5.0  
**Location:** `docs/research/archive/markdown-enhancement/ENHANCEMENTS.md`  
**Related:** [folder index](README.md) · [PLAN.md](PLAN.md) · [icons](../../../../data/icons/Adwaita/README.md) · [live workboard](../../../WORKBOARD.md)

The shipped program is archived at [markdown-enhance-v1](../../../plan/archive/markdown-enhance-v1/). Icons are in [data/icons/Adwaita/](../../../../data/icons/Adwaita/README.md).

## What the editor does today

A right-click in the Files source view, on a markdown path, adds a section to the text menu. Compare views stay untouched.

| Selection | Rows |
|-----------|------|
| None, and the caret is outside a fence | Bullet list, Numbered list, Task list, Table |
| Some text selected | Italic, Bold |

A click with no selection moves the caret to the pointer first. Each row calls the same command as the matching chord or insert. One undo step.

These command icons have no row on that menu. Link insert is the Markdown Map and a Files drop. Nest and demote are Tab and Enter. Print is **Ctrl+P**. The map is **Ctrl+M**.

## Format bar

### 1. Dynamic format bar

**Phase:** `md-bar` (`done`).

Right-click in the Files markdown editor opens a short bar at the caret, in the same spirit as the Microsoft Office mini toolbar. The bar prefers the space just above the caret. When that space is too small, it sits just below. It tracks that click.

The bar is how a person reaches the insert and format actions without hunting the text menu. Buttons use the icons in [data/icons/Adwaita/](../../../../data/icons/Adwaita/README.md). Each button calls one command. There is no second implementation. One undo step stays the rule. Compare views stay untouched.

| Button | Icon | Command |
|--------|------|---------|
| Italic | `format-text-italic-symbolic.svg` | **Ctrl+I** |
| Bold | `format-text-bold-symbolic.svg` | **Ctrl+B** |
| Bullet list | `view-list-bullet-round-symbolic.svg` | Insert `- ` |
| Numbered list | `view-list-ordered-symbolic.svg` | Insert `1. ` |
| Task list | `view-list-checklist-symbolic.svg` | Insert `- [ ]` |
| Table | `view-grid-symbolic.svg` | Insert a two-column table |
| Picture | `insert-image-symbolic.svg` | Item 2 |
| Link | `insert-link-symbolic.svg` | In-file, repository, or web link |
| Print | `document-print-symbolic.svg` | **Ctrl+P** |
| Markdown Map | `sidebar-show-symbolic.svg` | **Ctrl+M** |
| Nest | `format-indent-more-symbolic.svg` | Tab inserts two spaces |
| Demote | `format-indent-less-symbolic.svg` | Enter on an empty marker drops one level |

Preview icons (strikethrough, note, tip, warning, code) stay off this bar. They have no editor command. Spare and unused icons stay off it too.

### Revision

The caret bar is replaced by a group in the Editor header, just left of Viewer, Split, and Editor. It shows for the markdown editor on screen, including Split, and hides in Viewer. Compare follows the focused editor. Print, Markdown Map, Nest, and Demote are not in the group. Print is a primary-menu item. **Ctrl+P** stays. Bullet, numbered, task, and table leave the right-click menu. Italic and bold stay on that menu.

Every remaining button stays visible. A button that cannot run is grayed, including inside the overflow menu. The whole group grays when the file is not markdown, the editor is read-only, or the caret is inside a fence.

| Button | With no selection | With a selection |
|--------|-------------------|------------------|
| Italic, Bold | Insert `*italic*` or `**bold**` at the caret | Toggle the span |
| Bullet, Numbered, Task | Insert one marker at the caret | Prefix each selected line. Numbers count `1.` `2.` `3.` |
| Table | Opens a 5×5 grid | Grayed |
| Picture | Chooses a picture | The selection is the alt text. The chooser still runs |
| Link | Heading link | Web address, repository path, or heading link |

A narrow header keeps the left buttons and puts the rest under a vertical ellipsis. Grayed buttons still take a slot.

The table grid highlights from the top-left cell to the pointer, the same gesture as Word and Outlook. The grid does not grow past 5 by 5. A click inserts that many columns and that many rows: the first row is the header, then the separator, then the remaining rows. A 3×2 is three columns, a header, and one body row. One undo step. Escape or a click outside closes the grid. The button is gray while text is selected, inside a fence, or while the caret is already on a table row.

### 2. Picture insert

**Phase:** `md-picture` (`done`).

The format bar inserts a picture or a photo into the markdown file. The button is `insert-image-symbolic.svg`. Stage 3 left images out of the caret inserts. This item adds them.

An SVG is included when the preview jail already accepts that file. The jail refuses an SVG with a script, an event handler, or an external reference. A refused SVG is not inserted as a picture.

The insert is one undo step and uses the same image path rules the preview already uses.

## Scroll

### 3. Typing keeps both panes on the caret

**Phase:** `md-type` (`done`).

While typing, the split pair should stay on the line being typed so both panes can show it. Two anchors fight. For 200ms after an edit, the editor drives from the caret. After that window, it drives from the heading span. The paired view jumps between those results.

While a person is typing, both panes follow the caret. Heading sync runs again once typing has stopped. The formula for that choice belongs with the scroll module in item 4.

### 4. Scroll sync in `src/markdown`

**Phase:** `md-scroll` (`done`).

Move the split-view scroll formula into `src/markdown` as its own module. The formula is already free of GTK. It lives in `src/worktree/scroll_sync.rs` and interpolates between heading lines. `src/worktree/editor_scroll.rs` and `src/worktree/preview_scroll.rs` apply that result to the scroll bars. Those two files stay the wiring. The move keeps the heading anchors, end magnets, and ratio fallback, and it includes the typing rule in item 3. The preference key `scroll-sync` stays forced on.

## Print

### 5. Print

**Phase:** `md-print` (`done`).

**Ctrl+P** already opens the operating-system print dialog. `src/markdown/print.rs` builds the page items. `src/worktree/md_print.rs` draws them. This item is the improvement pass on that path. What still looks wrong is not named yet.

## Lists

### 6. Tab nests a list item

**Phase:** `md-nest` (`open`).

On a bullet, a task, or a numbered item, Tab nests that item by two spaces. The marker moves with the line:

| Before | After Tab |
|--------|-----------|
| `- text` | `  - text` |
| `- [ ] text` | `  - [ ] text` |
| `1. text` | `  1. text` |

Today Tab inserts two spaces at the caret, including in the middle of a line. Enter already continues a list and drops one level when the item is empty. The nest edit belongs in `src/markdown/lists.rs`, which already owns those list edits. The Tools terminal still receives Tab.

### 7. Interactive task list

**Phase:** `md-task` (`open`).

A click on a task in the markdown preview toggles that item and writes the source, so the mark survives reload. `- [ ]` becomes `- [x]`, and `- [x]` becomes `- [ ]`. The preview today draws a check that does not take a click.

The edit has its own module under `src/markdown`. That module owns finding the task marker and producing the replacement. The preview only receives the click and applies the edit to the buffer. One undo step. A click still does not run a hook.

## Preview

### 8. Heading scale

**Phase:** `md-heads` (`open`).

Preview heading sizes move to the scale in [markdown-syntax-parametric-research.md](../../../../plan/product-road/files-search-v1/markdown-syntax-parametric-research.md). Dark mode keeps these sizes. The stylesheet today is flatter, and heading 6 is much smaller than the catalog.

| Heading | Catalog | Preview today |
|---------|---------|---------------|
| 1 | 2em (32px) | 1.6em |
| 2 | 1.5em (24px) | 1.3em |
| 3 | 1.25em (20px) | 1.12em |
| 4 | 1em (16px) | 1em |
| 5 | 0.875em (14px) | 0.83em |
| 6 | 0.85em (13.6px) | 0.67em |

The catalog is the size source. The rules live in the preview stylesheet, beside the classes `repo-md-h1` through `repo-md-h6`.

### 9. Hide YAML front matter

**Phase:** `md-yaml` (`open`).

A closed `---` block at the start of a markdown file is front matter. The preview draws it between two rules. Hiding it is a view. The source block stays in the file.

Two controls:

| Control | Where | Effect |
|---------|--------|--------|
| Auto-hide YAML front matter | Preferences, opened from the main menu, in the Display group | Default for a markdown preview when it opens |
| Show or hide | On the front-matter block in the preview | That preview shows or hides the block |

`split_yaml_front_matter` in `src/markdown/syntax.rs` already tells the preview where the block is.

## Spell check

### 10. System spell check

**Phase:** `md-spell` (`open`).

Explore system spell check for every place text can be edited, not only markdown. The platform differences live in their own segment under `src/`, beside `src/markdown` rather than inside it. The editor, the preview, and the other text fields call that segment. Word lists come from the operating system.

## Files

### 11. Select a row on click release

**Phase:** `files-release` (`open`).

In the Files tree, selecting a row happens when the pointer button is released, and only when that gesture was not a drag. The button press is how a drag starts. A drag moves the rows that are already selected and does not select the row under the pointer.

Today a press selects immediately. `tree_pointer_selects` accepts `Press` only. `Release` is defined and unused. The row handler is `connect_pressed`. That press changes the selection before a drag of the previous rows can start.

## Links

### 12. Open a link in the other file

**Phase:** `duo-link` (`open`). Last phase.

Ctrl+click a link in one of two open files and open it in the other file. With one file open, Ctrl+click opens the second half. A plain click stays in this half. A heading link scrolls that half. A website still uses the security dialog and is not drawn in the other half. A folder still expands in the Files tab. A dirty other half uses the usual leave path.

## Next

A new item is registered on [docs/WORKBOARD.md](../../../WORKBOARD.md) in the group it changes. This file then records the decision.
