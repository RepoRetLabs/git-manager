---
title: "Git Manager — Active Workboard"
description: Single source of truth for open multi-phase work. Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.13.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - plan/library-v1/OOO.md
  - plan/archive/modes-v2/OOO.md
  - plan/foundations-v1/OOO.md
  - ../kit/rules/workboard.md
  - ../SECURITY.md
  - ../CHANGELOG.md
last_updated: "2026-08-27"
---

# Workboard

**Updated:** 2026-08-27  
**Primary program:** library-v1  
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

## Active program — library-v1

| Field | Value |
|-------|--------|
| **Goal** | User-chosen projects folder; in-app library of worktrees; local needs-work hints. Guardrail, not a sandbox |
| **L4 docs to update** | P0: `SECURITY.md` · gschema. P2/P3: `CHANGELOG.md` · `README.md` · PLAN-CONCEPT |
| **Optional annex** | [docs/plan/library-v1/](./plan/library-v1/) |
| **Smoke / gates** | Domain B fmt/clippy + Domain A `cargo audit`. P1/P3 fixtures + `cargo test --all-targets` (qa-rules). |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0 | Projects-folder grant (GSettings + Preferences + honest copy) | `done` | `b2b0c18` | Tracker: [plan/library-v1/p0.md](./plan/library-v1/p0.md) |
| P1 | `list_worktrees_under` + path jail after canonicalize | `done` | `641a56a` | Tracker: [plan/library-v1/p1.md](./plan/library-v1/p1.md) |
| P2 | In-app explorer (worktree rows, real paths) | `done` | `2a194d8` | Tracker: [plan/library-v1/p2.md](./plan/library-v1/p2.md) |
| P3 | Visible-row local needs-work; no fetch | `active` | — | Tracker: [plan/library-v1/p3.md](./plan/library-v1/p3.md) |

### Progress log (newest first, max ~15 lines)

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
| Worktree library (live annex) | [library-v1](./plan/library-v1/) |
| Three-mode product (archived) | [modes-v2](./plan/archive/modes-v2/) |
| Foundations v1 archaeology | [foundations-v1](./plan/foundations-v1/) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Multi-phase policy | [kit/rules/workboard.md](../kit/rules/workboard.md) |
