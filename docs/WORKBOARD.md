---
title: "Git Manager — Active Workboard"
description: Single source of truth for open multi-phase work. Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.14.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - plan/archive/library-v1/OOO.md
  - plan/archive/modes-v2/OOO.md
  - plan/foundations-v1/OOO.md
  - ../kit/rules/workboard.md
  - ../SECURITY.md
  - ../CHANGELOG.md
last_updated: "2026-08-27"
---

# Workboard

**Updated:** 2026-08-27  
**Primary program:** none  
**Rules:** [kit/rules/workboard.md](../kit/rules/workboard.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) (architecture) · [docs/plan/archive](./plan/archive/) (history)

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

None. **library-v1** is complete (P0–P3). Annex: [plan/archive/library-v1/](./plan/archive/library-v1/). Next optional work is deferred **official-NEW** — do not start unless the board marks it `active`.

### Last program — library-v1 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0 | Projects-folder grant (GSettings + Preferences + honest copy) | `done` | `b2b0c18` | Tracker: [archive/library-v1/p0.md](./plan/archive/library-v1/p0.md) |
| P1 | `list_worktrees_under` + path jail after canonicalize | `done` | `641a56a` | Tracker: [archive/library-v1/p1.md](./plan/archive/library-v1/p1.md) |
| P2 | In-app explorer (worktree rows, real paths) | `done` | `2a194d8` | Tracker: [archive/library-v1/p2.md](./plan/archive/library-v1/p2.md) |
| P3 | Visible-row local needs-work; no fetch | `done` | `7883afe` | Tracker: [archive/library-v1/p3.md](./plan/archive/library-v1/p3.md) |

### Progress log (newest first, max ~15 lines)

- 2026-08-27 **library-v1 complete.** P3 local needs-work (`7883afe`); annex archived.
- 2026-08-27 **P3** marked `active` (local needs-work hints).
- 2026-08-27 **P2** Home lists worktrees under the projects folder (`2a194d8`).
- 2026-08-27 **P2** marked `active` (in-app worktree explorer).
- 2026-08-27 **P1** List worktrees under the grant + path jail (`641a56a`).
- 2026-08-27 **P1** marked `active` (discover + path jail).
- 2026-08-27 **P0** Projects-folder grant in Preferences (`b2b0c18`).
- 2026-08-27 **P0** marked `active` (projects-folder grant).
- 2026-08-27 **library-v1** registered. Complete OOO + P0–P3 trackers. No phase `active`.
- 2026-08-26 **modes-v2 complete.** F1 shipped (`166751b`); annex archived to `docs/plan/archive/modes-v2/`.

---

## Deferred

| ID | Note |
|----|------|
| fetch-push | Absorbed by modes-v2 **M3** (`3741190`) |
| files-git-open | Absorbed by modes-v2 **F1** (`166751b`). Do not default-handle `inode/directory` |
| official-NEW | Debian NEW / mentors — after a honest `.deb` |

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| library-v1 | 2026-08-27 | [CHANGELOG.md](../CHANGELOG.md) · [SECURITY.md](../SECURITY.md) |
| modes-v2 | 2026-08-26 | [CHANGELOG.md](../CHANGELOG.md) · [SECURITY.md](../SECURITY.md) · [kit/RULES.md](../kit/RULES.md) |
| foundations-v1 | 2026-08-26 | [CHANGELOG.md](../CHANGELOG.md) · [packaging/debian/README.md](../packaging/debian/README.md) |

---

## Not on this board

| Concern | Where |
|---------|--------|
| Architecture / stack | [docs/concept/PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) |
| Shipped contracts | Authority-map L4 (`SECURITY.md`, `kit/RULES.md`, …) |
| Deep phase history | `docs/plan/archive/` (foundations-v1 still in `docs/plan/foundations-v1/`) |
| Shipped hunk-separator diagnosis | [preview-hunk-separators.md](./plan/foundations-v1/preview-hunk-separators.md) — not remaining work |
| Worktree library (archived) | [library-v1](./plan/archive/library-v1/) |
| Three-mode product (archived) | [modes-v2](./plan/archive/modes-v2/) |
| Foundations v1 archaeology | [foundations-v1](./plan/foundations-v1/) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Multi-phase policy | [kit/rules/workboard.md](../kit/rules/workboard.md) |
