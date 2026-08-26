---
title: "Git Manager — Active Workboard"
description: Single source of truth for open multi-phase work. Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.0.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - plan/foundations-v1/OOO.md
  - ../kit/rules/workboard.md
  - ../SECURITY.md
  - ../CHANGELOG.md
last_updated: "2026-08-26"
---

# Workboard

**Updated:** 2026-08-26  
**Primary program:** foundations-v1  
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
| **Optional annex** | [docs/plan/foundations-v1/](./plan/foundations-v1/) |
| **Smoke / gates** | Domain B fmt/clippy + Domain A `cargo audit` (declared). Phase smoke is not Domain A/B. |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0 | Identity + wrapper instantiate + empty Adw shell | `done` | `bcef55e` | fmt/clippy/audit/meson/window smoke |
| P1 | Local git2 open + commit list | `done` | `9bcc4c7` | git2 no https/ssh; CLI `git-mgr`; fixture tests |
| P2 | GtkSourceView message + diff preview | `done` | `c49aef8` | git2 message + unified diff API |
| P2b | Accordion commits + per-file before/after | `done` | `05d6edb` | One-line expanders; file before/after split |
| P3 | HeaderBar path/branch; XDG recents (paths only) | `active` | — | Branch dropdown + View all. Path + recents still open. |
| P4 | `run-dev.sh` + certification harness | `open` | — | Tracked pre/post pair |
| P5 | Metainfo, man page, vendor `.deb` | `open` | — | Policy when producing `.deb` |

### Progress log (newest first, max ~15 lines)

- 2026-08-26 Git History commit rows use a quieter sidebar mix so they do not look selected. P3 still `active` (path + recents open).
- 2026-08-26 Preview line-number gutter measures digit width so numbers show. P3 still `active` (path + recents open).
- 2026-08-26 Line change only hunk rules paint in vspace; one gutter honors Display Line Numbers. P3 still `active` (path + recents open).
- 2026-08-26 Draft OOO for Line change only hunk rules (snapshot paint, one gutter). P3 still `active`.
- 2026-08-26 Line change only: blank + double rule + blank between non-adjacent hunks. P3 still `active` (path + recents open).
- 2026-08-26 True 50/50 split; line-change-only keeps line numbers; header heights match. P3 still `active` (path + recents open).
- 2026-08-26 Fixed 50/50 before/after split; Line change only no longer panics. P3 still `active` (path + recents open).
- 2026-08-26 Split view: keep file selection outside History; After Open; line-change-only. P3 still `active` (path + recents open).
- 2026-08-26 Top-align preview line numbers on wrapped and height-padded rows. P3 still `active` (path + recents open).
- 2026-08-26 Pair replacement hunks on the same before/after rows. P3 still `active` (path + recents open).
- 2026-08-26 Stabilize before/after height sync (no wrap flicker). P3 still `active` (path + recents open).
- 2026-08-26 Before/after vertical line-height sync (wrap and pads). P3 still `active` (path + recents open).
- 2026-08-26 Preview colors only added/removed spans; inline token highlights. P3 still `active` (path + recents open).
- 2026-08-26 Preview: line numbers, wrap spacing, aligned red/green diff. P3 still `active` (path + recents open).
- 2026-08-26 Restore scoped to one local branch (hard reset only if HEAD). P3 still `active` (path + recents open).

---

## Deferred

| ID | Note |
|----|------|
| fetch-push | Network Git + `auth-git2` — [SECURITY.md](../SECURITY.md); not v1 |
| official-NEW | Debian NEW / mentors — after a honest `.deb` |

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| — | — | — |

---

## Not on this board

| Concern | Where |
|---------|--------|
| Architecture / stack | [docs/concept/PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) |
| Shipped contracts | Authority-map L4 (`SECURITY.md`, `kit/RULES.md`, …) |
| Deep phase history | `docs/plan/archive/` |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Multi-phase policy | [kit/rules/workboard.md](../kit/rules/workboard.md) |
