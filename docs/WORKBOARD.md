---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.581.0"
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
last_updated: "2026-10-19"
---

# Workboard

**Updated:** 2026-10-19  
**Primary program:** `duo-motion-v1`  
**Optional annex:** [docs/plan/duo-motion-v1/](./plan/duo-motion-v1/)  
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

`duo-motion-v1` — two-file open stays off the UI thread where the spring can hide it, and Tools open has one width owner. Narrow holds file 1 and tucks file 2. Wide eases both files to equal thirds on one clock. Splits wait until that behavior is in the tree, and only for a second job.

**L4 on ship (not this register):** `CLI-GUIDE.md`, `CHANGELOG.md`, `src/worktree/README.md`, `src/app/window/README.md`.  
**Gates:** fail-first behavior proof, then `cargo fmt --check`, kit clippy, `cargo test --all-targets`, `cargo audit`. `density.py` stays a report.  
**Map:** [OOO.md](./plan/duo-motion-v1/OOO.md). No phase is active. `compare-home` is cancelled. The other phases are in the tree and wait on review.

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| `duo-load` | Defer compare highlight and Markdown until the pane is showing | `done` | — | Highlight stays off and wrap freezes before the first insert while the spring is armed. Commit waits on review. |
| `duo-rest` | An animated Tools open is not a rest tick | `done` | — | Starting progress 0 defers wide-room and park. Half and full still snap. Commit `—`. |
| `duo-tuck` | Narrow Tools holds file 1 and tucks file 2 | `done` | — | Duo stays. File 2 tucks. Park no longer replaces the pair on open. Commit `—`. Header still warns while the half is narrower than the toolbar. |
| `duo-clock` | Wide Tools opens on one inset clock | `done` | — | Wide pair eases to thirds. Sidebar width stays flat from progress 0 to 1. Commit `—`. |
| `host-island` | Move the task island out of `tools_host.rs` | `done` | — | Island notice and card are `src/app/window/island.rs`. Session switcher stays in `tools_host.rs`. Commit `—`. |
| `compare-home` | Move the two-file compare job out of `editor.rs` | `cancelled` | — | Compare fields and `WidthMotionSet` stay on `EditorPane`. A helper-only move would be a line split. |

## Progress log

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
- 2026-10-18 **duo-polish-v1 complete.** Five phases in the tree. Annex archived. Commits `—`.

## Deferred

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| `review-close` | Display soak on the 0.5.0 tree | `deferred` | — | Soak was not run. DBG16 stays in [FAILURE-HISTORY.md](./FAILURE-HISTORY.md) |

## Recently completed

- [duo-polish-v1](./plan/archive/duo-polish-v1/) — number circle, Editor kept, Markdown Split tuck, wrap hold, selection dim. Ships in 0.5.0.
- [duo-display-v1](./plan/archive/duo-display-v1/) — reflow, first-slice open, one split header. Ships in 0.5.0.
- [arch-guard-v1](./plan/archive/arch-guard-v1/) — density report, ignore split, stop-tracking notes, DBG18. Ships in 0.5.0.
- `menu-notify-v1` — Close Repository, task pill, operating-system notification switch. Ships in 0.5.0.
- `files-pair-v1` — Files right-click, folder drag, and the two-file toolbar. Ships in 0.5.0.

## Not on this board

- [FAILURE-HISTORY.md](./FAILURE-HISTORY.md) — DBG16 open, DBG17-s7 closed
- [FUTURE-OPTIMIZATIONS.md](./FUTURE-OPTIMIZATIONS.md) — OPT-1 backlog
- [plan/archive](./plan/archive/) — older programs, including parked `ag-refactor`
- [CLI-GUIDE.md](../CLI-GUIDE.md) · [CHANGELOG.md](../CHANGELOG.md)
