---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.575.0"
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
**Primary program:** none  
**Optional annex:** none  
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

None. Release 0.5.0 records this tree. Display soak was not run.

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| | | | | |

## Progress log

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
