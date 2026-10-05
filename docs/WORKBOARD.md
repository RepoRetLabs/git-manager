---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.297.0"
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
last_updated: "2026-10-05"
---

# Workboard

**Updated:** 2026-10-05  
**Primary program:** [repo-icons-ux-v1](./plan/repo-icons-ux-v1/)  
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

[repo-icons-ux-v1](./plan/repo-icons-ux-v1/) — logo click installs `icon.svg`, **⋯** holds the icon actions, Files lists `.git-mgr/data/**` only.

| Phase | Status | Note |
|-------|--------|------|
| L1 | active | Logo click is **Choose SVG…**. Repository Management paints `icon.svg`. **⋯** replaces the peer links. Catalog cloned preview matches |
| H1 | active | **Change icon** closes the catalog and the account cover and shows the embedded how-to without the empty Files page. No open repository toasts |
| F1 | active | `allow_files_rel` for jail, media, and the list. Watch `data/` only. Status still omits `.git-mgr/**` |

### Progress log (newest first, max ~15 lines)

- 2026-10-05 **repo-icons-ux-v1 active.** L1 logo menu, H1 help handoff, F1 Files `data/` access.
- 2026-10-04 **repo-icons-v1 complete.** Cloned-repo `icon.svg`, **Change icon** help, **Choose SVG…**. S0–S1 `edde785`, S2 `9145b89`, S3 `a0ed8a0`. Archive.
- 2026-10-03 **GitHub session refresh.** An explicit GitHub action renews an expired user access token once and retries. Open, timers, tab enter, and FileMonitor do not. Not a multi-phase program.
- 2026-09-22 **files-autosave-v1 complete.** Auto-save, per-file undo until commit, warning color for names not in HEAD. S0 `e6b501e`, S1 `0190d6a`, S2 `0763158`, S3 `fa1dc16`, S4 `a2c7997`. Archive this ship.

---

## Deferred

| ID | Note |
|----|------|
| history-listview | `GtkListView` History host — only if history-list-v1 G2+G5 still fail after P3. Do not start in this program |
| branch-sessions | Parked 2026-09-13. Worktree-as-branch-session + Grok continuity. Concept [branch-sessions.md](./concept/branch-sessions.md). Do not start code until a program is registered |
| fetch-push | Absorbed by modes-v2 **M3** (`3741190`) |
| files-git-open | Absorbed by modes-v2 **F1** (`166751b`). Do not default-handle `inode/directory` |
| official-NEW | Debian NEW / mentors — after a honest `.deb` |
| publish-kit-2.14.0 | In-tree kit payload is 2.14.0 (`files.md` 1.1.0); GitHub `shainemeister/repo-kit` main is 2.13.0. Publish 2.14.0 there as a **kit** release, not in this program |

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| repo-icons-v1 | 2026-10-04 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repo-icons-v1](./plan/archive/repo-icons-v1/) |
| files-autosave-v1 | 2026-09-22 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/files-autosave-v1](./plan/archive/files-autosave-v1/) |
| files-ux-v2 | 2026-09-21 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/files-ux-v2](./plan/archive/files-ux-v2/) |
| files-ux-v1 | 2026-09-21 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/files-ux-v1](./plan/archive/files-ux-v1/) |
| preview-crates-v1 | 2026-09-20 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/preview-crates-v1](./plan/archive/preview-crates-v1/) |


---

## Not on this board

| Concern | Where |
|---------|--------|
| Architecture / stack | [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) |
| Shipped contracts | Authority-map L4 (`SECURITY.md`, `kit/RULES.md`, …) |
| Deep phase history | [docs/plan/archive/](./plan/archive/) |
| Placement / `src/` law | [files.md](../kit/rules/files.md) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Multi-phase policy | [kit/rules/workboard.md](../kit/rules/workboard.md) |
