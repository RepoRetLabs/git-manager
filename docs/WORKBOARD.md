---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.601.0"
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
last_updated: "2026-10-22"
---

# Workboard

**Updated:** 2026-10-22  
**Primary program:** `md-modular-v1`  
**Optional annex:** [docs/plan/md-modular-v1/](./plan/md-modular-v1/)  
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

**Goal:** Move all Markdown-specific GTK modules (`md_split`, `md_index`, `md_link_review`, `md_preview`, `md_print`, `md_helper`) and their tests out of `src/worktree/` into `src/markdown/` as single-job noun files (`src/markdown/<noun>.rs`) per `kit/rules/files.md` and `kit/rules/code-density.md`. Pause `p4` (Link Helper) and `p5`–`p12` until the codebase structure matches expectations.  
**L4 shipped with the phases:** `kit/RULES.md`, `src/README.md`, `src/markdown/README.md`, `src/worktree/README.md`, `docs/project_build/src-map.md`, `docs/project_build/continuity.md`, `CHANGELOG.md`.  
**Optional annex:** [docs/plan/md-modular-v1/](./plan/md-modular-v1/)  
**Gates:** `cargo fmt --check`, kit clippy, `cargo test --all-targets`, `cargo audit`; `python3 src/build/density.py` to verify module budgets.

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| `m0-rules-contract` | Lift the "no GTK in `src/markdown/`" rule in `kit/RULES.md`, `src/README.md`, `src/markdown/README.md`, and the research plan | `done` | `486a1da0` | `src/markdown/<noun>.rs` owns Markdown text and Markdown GTK views |
| `m1-split-index-review` | Move `md_split.rs`, `md_index.rs`, `md_link_review.rs`, and `md_link_tests.rs` into `src/markdown/` (`split.rs`, `index.rs`, `link_review.rs`, `link_review_tests.rs`) | `done` | `486a1da0` | Wired in `src/markdown/mod.rs` |
| `m2-preview-and-yaml` | Move `md_preview.rs` and `md_yaml_tests.rs` into `src/markdown/preview.rs`, `src/markdown/yaml_view.rs`, and `src/markdown/yaml_view_tests.rs` | `done` | `486a1da0` | YAML fold lives in `yaml_view.rs`. `preview.rs` is still over the 1,500-line report line |
| `m3-printer` | Move `md_print.rs` into `src/markdown/printer.rs` | `done` | `486a1da0` | `print.rs` stays the GTK-free item builder |
| `m4-helper-and-link-panel` | Split `md_helper.rs` into `src/markdown/helper.rs` (header bar) and `src/markdown/link_panel.rs` (Link Helper popover), and move the Link Helper tests out of `src/worktree/editor_tests.rs` | `done` | `486a1da0` | `link_panel_tests.rs` holds the grab and heading-list tests. Header geometry tests stay beside the editor pane |
| `m5-p4-link-panel-fix` | Re-implement `p4` Link Helper inside `src/markdown/link_panel.rs` with a non-autohide lifecycle | `active` | — | Unblocks [markdown-enhancement-2](./research/markdown-enhancement-2/WORKBOARD.md) `p4`–`p12` |

## Progress log

- 2026-10-22 **`m0`–`m4` done.** Markdown GTK views live in `src/markdown/`. Active phase `m5-p4-link-panel-fix`.
- 2026-10-22 **`md-modular-v1` registered.** Annex [plan/md-modular-v1](./plan/md-modular-v1/). `p4` is reopened and paused until Markdown GTK modules are consolidated into `src/markdown/` per `kit/rules/files.md`. Active phase `m0-rules-contract`.
- 2026-10-22 **`p4` reopened (blocked on modularization).** Repeated patches in `src/worktree/md_helper.rs` (2,230 lines) and `src/worktree/editor_tests.rs` (8,099 lines) failed to resolve the Link Helper crash.
- 2026-10-22 **`p2` and `p3` complete.** Helper center, collapse, mode-slot reserve, More as a row, and hide with Tools. Not a program. Next is [p4](./research/markdown-enhancement-2/docs/plan/p4-link-helper-open.md).
- 2026-10-22 **Helper collapse follows the measured buttons and the mode slot.** Not a program. Resume at [research/markdown-enhancement-2](./research/markdown-enhancement-2/WORKBOARD.md) p4 when that window is accepted.
- 2026-10-22 **Helper pill tracks the Editor column.** Not a program. Collapse is still open. Resume at [research/markdown-enhancement/LOG.md](./research/markdown-enhancement/LOG.md) (0.15.0) and [research/markdown-enhancement-2](./research/markdown-enhancement-2/WORKBOARD.md) p2 and p3.
- 2026-10-21 **Helper center and collapse still open.** Not a program. Resume at [research/markdown-enhancement/LOG.md](./research/markdown-enhancement/LOG.md) (0.14.0) and [research/markdown-enhancement-2](./research/markdown-enhancement-2/WORKBOARD.md) p2 and p3.
- 2026-10-21 **`md-fix-v1` complete.** Annex [plan/archive/md-fix-v1](./plan/archive/md-fix-v1/).
- 2026-10-21 **`picture-menu` done.** Commit `cdd8f8bb`. Next phase `print-match`.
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

- [md-fix-v1](./plan/archive/md-fix-v1/) — drop position, YAML gap, spell menu, text menu, helper center, link helper, pictures, and light print.
- [markdown-enhance-v2](./plan/archive/markdown-enhance-v2/) — print page, header helper, lists, tasks, headings, YAML, spell check, Files release, and Ctrl+click links. `duo-link` is `8d45523e`.
- [markdown-enhance-v1](./plan/archive/markdown-enhance-v1/) — marks, preview syntax, lists, inserts, links, and Ctrl+P. Print is `b1cf0a04`.
- [duo-polish-v1](./plan/archive/duo-polish-v1/) — number circle, Editor kept, Markdown Split tuck, wrap hold, selection dim. Ships in 0.5.0.
- [duo-display-v1](./plan/archive/duo-display-v1/) — reflow, first-slice open, one split header. Ships in 0.5.0.


## Not on this board

- [FAILURE-HISTORY.md](./FAILURE-HISTORY.md) — DBG16 open, DBG17-s7 closed
- [FUTURE-OPTIMIZATIONS.md](./FUTURE-OPTIMIZATIONS.md) — OPT-1 backlog
- [plan/archive](./plan/archive/) — older programs, including parked `ag-refactor`
- [research/markdown-enhancement/ENHANCEMENTS.md](./research/markdown-enhancement/ENHANCEMENTS.md) — decision record for `markdown-enhance-v2`. Status lives on this board
- [CLI-GUIDE.md](../CLI-GUIDE.md) · [CHANGELOG.md](../CHANGELOG.md)
