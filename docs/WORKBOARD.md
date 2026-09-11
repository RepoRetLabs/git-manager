---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.190.0"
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
last_updated: "2026-09-11"
---

# Workboard

**Updated:** 2026-09-11  
**Primary program:** md-v3  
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

## Active program — md-v3

Native GTK Split scroll-sync for Files-tab markdown (heading-span cue at 20%, magnet ends, caret follow, Index). Formula is Rust; WebKit/JS is mapping only.

| Field | Value |
|-------|--------|
| **Goal** | Editor and Viewer share one `ScrollAnchor` in Split; Index follows the same sample |
| **L4 docs to update** | CLI-GUIDE · CHANGELOG · PLAN-CONCEPT · `data/git-mgr.1` · gschema · authority map · src-map (from S1) |
| **Optional annex** | [docs/plan/md-v3/](./plan/md-v3/) |
| **Smoke / gates** | Docs author checklist on S0. Product phases: `cargo fmt --check`; kit clippy; `cargo test --all-targets` (not Domain A/B); `cargo audit`; named T-IDs |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| S0 | Annex + OOO (native map, QA T1–T53) | `done` | `667f3a0` | Annex + indexes |
| S1 | GTK-free `ScrollAnchor` + `ScrollGate` | `done` | `00a72c1` | T1–T20; no GTK wiring |
| S2 | Heading source lines on IR | `done` | `9ab1605` | 1-based full-buffer line; FM offset |
| S3 | Split wiring, GSettings, echo lock | `done` | `569a8fd` | Split only; 16ms gate; Y cache |
| S4 | Magnet apply, 200ms caret, last-line snap | `done` | `43802e8` | Mid-doc `p` stays out of `y_at` |
| S5 | Index list, follow, click lock/flash | `active` | — | List scroll does not move document |

### Progress log (newest first, max ~15 lines)

- 2026-09-11 **md-v3 S4** `43802e8` magnet ends + 200ms caret (T41–T45). **S5** Index next.
- 2026-09-11 **md-v3 S3** `569a8fd` Split `scroll-sync` wiring (T28–T40).
- 2026-09-11 **md-v3 S2** `9ab1605` heading `line` on IR (T21–T27).
- 2026-09-11 **md-v3 S1** `00a72c1` GTK-free `ScrollAnchor` + `ScrollGate` (T1–T20).
- 2026-09-11 **md-v3** opened. S0 `667f3a0`.
- 2026-09-11 **quality-v1 complete.** Annex [archive/quality-v1](./plan/archive/quality-v1/). P8 `d1fecb9`.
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
| quality-v1 | 2026-09-11 | [src/README.md](../src/README.md) · [src-map](./project_build/src-map.md) · annex [archive/quality-v1](./plan/archive/quality-v1/) |
| org-v1 | 2026-09-11 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [files.md](../kit/rules/files.md) · [docs/gnome-app-wrapper/README.md](./gnome-app-wrapper/README.md) · annex [archive/org-v1](./plan/archive/org-v1/) |
| nav-v1 | 2026-09-08 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` · annex [archive/nav-v1](./plan/archive/nav-v1/) |
| md-v2 | 2026-09-08 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` |
| md-v1 | 2026-09-07 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · [SECURITY.md](../SECURITY.md) |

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
