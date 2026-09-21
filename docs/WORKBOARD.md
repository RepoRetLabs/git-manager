---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.268.0"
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
**Primary program:** files-preview-v1  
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

## Active program — files-preview-v1

| Field | Value |
|-------|--------|
| **Goal** | Jailed image/PDF preview (markdown + Files/GitHub/History), Files OS paste/deselect/drop wrap, task-complete chrome, hide published Undo last commit |
| **L4 docs to update** | [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · [CHANGELOG.md](../CHANGELOG.md) |
| **Optional annex** | [docs/plan/files-preview-v1/](./plan/files-preview-v1/) |
| **Smoke / gates** | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Register annex + board | `done` | `8f74faa` | Annex + board |
| S1 | GTK-free `preview_kind` / jail / caps; `undo_commit_visible(unpublished)`; path-done-dot End helper | `done` | `44698da` | T1–T8; production undo still passes `true` |
| S2 | Markdown images; new-file Split fill; fence line-height | `done` | `7f04306` | T9–T12 |
| S3 | Files/GitHub/History jpg/png/bmp/svg/pdf | `done` | `ad5ef6d` | T13–T16; poppler FFI + meson |
| S4 | OS paste (uri-list + folders); empty-list deselect; drop outline wrap | `done` | `418d270` | T17–T20 |
| S5 | Path done-dot right; remove Ctrl+O prefix complete-dot | `done` | `7084d55` | T21–T22; icon glow kept |
| S6 | Hide published Undo last commit; remaining L4 | `active` | — | T23–T25 |

### Progress log (newest first, max ~15 lines)

- 2026-09-20 **files-preview-v1 S5** path done-dot right; no Ctrl+O prefix complete-dot. `7084d55`. S6 active.
- 2026-09-20 **files-preview-v1 S4** uri-list paste, empty-list deselect, drop wrap. `418d270`.
- 2026-09-20 **files-preview-v1 S3** jailed image/PDF preview. `ad5ef6d`.
- 2026-09-20 **files-preview-v1 S2** jailed markdown images, Split fill, fence line-height. `7f04306`.
- 2026-09-20 **files-preview-v1 S1** GTK-free media protocol T1–T8. `44698da`.
- 2026-09-20 Registered **files-preview-v1**. S0 annex `8f74faa`.
- 2026-09-20 **github-sync-v1 complete.** Combined Pull/Push on Ctrl+Shift+G. S0 `4b3dee0`, S1 `e42b178`, S2 `990ba1f`, S3 `a1f339e`. Archive this ship.
- 2026-09-20 **github-sync-v1 S3** account combined primary + L4. `a1f339e`.
- 2026-09-20 **github-sync-v1 S2** catalog pull assist continue. `990ba1f`.
- 2026-09-20 **github-sync-v1 S1** `github_sync_plan` T1–T8. `e42b178`.
- 2026-09-20 **github-sync-v1 S0** annex + board. `4b3dee0`.
- 2026-09-20 **library-github-pulse-v1 complete.** Ctrl+O GitHub-mark accent pulse. S0 `9a58cdf`, S1 `a28a95a`. Archive this ship.
- 2026-09-20 **library-github-pulse-v1 S1** helper, CSS pulse, paint, L4. `a28a95a`.
- 2026-09-20 **library-github-pulse-v1 S0** annex + board. `9a58cdf`.
- 2026-09-20 **library-v5 complete.** Ctrl+O GitHub catalog button. S0 `23e3ce6`, S1 `7ea8d8f`, S2–S3 `5c29a30`. Archive this ship.
- 2026-09-20 **library-v5 S2–S3** heading GitHub button + catalog dialog. `5c29a30`.
- 2026-09-20 **library-v5 S1** catalog helpers + FirstEnter comments. `7ea8d8f`.
- 2026-09-20 Registered **library-v5**. S0 annex `23e3ce6`; S1 was active.
- 2026-09-20 **warn-hygiene-v1 complete.** P5 archive. P0 `74c548e`, P1 `a9cba77`, P2 `ea7a184`, P3 `ff2a228`, P4 `ecf6e85`. P5 SHA —.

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
| github-sync-v1 | 2026-09-20 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/github-sync-v1](./plan/archive/github-sync-v1/) |
| library-github-pulse-v1 | 2026-09-20 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/library-github-pulse-v1](./plan/archive/library-github-pulse-v1/) |
| library-v5 | 2026-09-20 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/library-v5](./plan/archive/library-v5/) |
| warn-hygiene-v1 | 2026-09-20 | [CHANGELOG.md](../CHANGELOG.md) · [SECURITY.md](../SECURITY.md) · annex [archive/warn-hygiene-v1](./plan/archive/warn-hygiene-v1/) |
| github-about-cache-v1 | 2026-09-19 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · [git-mgr-dir.md](./project_build/git-mgr-dir.md) |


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
