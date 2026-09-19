---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.241.0"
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
last_updated: "2026-09-19"
---

# Workboard

**Updated:** 2026-09-19  
**Primary program:** github-publish-v1  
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

## Active program — github-publish-v1

| Field | Value |
|-------|--------|
| **Goal** | Dynamic Push: create the GitHub repository when this worktree has no matching remote, then push; express one-dialog create |
| **L4 docs to update** | S3: CLI-GUIDE · SECURITY · CHANGELOG · `src/github/README.md` |
| **Optional annex** | [docs/plan/github-publish-v1/](./plan/github-publish-v1/) |
| **Smoke / gates** | S0 docs author checklist. S1–S3: `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Annex + QA T1–T19 | `done` | `b83d3d8` | Plan only |
| S1 | PublishNeed classify | `done` | `a9d9dce` | Pure; no GTK/network. T1–T6 |
| S2 | Create JSON body | `done` | — | description + `auto_init: false`. T7–T8. SHA on this commit |
| S3 | Dynamic Push + express dialog | `open` | — | Create-and-push; L4+SECURITY. T9–T19 |

### Progress log (newest first, max ~15 lines)

- 2026-09-19 **github-publish-v1 S2** create JSON description + T7–T8 (this ship). S3 next.
- 2026-09-19 **github-publish-v1 S1** `PublishNeed` + T1–T6 `a9d9dce`.
- 2026-09-19 Registered **github-publish-v1**. S0 annex + T1–T19 `b83d3d8`.
- 2026-09-18 **kit-hygiene-v1 complete.** Portable cert gitignore `e5ac981`; package 0.3.0 + Unstash L4 + `data/README.md` (this ship).
- 2026-09-18 **kit-hygiene-v1 P1** portable cert gitignore restored; hub overlay kept (`e5ac981`).
- 2026-09-18 Registered **kit-hygiene-v1**. P0 `735496a`. No annex.
- 2026-09-18 **history-list-v1 complete.** Annex [archive/history-list-v1](./plan/archive/history-list-v1/).
- 2026-09-16 **stash-ui-v1 complete.** Annex [archive/stash-ui-v1](./plan/archive/stash-ui-v1/).
- 2026-09-13 **local-v1 complete.** Annex [archive/local-v1](./plan/archive/local-v1/).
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
| publish-kit-2.14.0 | In-tree kit payload is 2.14.0 (`files.md` 1.1.0); GitHub `shainemeister/repo-kit` main is 2.13.0. Publish 2.14.0 there as a **kit** release, not in this program |

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| kit-hygiene-v1 | 2026-09-18 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [kit/RULES.md](../kit/RULES.md) · [data/README.md](../data/README.md) |
| history-list-v1 | 2026-09-18 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/history-list-v1](./plan/archive/history-list-v1/) |
| stash-ui-v1 | 2026-09-16 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/stash-ui-v1](./plan/archive/stash-ui-v1/) |
| local-v1 | 2026-09-13 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/local-v1](./plan/archive/local-v1/) |
| runtime-v1 | 2026-09-12 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/runtime-v1](./plan/archive/runtime-v1/) |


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
