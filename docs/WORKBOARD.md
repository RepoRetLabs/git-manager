---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.590.0"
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

**Goal:** Format bar, picture insert, scroll behavior and placement, print improvement, list nest, interactive tasks, heading scale, YAML hide, system spell check, Files select-on-release, then `duo-link`.  
**L4 on ship:** `CLI-GUIDE.md`, `CHANGELOG.md`, `SECURITY.md` when a click or a write changes, `src/README.md` when a new segment appears.  
**Gates:** fail-first behavior proof, then `cargo fmt --check`, kit clippy, `cargo test` for the phase filters. `density.py` stays a report.

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| `md-bar` | Right-click format bar at the caret | `done` | `4f989fdb` | Existing insert and mark commands. One undo step |
| `md-picture` | Picture and allowed SVG on that bar | `done` | `e3e06348` | SVG only when the preview jail accepts it |
| `md-type` | Typing keeps both panes on the caret | `done` | `f35cfbea` | Heading sync resumes after typing stops |
| `md-scroll` | Move the scroll formula into `src/markdown` | `done` | `7dab18ae` | GTK scroll bars stay in the worktree wiring |
| `md-print` | Improve **Ctrl+P** | `blocked` | — | The dialog exists. What to change is not named |
| `md-nest` | Tab nests `- `, `- [ ]`, and `1. ` | `open` | — | Two spaces. The marker moves with the line |
| `md-task` | Preview click toggles a task in the source | `open` | — | Own module under `src/markdown`. One undo step |
| `md-heads` | Heading sizes follow the catalog scale | `open` | — | 32, 24, 20, 16, 14, 13.6 px. Dark mode keeps the sizes |
| `md-yaml` | Hide YAML front matter | `open` | — | Preferences default, and a show or hide control in the preview |
| `md-spell` | System spell check | `open` | — | Own segment under `src/`. Every editable text field |
| `files-release` | Files row selects on click release | `open` | — | A drag keeps the rows already selected |
| `duo-link` | Ctrl+click a link into the other of two files | `open` | — | Last phase. Plain click stays in this half |

## Progress log

- 2026-10-20 **`md-scroll` done.** Next phase `md-print` is `blocked`.
- 2026-10-20 **`md-type` done.** Commit `f35cfbea`. Next phase `md-scroll`.
- 2026-10-20 **`md-picture` done.** Commit `e3e06348`. Next phase `md-type`.
- 2026-10-20 **`md-bar` done.** Commit `4f989fdb`. Next phase `md-picture`.
- 2026-10-20 **`duo-link` is the last phase** of `markdown-enhance-v2`. It left Deferred.
- 2026-10-20 **`markdown-enhance-v2` registered.** Annex [plan/markdown-enhance-v2](./plan/markdown-enhance-v2/).
- 2026-10-20 **`markdown-enhance-v1` complete.** Print is `b1cf0a04`. Annex [plan/archive/markdown-enhance-v1](./plan/archive/markdown-enhance-v1/).
- 2026-10-19 **Right half fades.** A closed file 2 header stays at its column width with opacity 0. It is not hidden and not allocated at 0×0.
- 2026-10-19 **Right half hidden.** File 2's header half is not visible once its column has closed, so GTK is not given a 0×0 rectangle.
- 2026-10-19 **Header crumb.** File 2's toolbar stays in the right half during a narrow tuck. The release build no longer compiles the unused park helpers.
- 2026-10-19 **`compare-home` cancelled.** Compare stays in `editor.rs`. No further phase.
- 2026-10-19 **`host-island` in the tree.** Commit `—`.
- 2026-10-19 **`duo-clock` in the tree.** Commit `—`.
- 2026-10-19 **`duo-tuck` in the tree.** Commit `—`.
- 2026-10-19 **`duo-rest` in the tree.** Commit `—`.
- 2026-10-19 **`duo-load` in the tree.** Commit `—`.
- 2026-10-19 **`duo-motion-v1` registered.** Annex [docs/plan/duo-motion-v1/](./plan/duo-motion-v1/).
- 2026-10-19 **Release 0.5.0.** The mapped tree ships in that version. The 2026-10-18 diary is in [workboard-log-2026-10-18](./plan/archive/workboard-log-2026-10-18/).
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
