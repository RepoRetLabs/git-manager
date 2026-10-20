---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.587.0"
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
**Primary program:** `markdown-enhance-v1`  
**Optional annex:** [docs/plan/markdown-enhance-v1/](./plan/markdown-enhance-v1/)  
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

`markdown-enhance-v1` — Rust markdown segment, asterisk marks, then preview syntax, lists, inserts, links, and operating-system print. Decisions stay in the research plan. The annex holds the file map.

**L4 on ship (not this register):** `CLI-GUIDE.md`, `CHANGELOG.md`, and `SECURITY.md` when a click rule changes. `src/README.md` when `src/markdown/` appears.  
**Gates:** fail-first behavior proof, then `cargo fmt --check`, kit clippy, `cargo test --all-targets`, `cargo audit`. `density.py` stays a report.  
**Map:** [OOO.md](./plan/markdown-enhance-v1/OOO.md). Active phase `md-print`.

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| `md-marks` | Asterisk marks. **Ctrl+I** / **Ctrl+B** move. **Ctrl+E** Worklist. **Ctrl+M** Index | `done` | `589b41fc` | String edits born in `src/markdown/`. Nine mark tests pass. |
| `md-render` | Move the intermediate form, then tasks, footnotes, alerts, labeled fences, two-space nests | `done` | `315ff4e9` | Checkboxes paint only. Preview re-exports `src/markdown/syntax.rs`. |
| `md-lists` | Enter continues a list and drops one level in place. Tab is two spaces | `done` | `66c6d281` | Tools terminal keeps Tab. |
| `md-insert` | Caret inserts a list or a table. A selection keeps the mark commands | `done` | `db7995e3` | Right-click on the Files source view. A fence keeps the text menu. |
| `md-links` | In-file, repository, and web links. Click shows the full target | `done` | `d9eb43e1` | `SECURITY.md` ships with the dialog. |
| `md-print` | **Ctrl+P** walks the same intermediate form into the system print dialog | `active` | — | No PDF crate. |

## Progress log

- 2026-10-20 **`md-links` done.** Commit `d9eb43e1`. Next phase `md-print`.
- 2026-10-20 **`md-insert` done.** Commit `db7995e3`. Next phase `md-links`.
- 2026-10-20 **`md-lists` done.** Commit `66c6d281`. Next phase `md-insert`.
- 2026-10-20 **`md-render` done.** Commit `315ff4e9`. Next phase `md-lists`.
- 2026-10-20 **`md-marks` done.** Commit `589b41fc`. Next phase `md-render`.
- 2026-10-20 **`markdown-enhance-v1` registered.** Annex [docs/plan/markdown-enhance-v1/](./plan/markdown-enhance-v1/). Active phase `md-marks`. `duo-motion-v1` waits on review.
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
| `duo-motion-v1` | Two-file load and Tools motion, in the tree | `deferred` | — | Waits on review. Annex [docs/plan/duo-motion-v1/](./plan/duo-motion-v1/). `compare-home` stays cancelled |
| `duo-link` | Ctrl+click a link into the other of two files | `deferred` | — | After `md-links`. Plain click stays in this half |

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
- [research/markdown-enhancement/PLAN.md](./research/markdown-enhancement/PLAN.md) — mission and decisions. The live map is the annex
- [CLI-GUIDE.md](../CLI-GUIDE.md) · [CHANGELOG.md](../CHANGELOG.md)
