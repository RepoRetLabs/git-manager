---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.234.0"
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
last_updated: "2026-09-18"
---

# Workboard

**Updated:** 2026-09-18  
**Primary program:** history-list-v1  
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

## Active program — history-list-v1

| Field | Value |
|-------|--------|
| **Goal** | History tab: windowed expander rows, paged `git log` walk, cheaper View all; accordion and Restore unchanged |
| **L4 docs to update** | [CLI-GUIDE.md](../CLI-GUIDE.md) History paragraph; [CHANGELOG.md](../CHANGELOG.md); git/window READMEs if public names ship; [SECURITY.md](../SECURITY.md) only if Writes/network change (not planned) |
| **Optional annex** | [docs/plan/history-list-v1/](./plan/history-list-v1/) |
| **Smoke / gates** | P0: author checklist. P1–P4: `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` (not Domain A/B). Python skip |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0 | Open annex | `done` | `413ac87` | Board + OOO; no `.rs` |
| P1 | Paged git walk + View-all oid membership | `done` | `ea5408f` | T1–T8, T19, T22; unbounded helpers stay |
| P2 | Windowed ExpanderRow projection | `done` | `74649be` | T9–T13; stored index is cursor truth |
| P3 | Worker + append pages | `done` | `423377c` | T14–T17, T20; first paint is a page |
| P4 | Live-refresh identity | `done` | — | T18; skip `remove_all` when oid prefix matches |

### Progress log (newest first, max ~15 lines)

- 2026-09-18 **history-list-v1 P4** done (this commit). Program complete next.
- 2026-09-18 **history-list-v1 P3** done `423377c`. P4 next.
- 2026-09-18 **history-list-v1 P2** done `74649be`. P3 next.
- 2026-09-18 **history-list-v1 P1** done `ea5408f`. P2 next.
- 2026-09-18 Registered **history-list-v1**. P0 annex `413ac87`. P1 next.
- 2026-09-16 **stash-ui-v1 complete.** Annex [archive/stash-ui-v1](./plan/archive/stash-ui-v1/). P4 git `7de816b` + window (this ship).
- 2026-09-16 **stash-ui-v1 P3** done `9987207`.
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

---

## Deferred

| ID | Note |
|----|------|
| history-listview | `GtkListView` History host — only if history-list-v1 G2+G5 still fail after P3. Do not start in this program |
| branch-sessions | Parked 2026-09-13. Worktree-as-branch-session + Grok continuity. Concept [branch-sessions.md](./concept/branch-sessions.md). Do not start code until a program is registered |
| fetch-push | Absorbed by modes-v2 **M3** (`3741190`) |
| files-git-open | Absorbed by modes-v2 **F1** (`166751b`). Do not default-handle `inode/directory` |
| official-NEW | Debian NEW / mentors — after a honest `.deb` |

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| stash-ui-v1 | 2026-09-16 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/stash-ui-v1](./plan/archive/stash-ui-v1/) |
| local-v1 | 2026-09-13 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/local-v1](./plan/archive/local-v1/) |
| runtime-v1 | 2026-09-12 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/runtime-v1](./plan/archive/runtime-v1/) |
| md-v3 | 2026-09-11 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` · annex [archive/md-v3](./plan/archive/md-v3/) |
| quality-v1 | 2026-09-11 | [src/README.md](../src/README.md) · [src-map](./project_build/src-map.md) · annex [archive/quality-v1](./plan/archive/quality-v1/) |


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
