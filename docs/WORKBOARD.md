---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.311.0"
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
last_updated: "2026-10-06"
---

# Workboard

**Updated:** 2026-10-06  
**Primary program:** `archive-export-v1`  
**Optional annex:** [docs/plan/archive-export-v1/](./plan/archive-export-v1/)  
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

| Field | Value |
|-------|--------|
| **Program** | `archive-export-v1` — Phase 6 Archive / Export |
| **Optional annex** | [docs/plan/archive-export-v1/](./plan/archive-export-v1/) |
| **Next** | B13 (docs close-out). Phase 6 **not** finished; do not `git mv` the annex yet |

| Phase | Status | Notes |
|-------|--------|-------|
| A0 | `done` | Declared `zip` 2 (deflate, no default features). `56dd62d` |
| A1 | `done` | `src/pack/` membership, sanitized git, STORE data first, atomic temp. `d151756` |
| A2 | `done` | 24.9 MB gate · exclude-git · closed-archive copy. `558b864` |
| A3 | `done` | `win.export-repository` · Save dialog · toasts. `44dbf46` |
| A4 | `done` | Worktree symlinks stored as target bytes. Outside and broken links skipped. `6dac562` |
| A5 | `done` | Link targets skip `.git/**`, `.git-mgr/**`, and ignored paths. `498c590` |
| B0 | `done` | Visible `{projects}/archives/` and platform identity cache. `25d195e` |
| B1 | `done` | Center stack, footer, `win.archives`, signed-out archives page. `9d14157` |
| B2 | `done` | Archive and Archive & Close after verify. `bbe7037` |
| B3 | `done` | Restore, Export, Show in Files, Delete Archive. `bbe7037` |
| B4 | `done` | Interim L4. Phase 6 stayed open for polish + expanded model. |
| B5 | `done` | Release-build unused warnings cleared. Locked behavior unchanged. `ed53270` |
| B6 | `done` | Archives split, Archive menu section, ⋯ actions, save then unload before trash. `6ec06fa` (docs `3d9195d`) |
| B6.1 | `prompt delivered` | Editor lock during Archive & Close; dirty re-check; icon theme path + has_icon fallback; Adwaita credit; strip xmlns on 3 icons + paint_tests.rs:102 |
| B7 | `done` | `.git-mgr/archive.json`, freshness badges, state-driven Archive labels. `e7eeb21` |
| B8 | `done` | Commit-first close gate, unpushed notice, Update Archive rewrite. `157771c` |
| B9 | `done` | Stop automatic archive updates, off by default. Push 10 s, idle 2 min, close still updates. `42f2c4a` |
| B10 | `done` | Delete checks other copies. Last copy types the name. Always trash. Busy auto-update retries. `4cc0c10` |
| B11 | `done` | Restore only when no worktree matches. Relink sets local origin. Name clash asks for another folder. `8b1a222` |
| B12 | `done` | Clone & Archive temp-clones an uncloned row, writes a verified zip, and removes the temp folder. SHA after the feature commit |
| B13 | `open` | **Proposed:** Final L4 / Phase 6 close-out; then `git mv` annex |


### Progress log (newest first, max ~15 lines)

- 2026-10-06 **B12 clone and archive.** An uncloned catalog row can **Clone & Archive**. The temp folder is removed after the zip verifies. SHA after the feature commit.
- 2026-10-06 **B11 restore.** Restore is shown when no worktree matches by folder name, slug, or remote. Relink sets the local origin. A name clash asks for another folder. `8b1a222`.
- 2026-10-06 **B10 delete.** Delete Archive checks other copies. The last copy asks for the repository name. The zip goes to the trash. A busy auto-update waits and retries. `4cc0c10`.
- 2026-10-06 **B9 automatic archives.** Preferences **Stop automatic archive updates** is off by default. An existing zip rewrites 10 seconds after a push, and after two quiet minutes when it is out of date. Quit does not write. `42f2c4a`.
- 2026-10-06 **B8 close gate.** Close Repository and Archive & Close require a committed tree. Update Archive rewrites and stays open. Unpushed commits are a toast. `157771c`.
- 2026-10-06 **B7 manifest and freshness.** Every archive zip stores `.git-mgr/archive.json`. Badges show Not archived, Current, or Out of date. Labels switch to Close Repository or Update Archive. `e7eeb21`.
- 2026-10-05 **B6.1 / B7–B13 planned.** Phase 6 stays open. B6.1 fix-pass tracker `prompt delivered`. B7–B13 proposed from the locked expanded archive model (Coding Bot transcript unavailable to the planner). Annex must **not** `git mv` yet.
- 2026-10-05 **B6 archive polish.** Archives page is its own 400/360 split titled Archived Repositories. Archive section sits under GitHub. ⋯ can archive, archive-and-close, or export the selected clone. Archive & Close saves, verifies, unloads, then trashes. `6ec06fa` (docs `3d9195d`).
- 2026-10-05 **B5 release warnings.** Unused archive-export re-exports and test-only helpers are out of the release build. Pending is clear. `ed53270`.
- 2026-10-05 **B3 row actions.** Restore (jailed, no symlinks), Export, Show in Files, and Delete Archive. Open on GitHub waits for a stored slug. `bbe7037`.
- 2026-10-05 **B2 Archive.** **Archive** writes `{projects}/archives/{name}.zip` and verifies it. **Archive and Close** trashes the worktree only after that verify. A dirty tree is warned and not committed. `bbe7037`.
- 2026-10-05 **B1 Archived Repositories.** Footer row outside the GitHub list. Signed-out Ctrl+Shift+O opens archives. Menu **Archived Repositories…**. `9d14157`.
- 2026-10-05 **B0 archives folder.** Visible `{projects}/archives/` and a platform-cache identity (realpath, mtime, size, version). Ctrl+O skips that folder. `25d195e`.
- 2026-10-05 **A5 link-target deny.** Export skips a symlink into `.git/`, `.git-mgr/`, or an ignored path, including files inside a directory link. `498c590`.
- 2026-10-05 **A4 symlink materialize.** Export follows an in-worktree symlink and stores the target bytes. Outside, broken, and looping links are skipped. The toast counts them. B0 stays pending. `6dac562`.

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
| repo-icons-ux-v1 | 2026-10-05 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repo-icons-ux-v1](./plan/archive/repo-icons-ux-v1/) |
| repo-icons-v1 | 2026-10-04 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repo-icons-v1](./plan/archive/repo-icons-v1/) |
| files-autosave-v1 | 2026-09-22 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/files-autosave-v1](./plan/archive/files-autosave-v1/) |
| files-ux-v2 | 2026-09-21 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/files-ux-v2](./plan/archive/files-ux-v2/) |
| files-ux-v1 | 2026-09-21 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/files-ux-v1](./plan/archive/files-ux-v1/) |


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
