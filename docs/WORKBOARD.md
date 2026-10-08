---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.328.0"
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
**Primary program:** repository-panel-unify-v1  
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

## Active program — repository-panel-unify-v1

| Field | Value |
|-------|--------|
| **Goal** | One shared repository panel for Repository Center and Repository Management. |
| **L4 docs to update** | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [src/app/window/README.md](../src/app/window/README.md) |
| **Optional annex** | — |
| **Smoke / gates** | `cargo fmt --check` · kit clippy · `cargo audit` · pylint · bandit · `cargo test --all-targets` · certify pre/post |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0a | Archive-icon crash fix | `done` | `c33e10d` | Click copies the action and path before the handler runs |
| P0b | Wrong-repo action fixes | `done` | `4ad54cb` | Actions follow the repository on screen |
| P1a | Shared repo panel, RM adopts | `done` | `03f270c` | Repository Management uses the shared panel |
| P1b | Center adopts shared panel | `done` | `75fa78d` | Repository Center uses that same panel |
| P1c | Shared panel sizes | `done` | `6356992` | One size for both panels |
| P2 | Create & Push opens the publish dialog in both panels, with open-then-continue | `done` | `5960d32` | Open the dialog, then continue |
| P3 | Publish-dialog name check mark | `active` | — | Name check mark; Enter follows the suggested button |

### Progress log (newest first, max ~15 lines)

- 2026-10-07 **P2 shipped.** Create & Push opens the publish dialog in both panels, with open-then-continue. `5960d32`. P3 `active` (Name check mark; Enter follows the suggested button). Commit —.
- 2026-10-07 **P1c shipped.** One size for both panels. `6356992`. P2 `active` (Create & Push opens the publish dialog in both panels, with open-then-continue). Commit —.
- 2026-10-07 **P1b shipped.** Repository Center uses the shared panel. `75fa78d`. P1c `active` (one size for both panels). Commit —.
- 2026-10-07 **P1a shipped.** Repository Management uses the shared panel. `03f270c`. P1b `active` (Repository Center uses that same panel). Commit —.
- 2026-10-07 **P0b shipped.** Actions follow the repository on screen. `4ad54cb`. P1a `active` (Repository Management uses the shared panel). Commit —.
- 2026-10-07 **P0a shipped.** Archive-icon click no longer aborts. `c33e10d`. P0b followed.
- 2026-10-07 Registered **repository-panel-unify-v1**. P0a started (archive-icon crash).
- 2026-10-07 Smoke: the kind-row archive icon follows the selected Local row, dims once, and keeps a known face while re-checking. Primary stays none.
- 2026-10-07 Smoke: Center preview matches the repository panel (`69a25f9`). Archive state is a kind-row icon; the primary Archive button stays (`23cab42`). Primary stays none.
- 2026-10-07 Smoke: Center list marks 32px inside the 50px row. A Local Repositories click selects the card and leaves open on the card. Primary stays none.
- 2026-10-07 **Program complete.** repository-center-unify-v1 shipped U1–U5. U5 icon density `ceb6aed`. Annex archived. No further slice.
- 2026-10-07 **U4 shipped.** Create & Push and the Push morph share one dialog: Name, Owner, About, Private, License. `a08ccba`. U4 → `done`.
- 2026-10-07 **U3 shipped.** Repository Center catalog is one left scroll: Open now, On GitHub, Local Repositories, Archives footer. `610a8d1`. U3 → `done`. U4 followed.
- 2026-10-07 **U2 shipped.** Shared repo card for Repository Center and Repository Management. `ca9168c`. U2 → `done`. U3 followed.
- 2026-10-07 Workboard Commit column aligned to tip `8c1a48c` (U1 amend tip).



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
