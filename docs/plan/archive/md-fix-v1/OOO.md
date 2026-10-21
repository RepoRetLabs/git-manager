---
title: "md-fix-v1 — order of operations"
description: "Archived map of md-fix-v1. The live board no longer points here."
version: "1.0.3"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/workboard.md
  - ../markdown-enhance-v2/OOO.md
last_updated: "2026-10-21"
---

# md-fix-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)

No phase is `active`.

| ID | Status | What is wrong | Where |
|----|--------|---------------|--------|
| `drop-at-pointer` | `done` | A file dropped on the markdown editor inserts at the last caret, not under the pointer | `bind_markdown_link_drop` drops the x and y. `insert_dropped_link` writes at the buffer cursor |
| `yaml-fold-gap` | `done` | Showing YAML again after it was hidden leaves a large empty gap before the closing `---` | The body is hidden with `set_visible`. The YAML text view and the rules still reserve space |
| `spell-menu` | `done` | Misspellings are underlined. Right-click has no suggestion list | `src/spell/bind.rs` paints `gm-spell-miss` and does not add a menu. Debian's usual list comes from the system dictionary |
| `menu-marks` | `done` | Selecting text still shows Italic and Bold on the right-click menu | `bind_insert_menu` keeps those two rows. Lists and the table are already gone |
| `helper-center` | `done` | The helper is not centered, it overlaps Undo and Redo, it does not move extras into the overflow menu, and opening the Markdown Map does not find the new center | The group is packed just left of the mode cluster. `fit` measures the header once and does not reserve Undo, Redo, or the map width |
| `link-helper` | `done` | Link inserts a heading from the caret. The button should open a dropdown | Blank is `[link](path)`. Insert or Ctrl+Enter writes the helper |
| `helper-editor-center` | `done` | In Split the helper centers on the Preview plus Editor width | The center slot is the whole header. The Editor column is the width that counts |
| `picture-menu` | `done` | Picture opens the chooser immediately. A dropped picture becomes a link, and a `../` target does not resolve | Blank is `![image](path)`. A Files picture inserts image syntax at the pointer |
| `print-match` | `done` | The printed page is a plain text walk, not the preview | Reflow in the preview's light colors. The on-screen preview stays |

## `drop-at-pointer`

The drop target is on the source view. `connect_drop` receives the pointer coordinates and discards them. The insert uses the caret from the last click. The fix places the caret at the drop point, then inserts. A drop in the top of the buffer lands at the top even when the caret was at the bottom.

## `yaml-fold-gap`

Hiding sets the front-matter body invisible. Showing it again leaves empty space above the closing rule. The source `---` block is still correct. The fix is layout only: the hidden body takes no height, and showing it packs the text between the two rules with no leftover gap.

## `spell-menu`

The checker and the error underline stay. A right-click on a marked word offers the suggestions the system dictionary returns, the same kind of list Debian shows, plus the choice to ignore that word in this buffer. A click replaces the word as one undo step. The Tools terminal stays unchecked.

## `menu-marks`

Italic and bold leave the right-click text menu. They stay on the header helper and on **Ctrl+I** and **Ctrl+B**.

## `helper-center`

The helper group is centered in the Editor header space that remains after the path and the buttons that must stay visible. Undo and Redo are in that reserved set, so the helper does not draw on top of them. Buttons that do not fit move under the vertical ellipsis, still gray when they cannot run. Opening or closing the Markdown Map changes the free width, and the group centers again in what is left.

## `helper-editor-center`

In Viewer + Editor the helper must be centered in the Editor column, not in the combined Preview plus Editor width. Editor-only mode still centers in that one column. Undo, Redo, and the overflow rule from `helper-center` stay.

## `link-helper`

The Link button does not insert a heading from the caret. It opens a dropdown.

| Row | Result |
|-----|--------|
| Insert Blank | A generic example link, one undo step |
| Link Helper | A panel at the caret, above it when that space is free and below it when the top edge is too close |

The panel has a handle on the left that moves the caret. Two fields use the placeholders `display text` and `hyperlink address`. A Markdown Map button opens a scrolling list of the headings in this file. Choosing a heading fills both fields, and the address is the `#slug`. A file-search button opens a chooser like Picture and fills the address with a repository-relative path. The display text stays as it is. A machine path is not written.

Insert Blank writes `[link](path)`. A selection already in the editor fills the display text. The address stays empty until a heading or a file is chosen. **Insert** or **Ctrl+Enter** writes the link as one undo step. Escape discards it and does not write.

## `picture-menu`

The Picture button opens a dropdown: Insert Blank, or Browse. Browse is the chooser that already exists. Insert Blank writes `![image](path)`. A compatible picture dragged from the Files tab inserts image markdown at the pointer, sourced the same way as a repository link. The same jail applies: no script, no event handler, no external reference, and no machine path.

A picture insert today can write a climb the preview does not resolve, for example `![Screenshot](../../docs/Screenshot.png)`. The written target has to be a path `resolve_md_image` opens.

## `print-match`

Ctrl+P still opens the system dialog. The page reflows the open file in the preview's light styling and colors. That work happens for the print job. The on-screen preview keeps the user's theme and does not switch.
