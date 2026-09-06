---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.33.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - plan/archive/github-v1/OOO.md
  - plan/archive/library-v2/OOO.md
  - plan/archive/pane-v1/OOO.md
  - plan/archive/work-v2/OOO.md
  - ../kit/rules/workboard.md
  - ../SECURITY.md
  - ../CHANGELOG.md
  - ../kit/RULES.md
last_updated: "2026-09-05"
---

# Workboard

**Updated:** 2026-09-05  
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

## Active program — none

No multi-phase program is `active`. Last program **github-v1** is complete (annex archived).

### Last program — github-v1 (complete)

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

- 2026-09-05 **github-v1 complete.** S3 Sign in (`3f55aab`); annex archived.
- 2026-09-05 **S3** GTK Sign in / Sign out (`3f55aab`). T12–T14.
- 2026-09-05 **S3** `active` — GTK Sign in / Sign out + live `GET /user`. T12–T14.
- 2026-09-05 **S2** libsecret + soup3 + SECURITY rewrite (`1c1559d`). T9–T11. Next was S3.
- 2026-09-05 **S2** `active` — libsecret + soup3 + SECURITY rewrite. T9–T11.
- 2026-09-05 **S1** device-flow protocol + `GET /user` (`a7906bc`). T1–T8. Next was S2.
- 2026-09-05 **S1** `active` — device-flow protocol + `GET /user` (mock HTTP). T1–T8.
- 2026-09-05 Registered **github-v1**. S0 annex + OAuth analysis + QA T1–T14 (`82b050d`). Next was S1.
- 2026-09-05 **library-v2 complete.** S2 Initiate Git (`f4895b3`); annex archived.
- 2026-09-05 **S2** Initiate Git + Name/Email autofill (`f4895b3`).
- 2026-09-05 **S1** Repositories vs Folders lists (`1315ea6`). Next was S2.
- 2026-09-05 Registered **library-v2**. S0 annex + OOO + QA T1–T12 (`8a12e24`). Next was S1.
- 2026-09-05 **pane-v1 complete.** S3 VTE (`3ab157b`); annex archived.
- 2026-09-05 **S3** VTE Tools tabs (`$SHELL` in the worktree).
- 2026-09-05 Tools chrome: pin, tabs, collapse on one bar (no Tools title).
- 2026-09-05 **S2** Tools pane tabs; last close hides. Next is S3 (VTE).
- 2026-09-05 **S1 fix** pin keeps width; unpin does not replay slide-out.
- 2026-09-05 **S1** right Tools pane overlay vs dock (F4). Next is S2 (tabs).
- 2026-09-05 Registered **pane-v1**. S0 annex + OOO + QA contracts (`3832083`). Next was S1.
- 2026-09-04 **work-v2 complete.** S2 switcher (`d8ad02f`); annex archived.
- 2026-09-04 **S1** unified width + `SidebarSlide` helpers (`9536e91`). Next is S2.
- 2026-09-04 Registered **work-v2**. S0 annex + OOO (`3bfc1b6`). Next is S1 (unified width helpers).
- 2026-09-04 **kit-upgrade-2.13 complete.** K3 CHANGELOG + archive (`f241d5d`).
- 2026-09-04 **K2** filled hub overlay (`5f10967`).
- 2026-09-04 **K1** portable kit 2.13.0 payload (`70ff9af`).
- 2026-09-04 **K0** annex + board (`9f75e06`).
- 2026-09-04 Registered **kit-upgrade-2.13**.
- 2026-09-02 **work-v1 complete.** W3 Conflicts wizard (`bcadca7`); annex archived.
- 2026-09-02 **W3** Conflicts wizard + auto-mode on open (`bcadca7`). work-v1 phases complete.
- 2026-09-02 **W3** `active` — Conflicts wizard under Changes; auto-mode on open.
- 2026-09-02 **W2** Changes Before/After (`fd530cb`). Next is W3.
- 2026-09-02 **W2** `active` — Changes rows → Before/After; composer on content bar.
- 2026-09-02 **W1** sidebar Changes/History dropdown (`1635823`). Next is W2.
- 2026-09-02 **W1** `active` — one split; Changes/History dropdown; remove HeaderBar cluster.
- 2026-09-02 **W0** worktree FileSides + `default_sidebar_mode` (`4cde197`). Next is W1.
- 2026-09-02 **W0** `active` — worktree/index FileSides + default sidebar mode.
- 2026-09-02 **work-v1 registered.** Dropdown Changes/History; Conflicts wizard under Changes. W0 next.
- 2026-09-02 **home-v1 complete.** H3 Close repository (`604f0a1`); annex archived.
- 2026-09-02 **H3** Close repository (`604f0a1`). home-v1 phases complete.
- 2026-09-02 **H2** hide Fetch/Push/F9/modes until a repo is open (`f55965f`).
- 2026-09-02 **H1c** overlay dropdown (`cddf97e`).
- 2026-09-02 **H1b** panel list order (`3d35496`).
- 2026-09-02 **H1** path button + repository panel (`38c8087`).
- 2026-08-27 **library-v1 complete.** P3 local needs-work (`7883afe`); annex archived.
- 2026-08-26 **modes-v2 complete.** F1 shipped (`166751b`); annex archived to `docs/plan/archive/modes-v2/`.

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
| github-v1 | 2026-09-05 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| library-v2 | 2026-09-05 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| pane-v1 | 2026-09-05 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| work-v2 | 2026-09-04 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) |
| kit-upgrade-2.13 | 2026-09-04 | [CHANGELOG.md](../CHANGELOG.md) · [kit/RULES.md](../kit/RULES.md) · [kit/UPGRADE.md](../kit/UPGRADE.md) |

---

## Not on this board

| Concern | Where |
|---------|--------|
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
