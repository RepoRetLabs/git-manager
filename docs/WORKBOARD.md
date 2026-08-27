---
title: "Git Manager — Active Workboard"
description: Single source of truth for open multi-phase work. Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.12.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - plan/archive/modes-v2/OOO.md
  - plan/foundations-v1/OOO.md
  - ../kit/rules/workboard.md
  - ../SECURITY.md
  - ../CHANGELOG.md
last_updated: "2026-08-26"
---

# Workboard

**Updated:** 2026-08-26  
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

None. **modes-v2** is complete (M0–M3, F1). Annex: [plan/archive/modes-v2/](./plan/archive/modes-v2/). Next optional work is deferred **official-NEW** — do not start unless the board marks it `active`.

### Last program — Modes v2 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| M0 | HeaderBar icon cluster + ViewStack empty states | `done` | `ecec2a3` | History default; Changes/Conflicts StatusPage |
| Home | Empty History StatusPage lists 5 recents | `done` | `7e11b3e` | Not Restore Session; store still cap 10 |
| M1 | Changes: local status/stage/confirmed commit | `done` | `3c69137` | Tracker: [archive/modes-v2/m1.md](./plan/archive/modes-v2/m1.md) |
| M2 | Conflicts: worktree/index merge UI | `done` | `55ed57d` | Tracker: [archive/modes-v2/m2.md](./plan/archive/modes-v2/m2.md) |
| M3 | Explicit fetch/push + `auth-git2` + live local refresh | `done` | `3741190` | Tracker: [archive/modes-v2/m3.md](./plan/archive/modes-v2/m3.md) |
| F1 | Worktree discovery: Nautilus action, gitdir→worktree, in-app picker | `done` | `166751b` | Tracker: [archive/modes-v2/f1.md](./plan/archive/modes-v2/f1.md) |

### Progress log (newest first, max ~15 lines)

- 2026-08-26 **modes-v2 complete.** F1 shipped (`166751b`); annex archived to `docs/plan/archive/modes-v2/`.
- 2026-08-26 **F1** marked `active` (gitdir→worktree, in-app Open, optional Files package).
- 2026-08-26 **F1 tracker** Complete Files/worktree-discovery Progress Tracker in `docs/plan/modes-v2/f1.md`. F1 remains `open`.
- 2026-08-26 **M3** Explicit Fetch/Push + live local refresh (`3741190`).
- 2026-08-26 **M3** marked `active` (fetch/push + live local refresh).
- 2026-08-26 **M3 tracker** Complete Fetch/push + live-refresh Progress Tracker in `docs/plan/modes-v2/m3.md`.
- 2026-08-26 **M2** Conflicts mode: ours/theirs/result + confirmed write; merge commit (`55ed57d`).
- 2026-08-26 **M2** marked `active` (merge conflicts).
- 2026-08-26 **M2 tracker** Complete Conflicts Progress Tracker in `docs/plan/modes-v2/m2.md`.
- 2026-08-26 **M1** Changes mode: status, whole-file stage/unstage, confirmed commit (`3c69137`).
- 2026-08-26 **M1** marked `active` (status/stage/confirmed commit).
- 2026-08-26 **M1 tracker** Complete Changes Progress Tracker in `docs/plan/modes-v2/m1.md`.
- 2026-08-26 **Home** Empty StatusPage lists up to five recent repository paths (same GSettings store as the menu). Does not auto-open the last repo.
- 2026-08-26 **M0** HeaderBar Changes · History · Conflicts icon cluster; History keeps OverlaySplitView; other modes StatusPage “not in this version”.
- 2026-08-26 Activated **modes-v2** after foundations-v1 P5. Do not start M1 in the M0 change set.
- 2026-08-26 P5 man page, honest metainfo/desktop, vendor `.deb` recipe. foundations-v1 complete.
- 2026-08-26 P4 `certify.py` + `run-dev.sh` write tracked pre/post pair.
- 2026-08-26 P3 HeaderBar repo path + GSettings recents (paths only, menu replay).
- 2026-08-26 Deferred **modes-v2** (now active): Files must not hijack `inode/directory`.
- 2026-08-26 Restore scoped to one local branch (`9909dae`).
- 2026-08-26 Branch dropdown (`236f7c2`); View all + lanes (`3eb1a31`).
- 2026-08-26 P2b accordion + per-file before/after (`05d6edb`).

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
| Three-mode product (archived) | [modes-v2](./plan/archive/modes-v2/) |
| Foundations v1 archaeology | [foundations-v1](./plan/foundations-v1/) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Multi-phase policy | [kit/rules/workboard.md](../kit/rules/workboard.md) |
