---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.184.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - plan/quality-v1/OOO.md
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
**Primary program:** quality-v1  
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

## Active program — quality-v1

**Goal:** Directory-index `README.md` in every `src/` directory; then P4 extract residue, honest `cargo test`, remaining ≳1500-line splits.  
**L4 on ship:** phase-specific — see [quality-v1 OOO](./plan/quality-v1/OOO.md) §7.  
**Optional annex:** [docs/plan/quality-v1/](./plan/quality-v1/)  
**Gates:** P0 author checklist. P1: every `src/` dir has README. Later: `cargo fmt --check`; kit clippy; `cargo test --all-targets` (not Domain A/B); `cargo audit`.

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0 | Open annex; board primary | `done` | `7c7fbea` | [OOO](./plan/quality-v1/OOO.md) |
| P1 | `src/**/README.md`; as-built src-map; cert pair | `done` | `8ed299c` | every navigable `src/` dir |
| P2 | Window extract residue (imports, allows, dead helpers) | `done` | `53c0e4f` | continuity `window/` |
| P3 | Test honesty (GTK flake, Commits/crates fixtures) | `done` | `6d755b2` | `cargo test` green |
| P4 | Extract tests out of git/markdown/workdir | `done` | `915480f` | mechanical |
| P5 | files_changes picker tail → picker.rs | `done` | `3702f26` | ≲ 1500 |
| P6 | github noun leaves | `done` | `a4543c8` | continuity github |
| P7 | editor noun leaves | `done` | `ccae7b6` | continuity editor |
| P8 | git noun leaves | `done` | `d1fecb9` | after P4 |

### Progress log (newest first, max ~15 lines)

- 2026-09-11 **P8** Git split into align/resolve/walk/status/commit/conflict/remote/restore.
- 2026-09-11 **P7** Editor split: policy, md_split, md_preview. P8 git leaves next.
- 2026-09-11 **P6** GitHub protocol split into oauth/secret/repo/pull/issue/clone/chrome. P7 editor next.
- 2026-09-11 **P5** Picker open/close/size moved to picker.rs. P6 github leaves next.
- 2026-09-11 **P4** Tests extracted from markdown/workdir/git/pane. P5 picker tail next.
- 2026-09-11 **P3** GTK flake dropped; overlay/path fixtures current. P4 test extract next.
- 2026-09-11 **P2** Window imports trimmed; `wire.rs` → `session_bind.rs`. P3 test honesty next.
- 2026-09-11 **P1** Directory-index README in every `src/` dir; src-map as-built. P2 imports next.
- 2026-09-11 **quality-v1** opened. P0 annex; P1 `src/` READMEs next.
- 2026-09-11 **org-v1 complete.** Annex [archive/org-v1](./plan/archive/org-v1/). P7 `d5231dd`.
- 2026-09-11 **P7** Wrapper `tree/` removed; leftover icons not shipped.
- 2026-09-11 **P6** Package 0.2.0; new CHANGELOG section.
- 2026-09-11 **P5** CLI-GUIDE owner; landing/SECURITY/man density; annex catalog dropped.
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
| org-v1 | 2026-09-11 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [files.md](../kit/rules/files.md) · [docs/gnome-app-wrapper/README.md](./gnome-app-wrapper/README.md) · annex [archive/org-v1](./plan/archive/org-v1/) |
| nav-v1 | 2026-09-08 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` · annex [archive/nav-v1](./plan/archive/nav-v1/) |
| md-v2 | 2026-09-08 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` |
| md-v1 | 2026-09-07 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |
| repo-v6 | 2026-09-07 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |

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
