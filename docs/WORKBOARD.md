---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.174.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - plan/org-v1/OOO.md
  - ../kit/rules/workboard.md
  - ../kit/rules/files.md
  - ../SECURITY.md
  - ../CHANGELOG.md
  - ../kit/RULES.md
  - ../CLI-GUIDE.md
last_updated: "2026-09-11"
---

# Workboard

**Updated:** 2026-09-11  
**Primary program:** org-v1  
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

## Active program — org-v1

**Goal:** Programming source under `src/` in noun segments; kit files/architecture enforce that home; close evaluation gaps (L4 density, versioning, `window.rs` split).  
**L4 on ship:** phase-specific — see [org-v1 OOO](./plan/org-v1/OOO.md) §9.  
**Optional annex:** [docs/plan/org-v1/](./plan/org-v1/)  
**Gates:** P0 author checklist. Later compile phases: `cargo fmt --check`; kit clippy; `cargo test --all-targets` (not Domain A/B); `cargo audit`; pylint + bandit after the Python move.

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0 | Archive nav-v1 + foundations-v1; slim board; open this annex | `done` | `0bb172d` | [OOO P0 brief](./plan/org-v1/OOO.md#p0) |
| P1 | Encode `src/` home + segment/noun/verb in kit law | `done` | `bbac191` | repo-kit `7e27feb` then this `kit/` |
| P2 | Freeze target map + continuity overlay | `done` | `7f70868` | [src-map](./project_build/src-map.md) |
| P3 | Mechanical move into `src/` | `done` | `577b5b0` | follow src-map; no splits |
| P4 | Split oversized modules into noun leaves | `done` | `61b8391` | window/ leaves; github+editor still oversized |
| P5 | CLI-GUIDE owner; density; RULES map | `done` | `205a092` | [CLI-GUIDE.md](../CLI-GUIDE.md) |
| P6 | Version honesty (new CHANGELOG section) | `done` | `cb0212c` | `0.2.0`; do not rewrite `0.1.0` date |
| P7 | Wrapper dual tree + leftover icons | `done` | `d5231dd` | tree retired; leftover icons not shipped |

### Progress log (newest first, max ~15 lines)

- 2026-09-11 **P7** Wrapper `tree/` removed; leftover icons not shipped. Program complete next.
- 2026-09-11 **P6** Package 0.2.0; new CHANGELOG section. P7 wrapper next.
- 2026-09-11 **P5** CLI-GUIDE owner; landing/SECURITY/man density; annex catalog dropped. P6 version next.
- 2026-09-10 Archived **nav-v1** (S1 `8154e3f`) and **foundations-v1**.
- 2026-09-08 **nav-v1 S1** Files \| GitHub \| History tabs (`8154e3f`).
- 2026-09-08 **md-v2 complete.** Annex archived.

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
| nav-v1 | 2026-09-08 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` · annex [archive/nav-v1](./plan/archive/nav-v1/) |
| md-v2 | 2026-09-08 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` |
| md-v1 | 2026-09-07 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| repo-v6 | 2026-09-07 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| repo-v5 | 2026-09-07 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |

---

## Not on this board

| Concern | Where |
|---------|--------|
| Architecture / stack | [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) |
| Shipped contracts | Authority-map L4 (`SECURITY.md`, `kit/RULES.md`, …) |
| Deep phase history | [docs/plan/archive/](./plan/archive/) |
| Placement / `src/` law | [files.md](../kit/rules/files.md) · org-v1 OOO §3 (until P1) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Multi-phase policy | [kit/rules/workboard.md](../kit/rules/workboard.md) |
