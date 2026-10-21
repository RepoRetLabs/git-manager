---
title: "markdown-enhance-v2 — order of operations"
description: "Pending map for markdown-enhance-v2. The live status is docs/WORKBOARD.md."
version: "1.0.1"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../research/markdown-enhancement/ENHANCEMENTS.md
  - ../../../kit/rules/workboard.md
last_updated: "2026-10-20"
---

# Markdown enhance v2 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Decisions:** [ENHANCEMENTS.md](../../research/markdown-enhancement/ENHANCEMENTS.md)

---

## 1. Pending map

One active phase. `md-print` waits on a named improvement. The rest are not started. Order is the group order from the decision record.

| ID | Group | Status | Exit |
|----|-------|--------|------|
| `md-bar` | Format bar | `done` | Right-click opens a bar at the caret. Buttons call the commands that already exist |
| `md-picture` | Format bar | `done` | The bar inserts a picture. An SVG is inserted only when the preview jail accepts it |
| `md-type` | Scroll | `done` | While typing, both panes stay on the caret. Heading sync resumes after typing stops |
| `md-scroll` | Scroll | `active` | The GTK-free formula lives in `src/markdown`. Scroll bars stay in the worktree |
| `md-print` | Print | `blocked` | **Ctrl+P** already opens the system dialog. The improvement is not named |
| `md-nest` | Lists | `open` | Tab on `- `, `- [ ]`, or `1. ` indents that marker by two spaces |
| `md-task` | Lists | `open` | A preview click flips `- [ ]` and `- [x]` in the source. One undo step |
| `md-heads` | Preview | `open` | Heading sizes are 2em, 1.5em, 1.25em, 1em, 0.875em, and 0.85em |
| `md-yaml` | Preview | `open` | Preferences sets the default. The preview can show or hide that file's front matter. The source stays |
| `md-spell` | Spell check | `open` | System spell check is explored from its own segment under `src/`, for every editable text |
| `files-release` | Files | `open` | A Files row is selected on release, and only when the gesture was not a drag |
| `duo-link` | Links | `open` | Last phase. Ctrl+click opens the link in the other of two files. A plain click stays in this half |

## 2. Where the logic sits

| Phase | Pure edit or formula | Widgets stay here |
|-------|----------------------|-------------------|
| `md-bar` | Existing `src/markdown` marks, lists, and links | Files source view |
| `md-picture` | Image markdown text beside the existing image jail | Format bar |
| `md-type`, `md-scroll` | New module under `src/markdown`, moved from `src/worktree/scroll_sync.rs` | `editor_scroll.rs`, `preview_scroll.rs` |
| `md-print` | `src/markdown/print.rs` | `src/worktree/md_print.rs` |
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
