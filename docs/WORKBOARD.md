---
title: "Git Manager — Active Workboard"
description: Single source of truth for open multi-phase work. Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.5.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - plan/foundations-v1/OOO.md
  - plan/modes-v2/OOO.md
  - ../kit/rules/workboard.md
  - ../SECURITY.md
  - ../CHANGELOG.md
last_updated: "2026-08-26"
---

# Workboard

**Updated:** 2026-08-26  
**Primary program:** none (foundations-v1 complete)  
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

## Active program — Foundations v1

| Field | Value |
|-------|--------|
| **Goal** | Native GNOME Git history viewer: empty Adw shell → local commit list → SourceView preview → certify recipes → vendor `.deb` |
| **L4 docs to update** | `kit/RULES.md` (inventory) · `SECURITY.md` · `README.md` · `CHANGELOG.md` · `certification/README.md` |
| **Optional annex** | [docs/plan/foundations-v1/](./plan/foundations-v1/) (complete; not live work) |
| **Smoke / gates** | Domain B fmt/clippy + Domain A `cargo audit` (declared). Phase smoke is not Domain A/B. |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0 | Identity + wrapper instantiate + empty Adw shell | `done` | `bcef55e` | Do not re-run |
| P1 | Local git2 open + commit list | `done` | `9bcc4c7` | Do not re-run |
| P2 | GtkSourceView message + diff preview | `done` | `c49aef8` | Do not re-run |
| P2b | Accordion commits + per-file before/after | `done` | `05d6edb` | Follow-on split polish is in tree, not remaining P3 |
| P3 | HeaderBar repo path; XDG recents (paths only) | `done` | `2172223` | Path + recents. No mode switcher |
| P4 | Certification harness wired from `run-dev.sh` | `done` | `4895688` | `certify.py` + tracked pair |
| P5 | Metainfo, man page, vendor `.deb` | `done` | — | `git-mgr(1)` + `build-deb.sh`. No `inode/directory`. SHA on the work commit |

### Already shipped (do not redo)

| Item | SHA | Where |
|------|-----|--------|
| Git History branch dropdown | `236f7c2` | P3 chrome, History header |
| View all + side-branch lanes | `3eb1a31` | P3 chrome |
| Restore one local branch | `9909dae` | Accordion meta |
| Line change only hunk rules + one gutter | `8bbeb6f` `cf65981` | [hunk OOO](./plan/foundations-v1/preview-hunk-separators.md) (shipped) |

### Progress log (newest first, max ~15 lines)

- 2026-08-26 P5 man page, honest metainfo/desktop, vendor `.deb` recipe. foundations-v1 complete. modes-v2 still `deferred`.
- 2026-08-26 P4 `certify.py` + `run-dev.sh` write tracked pre/post pair.
- 2026-08-26 P3 HeaderBar repo path + GSettings recents (paths only, menu replay).
- 2026-08-26 Deferred **modes-v2**: Changes / History / Conflicts after P5; Files must not hijack `inode/directory`.
- 2026-08-26 Planning docs: remaining P3 is HeaderBar path + XDG recents; branch/View all and hunk OOO marked shipped.
- 2026-08-26 Git History commit rows use a quieter sidebar mix.
- 2026-08-26 Preview line-number gutter measures digit width (`cf65981`).
- 2026-08-26 Line change only hunk rules paint in vspace; one gutter (`8bbeb6f`).
- 2026-08-26 Split view: file selection, After Open, line-change-only hide-in-place.
- 2026-08-26 Restore scoped to one local branch (`9909dae`).
- 2026-08-26 Branch dropdown (`236f7c2`); View all + lanes (`3eb1a31`).
- 2026-08-26 P2b accordion + per-file before/after (`05d6edb`); P3 activated.

---

## Deferred

| ID | Note |
|----|------|
| modes-v2 | Three-mode shell (Changes · History · Conflicts), local commit, then fetch/push — [modes-v2 OOO](./plan/modes-v2/OOO.md). After P5. |
| fetch-push | Network Git + `auth-git2` — [SECURITY.md](../SECURITY.md); not v1; becomes modes-v2 **M3** |
| files-git-open | GNOME Files “Open in Git Manager” on a **worktree** — modes-v2 **F1**. Do not default-handle `inode/directory` |
| official-NEW | Debian NEW / mentors — after a honest `.deb` |

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| foundations-v1 | 2026-08-26 | [CHANGELOG.md](../CHANGELOG.md) · [packaging/debian/README.md](../packaging/debian/README.md) |

---

## Not on this board

| Concern | Where |
|---------|--------|
| Architecture / stack | [docs/concept/PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) |
| Shipped contracts | Authority-map L4 (`SECURITY.md`, `kit/RULES.md`, …) |
| Deep phase history | `docs/plan/archive/` (empty until foundations-v1 completes) |
| Shipped hunk-separator diagnosis | [preview-hunk-separators.md](./plan/foundations-v1/preview-hunk-separators.md) — not remaining work |
| Deferred three-mode product | [modes-v2](./plan/modes-v2/) — not the Optional annex |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Multi-phase policy | [kit/rules/workboard.md](../kit/rules/workboard.md) |
