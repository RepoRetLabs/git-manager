---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.70.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - plan/repo-v3/OOO.md
  - plan/archive/repo-v2/OOO.md
  - plan/archive/repo-v1/OOO.md
  - ../kit/rules/workboard.md
  - ../SECURITY.md
  - ../CHANGELOG.md
  - ../kit/RULES.md
last_updated: "2026-09-06"
---

# Workboard

**Updated:** 2026-09-06  
**Primary program:** repo-v3  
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

## Active program — repo-v3

**Goal:** Repository chrome: History last on Commits, New file/folder/trash on their own row, unchanged Repository\|Commits tabs, jailed tree context menu.  
**L4 docs to update:** CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)`  
**Optional annex:** [docs/plan/repo-v3/](./plan/repo-v3/)  
**Gates:** author checklist (S0); S1–S2 `cargo fmt --check`, kit clippy, `cargo test --all-targets`, `cargo audit`

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + evaluation + QA T1–T10 | `done` | `302519c` | Tracker: [repo-v3/OOO.md](./plan/repo-v3/OOO.md) |
| S1 | History last + tree-action row | `done` | `fb98087` | T1–T4; [s1.md](./plan/repo-v3/s1.md) |
| S2 | Right-click context menu | `done` | — | T5–T10; [s2.md](./plan/repo-v3/s2.md) |

### Last program — repo-v2 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + evaluation + QA T1–T20 | `done` | `63483e4` | Tracker: [archive/repo-v2/OOO.md](./plan/archive/repo-v2/OOO.md) |
| S1 | Accent highlight + pointer click | `done` | `5bcf631` | T1–T5; [s1.md](./plan/archive/repo-v2/s1.md) |
| S2 | Single-pane file + display path | `done` | `fb2369a` | T6–T10; [s2.md](./plan/archive/repo-v2/s2.md) |
| S3 | Edit + undo/redo + Save | `done` | `6757238` | T11–T16; [s3.md](./plan/archive/repo-v2/s3.md) |
| S4 | Find/Replace | `done` | `1c094bb` | T17–T20; [s4.md](./plan/archive/repo-v2/s4.md) |

### Prior program — repo-v1 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + QA T1–T16 | `done` | `358705a` | Tracker: [archive/repo-v1/OOO.md](./plan/archive/repo-v1/OOO.md) |
| S1 | Hybrid shell + jailed file tree | `done` | `6e6c3a5` | T1–T16; [s1.md](./plan/archive/repo-v1/s1.md) |

### Prior program — library-v4 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + QA T1–T6 | `done` | `bb3b179` | Tracker: [archive/library-v4/OOO.md](./plan/archive/library-v4/OOO.md) |
| S1 | Expander + skip remotes + visibility=all | `done` | `020c9cb` | T1–T6; [s1.md](./plan/archive/library-v4/s1.md) |

### Progress log (newest first, max ~15 lines)

- 2026-09-06 **S2** Repository tree right-click menu (T5–T10).
- 2026-09-06 **S1** History last on Commits + tree-action row (T1–T4) (`fb98087`).
- 2026-09-06 Registered **repo-v3**. S0 Repository chrome map + QA T1–T10 (`302519c`).
- 2026-09-06 **repo-v2 complete.** S4 Find/Replace (`1c094bb`); annex archived.
- 2026-09-06 **S4** Repository Find/Replace (T17–T20) (`1c094bb`).
- 2026-09-06 **S3** Repository edit + undo + jailed Save (T11–T16) (`6757238`).
- 2026-09-06 **S2** Repository single-pane file + display path (T6–T10) (`fb2369a`).
- 2026-09-06 **S1** Repository tree accent + pointer click (T1–T5) (`5bcf631`).
- 2026-09-06 Registered **repo-v2**. S0 Repository editor map + QA T1–T20 (`63483e4`).
- 2026-09-06 **repo-v1 complete.** S1 Repository \| Commits hybrid (`6e6c3a5`); annex archived.
- 2026-09-06 **S1** Repository \| Commits hybrid + jailed file tree (T1–T16) (`6e6c3a5`).
- 2026-09-06 Registered **repo-v1**. S0 Repository \| Commits hybrid + QA T1–T16 (`358705a`).
- 2026-09-06 **library-v4 complete.** S1 GitHub expander (`020c9cb`); annex archived.
- 2026-09-06 **S1** GitHub expander + skip remotes + visibility=all (T1–T6) (`020c9cb`).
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
| repo-v2 | 2026-09-06 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| repo-v1 | 2026-09-06 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| library-v4 | 2026-09-06 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| library-v3 | 2026-09-06 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| push-v1 | 2026-09-06 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |

---

## Not on this board

| Concern | Where |
|---------|--------|
| Repository chrome (History slot, action row, context menu) | [repo-v3](./plan/repo-v3/) (open annex) |
| Repository file editor | [repo-v2](./plan/archive/repo-v2/) (archived) |
| Repository \| Commits hybrid | [repo-v1](./plan/archive/repo-v1/) (archived) |
| Ctrl+O GitHub expander | [library-v4](./plan/archive/library-v4/) (archived) |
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
