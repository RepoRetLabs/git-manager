---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.256.0"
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
**Primary program:** library-github-pulse-v1  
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

## Active program — Ctrl+O GitHub-mark pulse

| Field | Value |
|-------|--------|
| **Goal** | Opening Ctrl+O, a worker checks local Pull/Push need and pulses GitHub marks in the system accent |
| **L4 docs to update** | [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · [CHANGELOG.md](../CHANGELOG.md) |
| **Optional annex** | [plan/library-github-pulse-v1](./plan/library-github-pulse-v1/) |
| **Smoke / gates** | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + board | `done` | `9a58cdf` | No product Rust |
| S1 | Helper, CSS pulse, paint, tests, L4 | `active` | — | T1–T5; no sockets on picker open |

### Progress log (newest first, max ~15 lines)

- 2026-09-20 **library-github-pulse-v1 S0** annex + board. `9a58cdf`. S1 is active.
- 2026-09-20 Registered **library-github-pulse-v1**. S0 is active.
- 2026-09-20 **library-v5 complete.** Ctrl+O GitHub catalog button. S0 `23e3ce6`, S1 `7ea8d8f`, S2–S3 `5c29a30`. Archive this ship.
- 2026-09-20 **library-v5 S2–S3** heading GitHub button + catalog dialog. `5c29a30`.
- 2026-09-20 **library-v5 S1** catalog helpers + FirstEnter comments. `7ea8d8f`.
- 2026-09-20 Registered **library-v5**. S0 annex `23e3ce6`; S1 was active.
- 2026-09-20 **warn-hygiene-v1 complete.** P5 archive. P0 `74c548e`, P1 `a9cba77`, P2 `ea7a184`, P3 `ff2a228`, P4 `ecf6e85`. P5 SHA —.
- 2026-09-20 **warn-hygiene-v1 P4** SECURITY: GUI does not POST refresh. `ecf6e85`.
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
| library-v5 | 2026-09-20 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/library-v5](./plan/archive/library-v5/) |
| warn-hygiene-v1 | 2026-09-20 | [CHANGELOG.md](../CHANGELOG.md) · [SECURITY.md](../SECURITY.md) · annex [archive/warn-hygiene-v1](./plan/archive/warn-hygiene-v1/) |
| github-about-cache-v1 | 2026-09-19 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · [git-mgr-dir.md](./project_build/git-mgr-dir.md) |
| github-account-about-v1 | 2026-09-19 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) |
| github-publish-v1 | 2026-09-19 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/github-publish-v1](./plan/archive/github-publish-v1/) |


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
