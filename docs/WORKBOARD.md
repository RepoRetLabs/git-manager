---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.304.0"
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
last_updated: "2026-10-05"
---

# Workboard

**Updated:** 2026-10-05  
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
| **Next** | B6 shipped. Annex ready to `git mv` to `docs/plan/archive/archive-export-v1/` |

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
| B4 | `done` | L4, Phase 6 complete, annex ready to archive |
| B5 | `done` | Release-build unused warnings cleared. Locked behavior unchanged. `ed53270` |
| B6 | `done` | Archives split, Archive menu section, ⋯ actions, save then unload before trash. `6ec06fa` |


### Progress log (newest first, max ~15 lines)

- 2026-10-05 **B6 archive polish.** Archives page is its own 400/360 split titled Archived Repositories. Archive section sits under GitHub. ⋯ can archive, archive-and-close, or export the selected clone. Archive & Close saves, verifies, unloads, then trashes. `6ec06fa`.
- 2026-10-05 **B5 release warnings.** Unused archive-export re-exports and test-only helpers are out of the release build. Pending is clear. Phase 6 stays complete. Annex is ready to move under `docs/plan/archive/`. `ed53270`.
- 2026-10-05 **archive-export-v1 complete.** Export A0–A5 and Archive + Center B0–B4. Phase 6 is complete. Annex is ready to move under `docs/plan/archive/`. It stays here until that `git mv`.
- 2026-10-05 **B3 row actions.** Restore (jailed, no symlinks), Export, Show in Files, and Delete Archive. Open on GitHub waits for a stored slug. `bbe7037`.
- 2026-10-05 **B2 Archive.** **Archive** writes `{projects}/archives/{name}.zip` and verifies it. **Archive and Close** trashes the worktree only after that verify. A dirty tree is warned and not committed. `bbe7037`.
- 2026-10-05 **B1 Archived Repositories.** Footer row outside the GitHub list. Signed-out Ctrl+Shift+O opens archives. Menu **Archived Repositories…**. `9d14157`.
- 2026-10-05 **B0 archives folder.** Visible `{projects}/archives/` and a platform-cache identity (realpath, mtime, size, version). Ctrl+O skips that folder. `25d195e`.
- 2026-10-05 **A5 link-target deny.** Export skips a symlink into `.git/`, `.git-mgr/`, or an ignored path, including files inside a directory link. `498c590`.
- 2026-10-05 **A4 symlink materialize.** Export follows an in-worktree symlink and stores the target bytes. Outside, broken, and looping links are skipped. The toast counts them. B0 stays pending. `6dac562`.
- 2026-10-05 **A3 Export menu.** **Export Repository…** saves `{name}.zip` off the UI thread. Over 24.9 MB: Cancel, Save anyway, or Export without Git history. B0–B4 stay pending. `44dbf46`.
- 2026-10-05 **A2 size gate.** Final zip above 24.9 MB (decimal) offers Cancel, Save anyway, or Export without Git history. A closed archive copies bytes, or streams every entry except `.git/**` without recompressing. `558b864`.
- 2026-10-05 **A1 pack engine.** `src/pack/` writes a sanitized repo zip off-thread to a temp file, then renames. `.git-mgr/data/**` is stored first. `d151756`.
- 2026-10-05 **A0 zip crate.** Workspace and package depend on `zip` (deflate only). No product pack code yet. `56dd62d`.
- 2026-10-05 **archive-export-v1 registered.** Phase 6 Annex + locked decisions. Next A0 (`zip` crate). Export coder prompt in annex. Planning only; no product SHA. `1d9a1b1`.
- 2026-10-05 **Catalog list icons.** Cloned GitHub Center rows and the **On this computer** row paint `icon.svg` at 16px. `828b368`. Not a multi-phase program.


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
