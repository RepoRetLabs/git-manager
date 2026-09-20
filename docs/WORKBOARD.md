---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.249.0"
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
last_updated: "2026-09-20"
---

# Workboard

**Updated:** 2026-09-20  
**Primary program:** warn-hygiene-v1  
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

## Active program — warn-hygiene-v1

| Field | Value |
|-------|--------|
| **Goal** | Cut `git-mgr` release unused warnings without deleting tests or trust catalogs; keep Domain A/B green |
| **L4 docs to update** | [CHANGELOG.md](../CHANGELOG.md); [SECURITY.md](../SECURITY.md) only if token refresh is promised |
| **Optional annex** | [docs/plan/warn-hygiene-v1/](./plan/warn-hygiene-v1/) |
| **Smoke / gates** | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` (git2 unsound warnings allowed). Not Domain A/B: rustc unused count |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0 | Lock warning classes I/T/K/U + annex | `done` | `74c548e` | Classes locked |
| P1 | Unused imports + cfg(test) re-exports tests reach via `super::` | `done` | `a9cba77` | Class I gone |
| P2 | `#[cfg(test)]` test-only helpers on the same leaf | `done` | `ea7a184` | 12 class K remained |
| P3 | Keep-set allows (deny-list enums, GTK holds, refresh API) | `done` | `ff2a228` | Release unused 0 |
| P4 | Security follow-through; GUI token refresh stays deferred | `done` | — | Parent fills SHA on next board edit |
| P5 | Verify + archive annex | `active` | — | T1–T4, T18–T19 |

### Progress log (newest first, max ~15 lines)

- 2026-09-20 **warn-hygiene-v1 P4** SECURITY: GUI does not POST refresh. P5 `active`.
- 2026-09-20 **warn-hygiene-v1 P3** keep-set allows `ff2a228`; release unused 0.
- 2026-09-20 **warn-hygiene-v1 P2** cfg(test) class T helpers `ea7a184`.
- 2026-09-20 **warn-hygiene-v1 P1** unused imports + cfg(test) re-exports `a9cba77`.
- 2026-09-20 Registered **warn-hygiene-v1**. P0 annex + classes I/T/K/U `74c548e`.
- 2026-09-19 **github-about-cache-v1 complete.** `.git-mgr/github/about.json`; About GET off the UI thread (this ship).
- 2026-09-19 **github-account-about-v1 complete.** Slide-down About + Stars/Watching/Forks; half-size mark.
- 2026-09-19 **github-publish-v1 complete.** Dynamic Push Create-and-push; annex [archive/github-publish-v1](./plan/archive/github-publish-v1/).
- 2026-09-19 **github-publish-v1 S2** create JSON description + T7–T8 `6ba45b9`.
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
| github-token-refresh | GUI does not POST `grant_type=refresh_token`; expired access tokens need Sign in again. Own program if that is not enough. Do not start in warn-hygiene-v1 |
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
| github-about-cache-v1 | 2026-09-19 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · [git-mgr-dir.md](./project_build/git-mgr-dir.md) |
| github-account-about-v1 | 2026-09-19 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) |
| github-publish-v1 | 2026-09-19 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/github-publish-v1](./plan/archive/github-publish-v1/) |
| kit-hygiene-v1 | 2026-09-18 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [kit/RULES.md](../kit/RULES.md) · [data/README.md](../data/README.md) |
| history-list-v1 | 2026-09-18 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/history-list-v1](./plan/archive/history-list-v1/) |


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
