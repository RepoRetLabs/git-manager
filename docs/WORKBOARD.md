---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.170.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - plan/nav-v1/OOO.md
  - plan/archive/md-v2/OOO.md
  - plan/archive/md-v1/OOO.md
  - ../kit/rules/workboard.md
  - ../SECURITY.md
  - ../CHANGELOG.md
  - ../kit/RULES.md
last_updated: "2026-09-08"
---

# Workboard

**Updated:** 2026-09-08  
**Primary program:** nav-v1  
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

## Active program — nav-v1

**Goal:** Unify the left pane into **Files \| GitHub \| History** tabs (History as a tab; GitHub section parked; Commits relabeled GitHub; no Ctrl+Up/Down).  
**L4 on ship:** CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` · SECURITY (if GitHub-mode-enter copy moves)  
**Optional annex:** [docs/plan/nav-v1/](./plan/nav-v1/)  
**Gates:** `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit`; certification pre/post on S1.

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + parked GitHub inventory + QA T1–T16 | `done` | `f524101` | Tracker: [nav-v1/OOO.md](./plan/nav-v1/OOO.md) |
| S1 | Files \| GitHub \| History tabs; drop GitHub section and Ctrl+Up/Down | `done` | — | T1–T16; [s1.md](./plan/nav-v1/s1.md) |

### Last program — md-v2 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + evaluation + QA T1–T20 | `done` | `aafe694` | Tracker: [archive/md-v2/OOO.md](./plan/archive/md-v2/OOO.md) |
| S1 | GFM table IR (`ENABLE_TABLES`) | `done` | `a25afd8` | T1–T8; [s1.md](./plan/archive/md-v2/s1.md) |
| S2 | Heading underlines + inline code chips | `done` | `b0d4729` | T9–T14; [s2.md](./plan/archive/md-v2/s2.md) |
| S3 | Fence pre-panel + table Grid | `done` | `9021f4a` | T15–T20; [s3.md](./plan/archive/md-v2/s3.md) |

### Prior program — md-v1 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + evaluation + QA T1–T20 | `done` | `5e07196` | Tracker: [archive/md-v1/OOO.md](./plan/archive/md-v1/OOO.md) |
| S1 | Parser IR (`pulldown-cmark` 0.10; drop HTML) | `done` | `202f1f9` | T1–T8; [s1.md](./plan/archive/md-v1/s1.md) |
| S2 | Preview page + Preview/Source toggle | `done` | `1f545c2` | T9–T16; [s2.md](./plan/archive/md-v1/s2.md) |
| S3 | Fenced code + jailed local images | `done` | `01e7d2e` | T17–T20; [s3.md](./plan/archive/md-v1/s3.md) |

### Prior program — repo-v6 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + evaluation + QA T1–T10 | `done` | `a736339` | Tracker: [archive/repo-v6/OOO.md](./plan/archive/repo-v6/OOO.md) |
| S1 | Prefix glob while typing | `done` | `2c351dd` | T1–T4; [s1.md](./plan/archive/repo-v6/s1.md) |
| S2 | Expand All / Collapse All; no auto-expand | `done` | `2469cc6` | T5–T10; [s2.md](./plan/archive/repo-v6/s2.md) |

### Prior program — repo-v5 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + evaluation + QA T1–T12 | `done` | `4ee28d5` | Tracker: [archive/repo-v5/OOO.md](./plan/archive/repo-v5/OOO.md) |
| S1 | File index + match/filter rows | `done` | `03cec0d` | T1–T8; [s1.md](./plan/archive/repo-v5/s1.md) |
| S2 | SearchEntry left of tree action icons | `done` | `2fd6877` | T9–T12; [s2.md](./plan/archive/repo-v5/s2.md) |

### Prior program — pane-v2 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + evaluation + QA T1–T10 | `done` | `c0d3e9f` | Tracker: [archive/pane-v2/OOO.md](./plan/archive/pane-v2/OOO.md) |
| S1 | File-view spring matches overlay | `done` | `fff6f18` | T1–T4; [s1.md](./plan/archive/pane-v2/s1.md) |
| S2 | Editor input under overlay | `done` | `171804d` | T5–T8; [s2.md](./plan/archive/pane-v2/s2.md) |
| S3 | No overlay drop shadow | `done` | `bd83e3d` | T9–T10; [s3.md](./plan/archive/pane-v2/s3.md) |

### Prior program — repo-v4 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + evaluation + QA T1–T16 | `done` | `e2e357a` | Tracker: [archive/repo-v4/OOO.md](./plan/archive/repo-v4/OOO.md) |
| S1 | Menu host outside scroll | `done` | `f38c6ff` | T1–T4; [s1.md](./plan/archive/repo-v4/s1.md) |
| S2 | Rename + F2 | `done` | `d0791ae` | T5–T9; [s2.md](./plan/archive/repo-v4/s2.md) |
| S3 | New file/folder accels | `done` | `f5b8d92` | T10–T13; [s3.md](./plan/archive/repo-v4/s3.md) |
| S4 | Tools content slide | `done` | `610ffbb` | T14–T16; [s4.md](./plan/archive/repo-v4/s4.md) |

### Prior program — repo-v3 (complete)

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + evaluation + QA T1–T10 | `done` | `302519c` | Tracker: [archive/repo-v3/OOO.md](./plan/archive/repo-v3/OOO.md) |
| S1 | History last + tree-action row | `done` | `fb98087` | T1–T4; [s1.md](./plan/archive/repo-v3/s1.md) |
| S2 | Right-click context menu | `done` | `a1754b4` | T5–T10; [s2.md](./plan/archive/repo-v3/s2.md) |

### Prior program — repo-v2 (complete)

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

- 2026-09-08 **S1** Files \| GitHub \| History tabs; GitHub section parked; no Ctrl+Up/Down.
- 2026-09-08 Registered **nav-v1**. S0 Files \| GitHub \| History + parked GitHub inventory + QA T1–T16 (`f524101`).
- 2026-09-08 **md-v2 complete.** Annex archived.
- 2026-09-08 Viewer/Split/Editor hover chip right-aligns so Editor is not clipped (T80).
- 2026-09-08 File header vertical pad matches Repository | Commits tab bar (T79).
- 2026-09-08 Discard fans over the path; chip track PRELIGHT shows Discard (T78).
- 2026-09-08 Typing calls sync_dirty; PRELIGHT fans Discard; GTK parses file-actions CSS (T76–T77).
- 2026-09-08 File-actions CSS uses GTK min-width only; no max-width/overflow/:has (T75).
- 2026-09-08 Dirty Save/Discard button enter sets file-actions-expanded (T74).
- 2026-09-08 Dirty Save button hover opens adjacent Discard (T73).
- 2026-09-08 Dirty Save hover fans Discard again via contains_pointer (T72).
- 2026-09-08 Inactive Save hover does not animate Discard; hover requires dirty (T71).
- 2026-09-08 Save/Discard hover chip is opaque and stacks above the path (T70).
- 2026-09-08 Compact Save 24px path pad uses sizer `set_margin_end` (T66).
- 2026-09-08 Discard hover grows the Save slot so the path shifts right; button hover fills are opaque (T69).
- 2026-09-08 Save/Discard share the Viewer-mode track; dirty Save is accent, Discard is destructive red (T68).
- 2026-09-08 Dirty Save/Discard fan-out uses one paper chip; Discard is error-red `edit-clear-all-symbolic` (T67).
- 2026-09-08 Save compact pad is even; Discard hover only when dirty (T66).
- 2026-09-08 Save sits left of the path; hover fans out Discard (T65).
- 2026-09-08 Mode slider fans out from center over the header (T64).
- 2026-09-08 Markdown mode icons are a compact slider that fans out on hover (T63).
- 2026-09-08 Viewer pane fills with document paper so Split tuck is not transparent (T62).
- 2026-09-08 Closing Tools after covering Split restores Split; Editor slides out with the overlay (T61).
- 2026-09-08 Tools-from-Split header uses the Editor/Viewer PreviewSlideLayout inset (T60).
- 2026-09-08 Tools-from-Split keeps Viewer/Editor mode icons live; header inset tracks the overlay clip (T60).
- 2026-09-08 Tools-from-Split Editor restacks in front of Viewer without collapsing the tuck (T59).
- 2026-09-08 Tools-from-Split selects Viewer in the header without a layout switch (T58).
- 2026-09-08 Split Tools inset keeps Viewer / Split / Editor header buttons visible (T57).
- 2026-09-08 Markdown Editor-only keeps wrap during the Tools inset (T56).
- 2026-09-08 Tools overlay keeps Editor-only markdown in Editor (T55).
- 2026-09-07 **S3** Fence chrome and table Grid (T15–T20) (`9021f4a`); archive next.
- 2026-09-07 **S2** Heading underlines and inline code chips (T9–T14) (`b0d4729`).
- 2026-09-07 **S1** GFM table IR (T1–T8) (`a25afd8`).
- 2026-09-07 Registered **md-v2**. S0 Preview typography + GFM tables + QA T1–T20 (`aafe694`).
- 2026-09-07 **md-v1 complete.** S3 fences and jailed images (`01e7d2e`); annex archived.
- 2026-09-07 **S3** Markdown fences and jailed images (T17–T20) (`01e7d2e`).
- 2026-09-07 **S2** Markdown Preview/Source (T9–T16) (`1f545c2`).
- 2026-09-07 **S1** Markdown parser IR (T1–T8) (`202f1f9`).
- 2026-09-07 Registered **md-v1**. S0 native markdown viewer + QA T1–T20 (`5e07196`).
- 2026-09-07 **repo-v6 complete.** S2 Expand All / Collapse All (`2469cc6`); annex archived.
- 2026-09-07 **S2** Expand All / Collapse All; filtered folders stay collapsed (T5–T10) (`2469cc6`).
- 2026-09-07 **S1** Prefix glob `*.m` hits `.md` (T1–T4) (`2c351dd`).
- 2026-09-07 Registered **repo-v6**. S0 prefix glob + Expand All + QA T1–T10 (`a736339`).
- 2026-09-07 **repo-v5 complete.** S2 tree filter SearchEntry (`2fd6877`); annex archived.
- 2026-09-07 **S2** Repository tree filter SearchEntry (T9–T12) (`2fd6877`).
- 2026-09-07 **S1** Repository tree filter helpers (T1–T8) (`03cec0d`).
- 2026-09-07 Registered **repo-v5**. S0 Repository tree file filter + QA T1–T12 (`4ee28d5`).
- 2026-09-07 File view insets live with the Tools overlay spring (wrap frozen during motion).
- 2026-09-07 **pane-v2 complete.** S3 no overlay drop shadow (`bd83e3d`); annex archived.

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
| md-v2 | 2026-09-08 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` |
| md-v1 | 2026-09-07 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| repo-v6 | 2026-09-07 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| repo-v5 | 2026-09-07 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| pane-v2 | 2026-09-07 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |


---

## Not on this board

| Concern | Where |
|---------|--------|
| Left pane Files \| GitHub \| History tabs | [nav-v1](./plan/nav-v1/) (open) |
| Native markdown Preview typography + GFM tables | [md-v2](./plan/archive/md-v2/) (archived) |
| Native markdown Preview/Source | [md-v1](./plan/archive/md-v1/) (archived) |
| Prefix glob; Expand All / Collapse All | [repo-v6](./plan/archive/repo-v6/) (archived) |
| Repository tree file filter | [repo-v5](./plan/archive/repo-v5/) (archived) |
| Tools overlay spring, editor input, no drop shadow | [pane-v2](./plan/archive/pane-v2/) (archived) |
| Repository menu host, Rename, accels, Tools content slide | [repo-v4](./plan/archive/repo-v4/) (archived) |
| Repository chrome (History slot, action row, context menu) | [repo-v3](./plan/archive/repo-v3/) (archived) |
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
