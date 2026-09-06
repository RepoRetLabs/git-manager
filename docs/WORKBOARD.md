---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.51.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - plan/push-v1/OOO.md
  - plan/archive/github-v3/OOO.md
  - plan/archive/github-v2/OOO.md
  - plan/archive/github-v1/OOO.md
  - plan/archive/library-v2/OOO.md
  - plan/archive/pane-v1/OOO.md
  - ../kit/rules/workboard.md
  - ../SECURITY.md
  - ../CHANGELOG.md
  - ../kit/RULES.md
last_updated: "2026-09-06"
---

# Workboard

**Updated:** 2026-09-06  
**Primary program:** push-v1  
**Optional annex:** [plan/push-v1/](./plan/push-v1/)  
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

## Active program — push-v1

Safe **Push**: fetch origin, compare HEAD to the upstream tip, pause if a push would not fast-forward, then offer Pull or Cancel. Standalone Fetch stays.

| Field | Value |
|-------|--------|
| **Goal** | One Push action that cannot overwrite remote commits |
| **L4 docs to update** | S2: CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY |
| **Optional annex** | [docs/plan/push-v1/](./plan/push-v1/) |
| **Smoke / gates** | S0 docs author checklist. S1–S2: fmt + kit clippy + `cargo audit` + `cargo test --all-targets` |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + QA contracts T1–T12 | `done` | `216fdf8` | Tracker: [push-v1/OOO.md](./plan/push-v1/OOO.md) |
| S1 | Classify HEAD vs upstream (even/ahead/behind/diverged) | `done` | `122c93d` | T1–T4; [s1.md](./plan/push-v1/s1.md) |
| S2 | Push diagnostic + Pull + SECURITY | `done` | — | T5–T12; [s2.md](./plan/push-v1/s2.md) |
| S3 | Pull from pause + SECURITY | `cancelled` | — | Merged into S2 so pause Pull is not a stub |

### Last program — github-v3 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + remaining feature map + QA T1–T17 | `done` | `da1cf4c` | Tracker: [archive/github-v3/OOO.md](./plan/archive/github-v3/OOO.md) |
| S1 | Open / compare / new PR in the browser | `done` | `fc51ccb` | T1–T7; [s1.md](./plan/archive/github-v3/s1.md) |
| S2 | Clone from GitHub (list + projects-grant jail) | `done` | `b9c214f` | T8–T10; [s2.md](./plan/archive/github-v3/s2.md) |
| S3 | Create GitHub repository | `done` | `2ee6123` | T11–T12; [s3.md](./plan/archive/github-v3/s3.md) |
| S4 | In-app pull requests | `done` | `1eaaae2` | T13–T14; [s4.md](./plan/archive/github-v3/s4.md) |
| S5 | In-app issues | `done` | `e09c090` | T15; [s5.md](./plan/archive/github-v3/s5.md) |
| S6 | OAuth token as git HTTPS | `done` | `ca9f3ea` | T16–T17; [s6.md](./plan/archive/github-v3/s6.md) |

### Prior program — github-v2 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + feature map + QA contracts T1–T15 | `done` | `1a0a055` | Tracker: [archive/github-v2/OOO.md](./plan/archive/github-v2/OOO.md) |
| S1 | `SidebarMode::GitHub` + neighbor/slide/live-target helpers | `done` | `3e025c9` | T1–T9; [s1.md](./plan/archive/github-v2/s1.md) |
| S2 | GTK GitHub page + content host + switchers + Ctrl step | `done` | `85f148a` | T10–T12; [s2.md](./plan/archive/github-v2/s2.md) |
| S3 | GitHub home (Sign in CTA, login, local remotes) | `done` | `99c93cd` | T13–T15; [s3.md](./plan/archive/github-v2/s3.md) |

### Prior program — github-v1 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + OOO + QA contracts T1–T14 | `done` | `82b050d` | Tracker: [archive/github-v1/OOO.md](./plan/archive/github-v1/OOO.md) |
| S1 | Device-flow protocol + `GET /user` (mock HTTP) | `done` | `a7906bc` | T1–T8; [s1.md](./plan/archive/github-v1/s1.md) |
| S2 | libsecret + soup3 + SECURITY rewrite | `done` | `1c1559d` | T9–T11; [s2.md](./plan/archive/github-v1/s2.md) |
| S3 | GTK Sign in / Sign out + live `GET /user` | `done` | `3f55aab` | T12–T14; [s3.md](./plan/archive/github-v1/s3.md) |

### Prior program — library-v2 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + OOO + QA contracts T1–T12 | `done` | `8a12e24` | Tracker: [archive/library-v2/OOO.md](./plan/archive/library-v2/OOO.md) |
| S1 | Repositories vs Folders lists; picker nav | `done` | `1315ea6` | T1–T6; [s1.md](./plan/archive/library-v2/s1.md) |
| S2 | Initiate Git + Name/Email dialog + GSettings autofill | `done` | `f4895b3` | T7–T12; [s2.md](./plan/archive/library-v2/s2.md) |

### Prior program — pane-v1 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + OOO + QA contracts | `done` | `3832083` | Tracker: [archive/pane-v1/OOO.md](./plan/archive/pane-v1/OOO.md) |
| S1 | Right OverlaySplitView; Temporary overlay vs Persistent dock; F4 | `done` | `1c1ebb3` | pin fix `6cd34eb` |
| S2 | AdwTabView tabs; last close hides pane | `done` | `c3c672e` | [s2.md](./plan/archive/pane-v1/s2.md) |
| S3 | VTE terminal + SECURITY + meson/Debian | `done` | `3ab157b` | [s3.md](./plan/archive/pane-v1/s3.md) |

### Prior program — work-v2 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + OOO + QA contracts | `done` | `3bfc1b6` | Tracker: [archive/work-v2/OOO.md](./plan/archive/work-v2/OOO.md) |
| S1 | Unified width + `SidebarSlide` helpers | `done` | `9536e91` | Both modes 240–300 / 0.27 |
| S2 | Switcher buttons + stack animation + L4 | `done` | `d8ad02f` | DropDown removed; G2–G3; L4 |

### Prior program — kit-upgrade-2.13 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| K0 | Register annex + focused merge inventory | `done` | `9f75e06` | Tracker: [archive/kit-upgrade-2.13/OOO.md](./plan/archive/kit-upgrade-2.13/OOO.md) |
| K1 | Merge portable `kit/` payload; restore cert-track overlay | `done` | `70ff9af` | files.md in; SETUP absent; cert pair still tracked |
| K2 | Overlay filled `kit/RULES.md`; baseline 2.13.0 | `done` | `5f10967` | files.md map row; commit-note Must; baseline 2.13.0 |
| K3 | Project CHANGELOG + docs-only verify + archive | `done` | `f241d5d` | One kit-upgrade note; annex archived |

### Prior program — work-v1 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| W0 | Worktree/index `FileSides` + `default_sidebar_mode` | `done` | `4cde197` | Tracker: [archive/work-v1/w0.md](./plan/archive/work-v1/w0.md) |
| W1 | One split; Changes/History dropdown; remove HeaderBar cluster | `done` | `1635823` | Tracker: [archive/work-v1/w1.md](./plan/archive/work-v1/w1.md) |
| W2 | Changes rows clickable → A/B; composer on content bar | `done` | `fd530cb` | Tracker: [archive/work-v1/w2.md](./plan/archive/work-v1/w2.md) |
| W3 | Conflicts wizard under Changes; auto-mode on repo open | `done` | `bcadca7` | Tracker: [archive/work-v1/w3.md](./plan/archive/work-v1/w3.md) |

### Prior program — home-v1 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| H1 | Path button + repository panel | `done` | `38c8087` | Tracker: [archive/home-v1/h1.md](./plan/archive/home-v1/h1.md) |
| H1b | Panel: no recents section; last-opened then mtime; Choose Folder at bottom | `done` | `3d35496` | Tracker: [archive/home-v1/h1b.md](./plan/archive/home-v1/h1b.md) |
| H1c | Overlay dropdown: no canvas shift; 90% window height; width = path button | `done` | `cddf97e` | Tracker: [archive/home-v1/h1c.md](./plan/archive/home-v1/h1c.md) |
| H2 | Hide Fetch/Push/F9/modes until a repo is open | `done` | `f55965f` | Tracker: [archive/home-v1/h2.md](./plan/archive/home-v1/h2.md) |
| H3 | Close repository returns to empty canvas; panel stays | `done` | `604f0a1` | Tracker: [archive/home-v1/h3.md](./plan/archive/home-v1/h3.md) |

### Prior program — library-v1 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0 | Projects-folder grant (GSettings + Preferences + honest copy) | `done` | `b2b0c18` | Tracker: [archive/library-v1/p0.md](./plan/archive/library-v1/p0.md) |
| P1 | `list_worktrees_under` + path jail after canonicalize | `done` | `641a56a` | Tracker: [archive/library-v1/p1.md](./plan/archive/library-v1/p1.md) |
| P2 | In-app explorer (worktree rows, real paths) | `done` | `2a194d8` | Tracker: [archive/library-v1/p2.md](./plan/archive/library-v1/p2.md) |
| P3 | Visible-row local needs-work; no fetch | `done` | `7883afe` | Tracker: [archive/library-v1/p3.md](./plan/archive/library-v1/p3.md) |

### Progress log (newest first, max ~15 lines)

- 2026-09-06 **S2** Push diagnostic + Pull (T5–T12).
- 2026-09-06 **S1** Classify HEAD vs upstream (T1–T4) (`122c93d`).
- 2026-09-06 **push-v1** merged S3 into S2 (Pull + SECURITY with diagnostic fetch).
- 2026-09-06 Registered **push-v1**. S0 safe-Push map + QA T1–T12 (`216fdf8`).
- 2026-09-05 **github-v3 complete.** S6 OAuth as git HTTPS (`ca9f3ea`); annex archived.
- 2026-09-05 **S6** OAuth as git HTTPS (T16–T17) (`ca9f3ea`).
- 2026-09-05 **S5** In-app issues (T15) (`e09c090`).
- 2026-09-05 **S4** In-app pull requests (T13–T14) (`1eaaae2`).
- 2026-09-05 **S3** Create GitHub repository (T11–T12) (`2ee6123`).
- 2026-09-05 **S2** Clone from GitHub (list + grant jail, T8–T10) (`b9c214f`).
- 2026-09-05 **S1** Open / Compare / Open pull request in the browser (T1–T7) (`fc51ccb`).
- 2026-09-05 Registered **github-v3**. S0 remaining GitHub feature map + QA T1–T17 (`da1cf4c`).
- 2026-09-05 **github-v2 complete.** S3 home (`99c93cd`); annex archived.
- 2026-09-05 **S3** GitHub home (T13–T15) (`99c93cd`).
- 2026-09-05 **S2** GitHub GTK page + switchers + Ctrl step (T10–T12) (`85f148a`).
- 2026-09-05 **S1** GitHub mode helpers (T1–T9) (`3e025c9`).
- 2026-09-05 Registered **github-v2**. S0 annex + GitHub-above-Changes shell + QA T1–T15 (`1a0a055`).
- 2026-09-05 **github-v1 complete.** S3 Sign in (`3f55aab`); annex archived.
- 2026-09-05 Registered **github-v1**. S0 annex + OAuth analysis + QA T1–T14 (`82b050d`).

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
| github-v3 | 2026-09-05 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| github-v2 | 2026-09-05 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| github-v1 | 2026-09-05 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| library-v2 | 2026-09-05 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| pane-v1 | 2026-09-05 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |

---

## Not on this board

| Concern | Where |
|---------|--------|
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
