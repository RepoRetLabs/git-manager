---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.224.0"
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
last_updated: "2026-09-14"
---

# Workboard

**Updated:** 2026-09-14  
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

None. Register a program here before starting multi-phase work.

### Progress log (newest first, max ~15 lines)

- 2026-09-14 GitHub hunk staging is opt-in; floating preview nav (`hunk_nav.rs`).
- 2026-09-13 GitHub Stash under Staged (reversed return); hunks use U0.
- 2026-09-13 GitHub file rows use `@sidebar_bg_color` (GTK list view fill).
- 2026-09-13 GitHub Unstaged/Staged share Files repo-tree sidebar canvas (`.view`).
- 2026-09-13 GitHub Unstaged/Staged lists match Files dark canvas; headers split.
- 2026-09-13 GitHub change rows match Files icon/text/button size.
- 2026-09-13 Versions **Copy into the current file** (unstaged; GitHub lists it).
- 2026-09-13 Delta **Changes** right of Current/After (Files, GitHub, History).
- 2026-09-13 Files tree right-click **Versions** + **Properties**.
- 2026-09-13 **local-v1 complete.** Annex [archive/local-v1](./plan/archive/local-v1/). P7 `6a3b811`.
- 2026-09-13 **local-v1 P6** done `8db5661` (leaf `52de7a1`). T23–T24.
- 2026-09-13 **local-v1 P5** done `6e279d3` (leaf `7af2bbe`). T19–T22.
- 2026-09-13 **local-v1 P4** done `dd8c5f3` (leaf `3896ee2`). T16–T18.
- 2026-09-13 **local-v1 P3** done `45a3572` (leaf `0e5eaef`). T11–T15.
- 2026-09-13 **local-v1 P2** done `7b185eb`. T8–T10.
- 2026-09-13 **local-v1 P1** done `9b995d9` (leaf `12f54ab`). T1–T7.
- 2026-09-13 Registered **local-v1**. P0 annex. Now [archive/local-v1](./plan/archive/local-v1/).
- 2026-09-13 Parked **branch-sessions** (not a program). Concept [branch-sessions.md](./concept/branch-sessions.md).
- 2026-09-12 **runtime-v1 complete.** Annex [archive/runtime-v1](./plan/archive/runtime-v1/). P4 `8d021f9`.
- 2026-09-12 **runtime-v1 P3** `b422bdb` halo + `-gtk-icon-shadow` done-glow.
- 2026-09-12 **runtime-v1 P2** `bc47724` picker + Tools pane CSS GTK-legal.
- 2026-09-12 **runtime-v1 P1** `1b5533a` theme CSS GTK-legal; split pulse/glow keyframes.
- 2026-09-12 Registered **runtime-v1**. P0 annex `fb98b08`.
- 2026-09-11 **md-v3 complete.** Annex [archive/md-v3](./plan/archive/md-v3/). S5 `e269657`.






---

## Deferred

| ID | Note |
|----|------|
| branch-sessions | Parked 2026-09-13. Worktree-as-branch-session + Grok continuity. Concept [branch-sessions.md](./concept/branch-sessions.md). Do not start code until a program is registered |
| fetch-push | Absorbed by modes-v2 **M3** (`3741190`) |
| files-git-open | Absorbed by modes-v2 **F1** (`166751b`). Do not default-handle `inode/directory` |
| official-NEW | Debian NEW / mentors — after a honest `.deb` |

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| local-v1 | 2026-09-13 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/local-v1](./plan/archive/local-v1/) |
| runtime-v1 | 2026-09-12 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/runtime-v1](./plan/archive/runtime-v1/) |
| md-v3 | 2026-09-11 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` · annex [archive/md-v3](./plan/archive/md-v3/) |
| quality-v1 | 2026-09-11 | [src/README.md](../src/README.md) · [src-map](./project_build/src-map.md) · annex [archive/quality-v1](./plan/archive/quality-v1/) |
| org-v1 | 2026-09-11 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [files.md](../kit/rules/files.md) · [docs/gnome-app-wrapper/README.md](./gnome-app-wrapper/README.md) · annex [archive/org-v1](./plan/archive/org-v1/) |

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
