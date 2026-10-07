---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.319.0"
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
last_updated: "2026-10-07"
---

# Workboard

**Updated:** 2026-10-07  
**Primary program:** none  
**Optional annex:** none  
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

None.

**Next:** none. repository-center-unify-v1 is complete. Await the next program.

### Progress log (newest first, max ~15 lines)

- 2026-10-07 **Program complete.** repository-center-unify-v1 shipped U1–U5. U5 icon density `ceb6aed`. Annex archived. No further slice.
- 2026-10-07 **U4 shipped.** Create & Push and the Push morph share one dialog: Name, Owner, About, Private, License. `a08ccba`. U4 → `done`.
- 2026-10-07 **U3 shipped.** Repository Center catalog is one left scroll: Open now, On GitHub, Local Repositories, Archives footer. `610a8d1`. U3 → `done`. U4 followed.
- 2026-10-07 **U2 shipped.** Shared repo card for Repository Center and Repository Management. `ca9168c`. U2 → `done`. U3 followed.
- 2026-10-07 Workboard Commit column aligned to tip `8c1a48c` (U1 amend tip).
- 2026-10-07 **U1 shipped.** Repository Center rename/always-on Center; fixed 896×512; shell 588/24/260. `cca0c25`. U1 → `done`. U2 followed.
- 2026-10-06 Shaine signed off locked contract. Coder prompts reference annex OOO + this board.
- 2026-10-06 Registered **repository-center-unify-v1**. Locked contract in annex [OOO.md](./plan/archive/repository-center-unify-v1/OOO.md). U1 `blocked` awaiting Shaine sign-off. Base HEAD ~231527d.
- 2026-10-06 **B13 close-out.** Phase 6 is complete. The annex is [archive/archive-export-v1](./plan/archive/archive-export-v1/).
- 2026-10-06 **B12 clone and archive.** An uncloned catalog row can **Clone & Archive**. The temp folder is removed after the zip verifies. `5a5d1a1`.
- 2026-10-06 **B11 restore.** Restore is shown when no worktree matches by folder name, slug, or remote. Relink sets the local origin. A name clash asks for another folder. `8b1a222`.
- 2026-10-06 **B10 delete.** Delete Archive checks other copies. The last copy asks for the repository name. The zip goes to the trash. A busy auto-update waits and retries. `4cc0c10`.
- 2026-10-06 **B9 automatic archives.** Preferences **Stop automatic archive updates** is off by default. An existing zip rewrites 10 seconds after a push, and after two quiet minutes when it is out of date. Quit does not write. `42f2c4a`.
- 2026-10-06 **B8 close gate.** Close Repository and Archive & Close require a committed tree. Update Archive rewrites and stays open. Unpushed commits are a toast. `157771c`.
- 2026-10-06 **B7 manifest and freshness.** Every archive zip stores `.git-mgr/archive.json`. Badges show Not archived, Current, or Out of date. Labels switch to Close Repository or Update Archive. `e7eeb21`.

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
| repository-center-unify-v1 | 2026-10-07 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repository-center-unify-v1](./plan/archive/repository-center-unify-v1/) |
| archive-export-v1 | 2026-10-06 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/archive-export-v1](./plan/archive/archive-export-v1/) |
| repo-icons-ux-v1 | 2026-10-05 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repo-icons-ux-v1](./plan/archive/repo-icons-ux-v1/) |
| repo-icons-v1 | 2026-10-04 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repo-icons-v1](./plan/archive/repo-icons-v1/) |
| files-autosave-v1 | 2026-09-22 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/files-autosave-v1](./plan/archive/files-autosave-v1/) |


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
