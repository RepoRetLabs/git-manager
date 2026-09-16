---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.228.0"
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
last_updated: "2026-09-16"
---

# Workboard

**Updated:** 2026-09-16  
**Primary program:** stash-ui-v1  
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

## Active program — stash-ui-v1

| Field | Value |
|-------|--------|
| **Goal** | Stashed files stays clickable under live refresh; one-file Unstash always uses the same conflict dialog and does not drop sibling stash paths |
| **L4 docs to update** | [CLI-GUIDE.md](../CLI-GUIDE.md); [CHANGELOG.md](../CHANGELOG.md); [SECURITY.md](../SECURITY.md) on P4 |
| **Optional annex** | [docs/plan/stash-ui-v1/](./plan/stash-ui-v1/) |
| **Smoke / gates** | P0 docs checklist. P1–P4: `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0 | Open annex | `done` | `9dd8a4b` | Board + OOO; no `.rs` |
| P1 | Stash list identity | `done` | `0d6b534` | T1–T5; skip `clear_listbox` when listing unchanged |
| P2 | Click generation | `done` | `0cc8f3b` | T6–T8; ignore disposed-row clicks |
| P3 | One-file Unstash dialog | `done` | — | T9–T13; never batch from row Unstash |
| P4 | One-path unstash write | `active` | — | T14–T16; git then window |

### Progress log (newest first, max ~15 lines)

- 2026-09-16 **stash-ui-v1 P3** done (SHA on this ship). **P4** active.
- 2026-09-16 **stash-ui-v1 P2** done `0cc8f3b`.
- 2026-09-16 **stash-ui-v1 P1** done `0d6b534`.
- 2026-09-16 Registered **stash-ui-v1**. P0 annex `9dd8a4b`.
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
- 2026-09-13 Parked **branch-sessions** (not a program). Concept [branch-sessions.md](./concept/branch-sessions.md).
- 2026-09-12 **runtime-v1 complete.** Annex [archive/runtime-v1](./plan/archive/runtime-v1/). P4 `8d021f9`.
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
