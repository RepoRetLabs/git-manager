---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.294.0"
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
last_updated: "2026-10-03"
---

# Workboard

**Updated:** 2026-10-03  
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

## Active program

None. Register a program here before starting multi-phase work.

### Progress log (newest first, max ~15 lines)

- 2026-10-03 **GitHub session refresh.** An explicit GitHub action renews an expired user access token once and retries. Open, timers, tab enter, and FileMonitor do not. Not a multi-phase program.
- 2026-09-22 **files-autosave-v1 complete.** Auto-save, per-file undo until commit, warning color for names not in HEAD. S0 `e6b501e`, S1 `0190d6a`, S2 `0763158`, S3 `fa1dc16`, S4 `a2c7997`. Archive this ship.
- 2026-09-22 **files-autosave-v1 S3** quiet-period auto-save; header Discard and the leave dialog are gone. `fa1dc16`.
- 2026-09-22 **files-autosave-v1 S2** per-file Undo/Redo survives switching files until that path is committed. `0763158`.
- 2026-09-22 **files-autosave-v1 S1** quiet-period, undo-lifetime, and color helpers. `0190d6a`.
- 2026-09-22 Registered **files-autosave-v1**. S0 annex. S1 was next.
- 2026-09-21 **files-ux-v2 complete.** Path done-dot hugs path text; markdown Preview image hug. S0 `78e639c`, S1 `d7de705`, S2 `34088f4`. Archive this ship.
- 2026-09-21 **files-ux-v1 complete.** Path done-dot baseline, Files drag/paste, markdown titled images, Tools-open Preview. S0 `2642365`, S1 `2728dc5`, S2 `23c3209`, S3 `7f708b5`, S4 `95d7b1c`, S5 `f618c19`. Archive this ship.
- 2026-09-20 **preview-crates-v1 complete.** Decode with image/resvg/hayro; drop poppler. S0 `e9ce10e`, S1 `c6ecd44`, S2 `6688681`, S3 `2bc07ce`, S4 `7c37cbf`. Archive this ship.
- 2026-09-20 **files-preview-v1 complete.** Jailed media preview, Files paste/deselect, badge chrome, published Undo hide. S0 `8f74faa`, S1 `44698da`, S2 `7f04306`, S3 `ad5ef6d`, S4 `418d270`, S5 `7084d55`, S6 `6855bac`. Archive this ship.
- 2026-09-20 **github-sync-v1 complete.** Combined Pull/Push on Ctrl+Shift+G. S0 `4b3dee0`, S1 `e42b178`, S2 `990ba1f`, S3 `a1f339e`. Archive this ship.
- 2026-09-20 **library-github-pulse-v1 complete.** Ctrl+O GitHub-mark accent pulse. S0 `9a58cdf`, S1 `a28a95a`. Archive this ship.
- 2026-09-20 **library-v5 complete.** Ctrl+O GitHub catalog button. S0 `23e3ce6`, S1 `7ea8d8f`, S2–S3 `5c29a30`. Archive this ship.
- 2026-09-20 **warn-hygiene-v1 complete.** P5 archive. P0 `74c548e`, P1 `a9cba77`, P2 `ea7a184`, P3 `ff2a228`, P4 `ecf6e85`. P5 SHA —.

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
| files-autosave-v1 | 2026-09-22 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/files-autosave-v1](./plan/archive/files-autosave-v1/) |
| files-ux-v2 | 2026-09-21 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/files-ux-v2](./plan/archive/files-ux-v2/) |
| files-ux-v1 | 2026-09-21 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/files-ux-v1](./plan/archive/files-ux-v1/) |
| preview-crates-v1 | 2026-09-20 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/preview-crates-v1](./plan/archive/preview-crates-v1/) |
| files-preview-v1 | 2026-09-20 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/files-preview-v1](./plan/archive/files-preview-v1/) |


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
