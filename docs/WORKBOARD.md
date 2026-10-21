---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.592.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../kit/rules/workboard.md
  - ../kit/rules/files.md
  - ../SECURITY.md
  - ../CHANGELOG.md
  - ../kit/RULES.md
  - ../CLI-GUIDE.md
  - ./research/bugs.md
last_updated: "2026-10-20"
---

# Workboard

**Updated:** 2026-10-20  
**Primary program:** `markdown-enhance-v2`  
**Optional annex:** [plan/markdown-enhance-v2](./plan/markdown-enhance-v2/)  
**Rules:** [kit/rules/workboard.md](../kit/rules/workboard.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) (architecture) · [docs/plan/archive](./plan/archive/) (history) · [bugs.md](./research/bugs.md)

| Status | Meaning |
|--------|---------|
| `open` | Not started |
| `active` | Current phase (prefer exactly one) |
| `blocked` | Waiting on user / decision |
| `done` | Shipped + verified + L4/CHANGELOG as required |
| `cancelled` | Explicitly dropped |
| `deferred` | Parked |

---

## Active program

`markdown-enhance-v2` is the primary. `markdown-enhance-v1` stays complete. The full map is the annex.

**Goal:** Draw the open file in the print dialog, move the helper into the Editor header, then list nest, interactive tasks, heading scale, YAML hide, spell check, Files select-on-release, and `duo-link`.  
**L4 on ship:** `CLI-GUIDE.md`, `CHANGELOG.md`, `SECURITY.md` when a click or a write changes, `src/README.md` when a new segment appears.  
**Gates:** fail-first behavior proof, then `cargo fmt --check`, kit clippy, `cargo test` for the phase filters. `density.py` stays a report.

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| `md-bar` | Right-click format bar at the caret | `done` | `4f989fdb` | Existing insert and mark commands. One undo step |
| `md-picture` | Picture and allowed SVG on that bar | `done` | `e3e06348` | SVG only when the preview jail accepts it |
| `md-type` | Typing keeps both panes on the caret | `done` | `f35cfbea` | Heading sync resumes after typing stops |
| `md-scroll` | Move the scroll formula into `src/markdown` | `done` | `7dab18ae` | GTK scroll bars stay in the worktree wiring |
| `md-print` | **Ctrl+P** draws the open file | `done` | `36b80d28` | Dialog draws the file. Primary menu. Not on the helper |
| `md-helper` | Editor-header helper group | `done` | `73904921` | See Helper below. Buttons stay visible and gray when they cannot run |
| `md-nest` | Tab nests `- `, `- [ ]`, and `1. ` | `done` | `32b547d4` | Two spaces. The marker moves with the line |
| `md-task` | Preview click toggles a task in the source | `done` | `25a4b613` | Own module under `src/markdown`. One undo step |
| `md-heads` | Heading sizes follow the catalog scale | `done` | `37ccde2e` | 32, 24, 20, 16, 14, 13.6 px. Dark mode keeps the sizes |
| `md-yaml` | Hide YAML front matter | `done` | `c689896b` | Preferences default, and a show or hide control in the preview |
| `md-spell` | System spell check | `done` | `82791f5e` | Own segment under `src/`. Every editable text field |
| `files-release` | Files row selects on click release | `done` | — | A drag keeps the rows already selected |
| `duo-link` | Ctrl+click a link into the other of two files | `active` | — | Last phase. Plain click stays in this half |

### Helper

The caret bar is replaced by a group in the Editor header, just left of Viewer, Split, and Editor. It shows while that editor is on screen, including Split, and hides in Viewer. Two open files follow the focused editor.

Print, Markdown Map, Nest, and Demote are not in the group. Print is a primary-menu item. **Ctrl+P** stays. Bullet, numbered, task, and table leave the right-click menu. Italic and bold stay on that menu.

Every remaining button stays visible. A button that cannot run is grayed, including in the overflow menu. The group grays when the file is not Markdown, the editor is read-only, or the caret is inside a fence. A narrow header keeps the left buttons and puts the rest under a vertical ellipsis.

| Button | No selection | Selection |
|--------|--------------|-----------|
| Italic, Bold | Insert `*italic*` or `**bold**` at the caret | Toggle the span |
| Bullet, Numbered, Task | Insert one marker at the caret | Prefix each selected line. Numbers count `1.` `2.` `3.` |
| Table | 5×5 grid | Grayed |
| Picture | Chooses a picture | The selection is the alt text |
| Link | Heading link | Web address, repository path, or heading link |

The grid highlights from the top-left cell to the pointer and does not grow past 5 by 5. A click inserts that many columns and rows: header, separator, then the other rows. A 3×2 is three columns, a header, and one body row. One undo step. Escape or a click outside closes it. The button is also gray inside a fence and while the caret is already on a table row.

## Progress log

- 2026-10-20 **`files-release` done.** Next phase `duo-link`.
- 2026-10-20 **`md-spell` done.** Commit `82791f5e`. Next phase `files-release`.
- 2026-10-20 **`md-yaml` done.** Commit `c689896b`. Next phase `md-spell`.
- 2026-10-20 **`md-heads` done.** Commit `37ccde2e`. Next phase `md-yaml`.
- 2026-10-20 **`md-task` done.** Commit `25a4b613`. Next phase `md-heads`.
- 2026-10-20 **`md-nest` done.** Commit `32b547d4`. Next phase `md-task`.
- 2026-10-20 **`md-helper` done.** Commit `73904921`. Next phase `md-nest`.
- 2026-10-20 **`md-print` done.** Commit `36b80d28`. Next phase `md-helper`.
- 2026-10-20 **Helper rules on the board.** Header group, gray when unusable, table is a 5×5 grid. `md-print` draws the open file.
- 2026-10-20 **`md-scroll` done.** Commit `7dab18ae`.
- 2026-10-20 **`md-type` done.** Commit `f35cfbea`.
- 2026-10-20 **`md-picture` done.** Commit `e3e06348`.
- 2026-10-20 **`md-bar` done.** Commit `4f989fdb`.
- 2026-10-20 **`duo-link` is the last phase.** It left Deferred.
- 2026-10-20 **`markdown-enhance-v2` registered.** Annex [plan/markdown-enhance-v2](./plan/markdown-enhance-v2/).
- 2026-10-20 **`markdown-enhance-v1` complete.** Print is `b1cf0a04`.

## Deferred

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| `review-close` | Display soak on the 0.5.0 tree | `deferred` | — | Soak was not run. DBG16 stays in [FAILURE-HISTORY.md](./FAILURE-HISTORY.md) |
| `duo-motion-v1` | Two-file load and Tools motion, in the tree | `deferred` | — | Waits on review. Annex [docs/plan/duo-motion-v1/](./plan/duo-motion-v1/). `compare-home` stays cancelled |

## Recently completed

- [markdown-enhance-v1](./plan/archive/markdown-enhance-v1/) — marks, preview syntax, lists, inserts, links, and Ctrl+P. Print is `b1cf0a04`.
- [duo-polish-v1](./plan/archive/duo-polish-v1/) — number circle, Editor kept, Markdown Split tuck, wrap hold, selection dim. Ships in 0.5.0.
- [duo-display-v1](./plan/archive/duo-display-v1/) — reflow, first-slice open, one split header. Ships in 0.5.0.
- [arch-guard-v1](./plan/archive/arch-guard-v1/) — density report, ignore split, stop-tracking notes, DBG18. Ships in 0.5.0.
- `menu-notify-v1` — Close Repository, task pill, operating-system notification switch. Ships in 0.5.0.


## Not on this board

- [FAILURE-HISTORY.md](./FAILURE-HISTORY.md) — DBG16 open, DBG17-s7 closed
- [FUTURE-OPTIMIZATIONS.md](./FUTURE-OPTIMIZATIONS.md) — OPT-1 backlog
- [plan/archive](./plan/archive/) — older programs, including parked `ag-refactor`
- [research/markdown-enhancement/ENHANCEMENTS.md](./research/markdown-enhancement/ENHANCEMENTS.md) — decision record for `markdown-enhance-v2`. Status lives on this board
- [CLI-GUIDE.md](../CLI-GUIDE.md) · [CHANGELOG.md](../CHANGELOG.md)
