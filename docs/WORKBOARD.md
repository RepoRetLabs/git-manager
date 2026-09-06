---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.57.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - plan/library-v4/OOO.md
  - plan/archive/library-v3/OOO.md
  - plan/archive/push-v1/OOO.md
  - plan/archive/github-v3/OOO.md
  - plan/archive/library-v2/OOO.md
  - ../kit/rules/workboard.md
  - ../SECURITY.md
  - ../CHANGELOG.md
  - ../kit/RULES.md
last_updated: "2026-09-06"
---

# Workboard

**Updated:** 2026-09-06  
**Primary program:** library-v4  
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

## Active program — library-v4

Collapsed Ctrl+O GitHub expander, no remotes until expand, list private repos.

| Field | Value |
|-------|--------|
| **Goal** | Fast Ctrl+O; GitHub group collapsed until expand; `GET /user/repos` includes private |
| **L4 docs to update** | S1: CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY |
| **Optional annex** | [docs/plan/library-v4/](./plan/library-v4/) |
| **Smoke / gates** | S0: author checklist. S1: `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets`. Python skip |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + QA T1–T6 | `done` | `bb3b179` | Tracker: [library-v4/OOO.md](./plan/library-v4/OOO.md) |
| S1 | Expander + skip remotes + visibility=all | `done` | — | T1–T6; [s1.md](./plan/library-v4/s1.md) |

### Last program — library-v3 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + QA contracts T1–T12 | `done` | `a3fb49e` | Tracker: [archive/library-v3/OOO.md](./plan/archive/library-v3/OOO.md) |
| S1 | Match cloned remotes to GitHub list (partition) | `done` | `d6ad851` | T1–T8; [s1.md](./plan/archive/library-v3/s1.md) |
| S2 | Picker indicator + GitHub group + clone + SECURITY | `done` | `55b4f59` | T9–T12; [s2.md](./plan/archive/library-v3/s2.md) |

### Progress log (newest first, max ~15 lines)

- 2026-09-06 **S1** GitHub expander + skip remotes + visibility=all (T1–T6).
- 2026-09-06 Registered **library-v4**. S0 collapsed GitHub expander + private list + QA T1–T6 (`bb3b179`).
- 2026-09-06 **library-v3 complete.** S2 Ctrl+O GitHub group (`55b4f59`); annex archived.
- 2026-09-06 **S2** Picker GitHub indicator + uncloned group + clone (T9–T12) (`55b4f59`).
- 2026-09-06 **S1** Match cloned remotes to GitHub list (T1–T8) (`d6ad851`).
- 2026-09-06 Registered **library-v3**. S0 Ctrl+O GitHub match map + QA T1–T12 (`a3fb49e`).
- 2026-09-06 **push-v1 complete.** S2 Push diagnostic + Pull (`f37b7c4`); annex archived.
- 2026-09-06 **S2** Push diagnostic + Pull (T5–T12) (`f37b7c4`).
- 2026-09-06 **S1** Classify HEAD vs upstream (T1–T4) (`122c93d`).
- 2026-09-06 **push-v1** merged S3 into S2 (Pull + SECURITY with diagnostic fetch).
- 2026-09-06 Registered **push-v1**. S0 safe-Push map + QA T1–T12 (`216fdf8`).
- 2026-09-05 **github-v3 complete.** S6 OAuth as git HTTPS (`ca9f3ea`); annex archived.
- 2026-09-05 **S6** OAuth as git HTTPS (T16–T17) (`ca9f3ea`).
- 2026-09-05 **S5** In-app issues (T15) (`e09c090`).
- 2026-09-05 **S4** In-app pull requests (T13–T14) (`1eaaae2`).
- 2026-09-05 **S3** Create GitHub repository (T11–T12) (`2ee6123`).
- 2026-09-05 **S2** Clone from GitHub (list + grant jail, T8–T10) (`b9c214f`).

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
| library-v3 | 2026-09-06 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| push-v1 | 2026-09-06 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| github-v3 | 2026-09-05 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| github-v2 | 2026-09-05 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| github-v1 | 2026-09-05 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |

---

## Not on this board

| Concern | Where |
|---------|--------|
| Ctrl+O GitHub match | [library-v3](./plan/archive/library-v3/) (archived) |
| Safe Push (fetch then pause Pull) | [push-v1](./plan/archive/push-v1/) (archived) |
| GitHub workspace features | [github-v3](./plan/archive/github-v3/) (archived) |
| GitHub workspace (mode above Changes) | [github-v2](./plan/archive/github-v2/) (archived) |
| GitHub Sign in | [github-v1](./plan/archive/github-v1/) (archived) |
| repo-kit upgrade 2.8.2 → 2.13.0 | [kit-upgrade-2.13](./plan/archive/kit-upgrade-2.13/) (archived) |
| Right tools pane | [pane-v1](./plan/archive/pane-v1/) (archived) |
| Unified Changes/History switcher | [work-v2](./plan/archive/work-v2/) (archived) |
| Sidebar Changes/History dropdown + Conflicts wizard | [work-v1](./plan/archive/work-v1/) (archived) |
| Path button / repository panel | [home-v1](./plan/archive/home-v1/) (archived) |
| Architecture / stack | [docs/concept/PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) |
| Shipped contracts | Authority-map L4 (`SECURITY.md`, `kit/RULES.md`, …) |
| Deep phase history | `docs/plan/archive/` (foundations-v1 still in `docs/plan/foundations-v1/`) |
| Shipped hunk-separator diagnosis | [preview-hunk-separators.md](./plan/foundations-v1/preview-hunk-separators.md) — not remaining work |
| Ctrl+O folders / Initiate Git | [library-v2](./plan/archive/library-v2/) (archived) |
| Worktree library (archived) | [library-v1](./plan/archive/library-v1/) |
| Three-mode product (archived) | [modes-v2](./plan/archive/modes-v2/) |
| Foundations v1 archaeology | [foundations-v1](./plan/foundations-v1/) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Multi-phase policy | [kit/rules/workboard.md](../kit/rules/workboard.md) |
