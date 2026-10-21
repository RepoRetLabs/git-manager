---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.595.0"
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
last_updated: "2026-10-21"
---

# Workboard

**Updated:** 2026-10-21  
**Primary program:** `md-fix-v1`  
**Optional annex:** [plan/md-fix-v1](./plan/md-fix-v1/)  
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

`md-fix-v1` is the primary. `markdown-enhance-v2` stays complete. The map is the annex.

**Goal:** Drop at the pointer, close the YAML gap, spell suggestions, no format rows on the text menu, a centered helper, a link helper, picture blank or browse, and a light preview print.  
**L4 on ship:** `CLI-GUIDE.md`, `CHANGELOG.md`.  
**Gates:** fail-first behavior proof, then `cargo fmt --check`, kit clippy, `cargo test` for the phase filters. `density.py` stays a report.

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| `drop-at-pointer` | Drop a file where the pointer is | `done` | `cdb3b667` | Drop places the caret at the pointer, then inserts |
| `yaml-fold-gap` | No gap when YAML is shown again | `done` | `8015d268` | Showing the block again packs the text between the rules |
| `spell-menu` | Right-click spell suggestions | `done` | `38c85ebe` | Suggestions and Ignore on a marked word |
| `menu-marks` | Text menu has no format rows | `done` | `a067f37c` | Italic and bold stay on the header and the chords |
| `helper-center` | Center the helper and keep Undo clear | `done` | `0b56268f` | Centered. Undo, Redo, and the map gutter are reserved |
| `link-helper` | Link dropdown and caret helper | `done` | `9b533985` | Blank is `[link](path)`. Insert or Ctrl+Enter. A heading fills both fields |
| `helper-editor-center` | Center the helper in the Editor column | `done` | `b9562696` | Split centers in the Editor column only |
| `picture-menu` | Picture blank, browse, and a picture drop | `done` | — | Blank is `![image](path)`. A `../` picture target does not resolve |
| `print-match` | Print matches the light preview | `active` | — | Reflow in light colors. The on-screen preview stays |

## Progress log

- 2026-10-21 **`picture-menu` done.** Next phase `print-match`.
- 2026-10-21 **`helper-editor-center` done.** Commit `b9562696`. Next phase `picture-menu`.
- 2026-10-21 **`link-helper` done.** Commit `9b533985`. Next phase `helper-editor-center`.
- 2026-10-21 **`helper-center` done.** Commit `0b56268f`. Next phase `link-helper`.
- 2026-10-21 **`menu-marks` done.** Commit `a067f37c`. Next phase `helper-center`.
- 2026-10-21 **`spell-menu` done.** Commit `38c85ebe`. Next phase `menu-marks`.
- 2026-10-21 **`yaml-fold-gap` done.** Commit `8015d268`. Next phase `spell-menu`.
- 2026-10-21 **`drop-at-pointer` done.** Commit `cdb3b667`. Next phase `yaml-fold-gap`.
- 2026-10-21 **Link helper, picture menu, and print match** added to `md-fix-v1`.
- 2026-10-21 **`md-fix-v1` registered.** Five open issues. Annex [plan/md-fix-v1](./plan/md-fix-v1/).
- 2026-10-20 **`markdown-enhance-v2` complete.** Annex [plan/archive/markdown-enhance-v2](./plan/archive/markdown-enhance-v2/).
- 2026-10-20 **`files-release` done.** Commit `daffeaa8`. Next phase `duo-link`.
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

- [markdown-enhance-v2](./plan/archive/markdown-enhance-v2/) — print page, header helper, lists, tasks, headings, YAML, spell check, Files release, and Ctrl+click links. `duo-link` is `8d45523e`.
- [markdown-enhance-v1](./plan/archive/markdown-enhance-v1/) — marks, preview syntax, lists, inserts, links, and Ctrl+P. Print is `b1cf0a04`.
- [duo-polish-v1](./plan/archive/duo-polish-v1/) — number circle, Editor kept, Markdown Split tuck, wrap hold, selection dim. Ships in 0.5.0.
- [duo-display-v1](./plan/archive/duo-display-v1/) — reflow, first-slice open, one split header. Ships in 0.5.0.
- [arch-guard-v1](./plan/archive/arch-guard-v1/) — density report, ignore split, stop-tracking notes, DBG18. Ships in 0.5.0.


## Not on this board

- [FAILURE-HISTORY.md](./FAILURE-HISTORY.md) — DBG16 open, DBG17-s7 closed
- [FUTURE-OPTIMIZATIONS.md](./FUTURE-OPTIMIZATIONS.md) — OPT-1 backlog
- [plan/archive](./plan/archive/) — older programs, including parked `ag-refactor`
- [research/markdown-enhancement/ENHANCEMENTS.md](./research/markdown-enhancement/ENHANCEMENTS.md) — decision record for `markdown-enhance-v2`. Status lives on this board
- [CLI-GUIDE.md](../CLI-GUIDE.md) · [CHANGELOG.md](../CHANGELOG.md)
