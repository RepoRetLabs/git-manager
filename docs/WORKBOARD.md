---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.196.0"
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
last_updated: "2026-09-12"
---

# Workboard

**Updated:** 2026-09-12  
**Primary program:** runtime-v1  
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

## Active program — runtime-v1

| Field | Value |
|-------|--------|
| **Goal** | Clear GTK CSS parser errors that drop Tools pulse/glow; stop History Pango markup warnings on `&` |
| **L4 docs to update** | [CLI-GUIDE.md](../CLI-GUIDE.md) · [CHANGELOG.md](../CHANGELOG.md) on product phases |
| **Optional annex** | [docs/plan/runtime-v1/](./plan/runtime-v1/) |
| **Smoke / gates** | `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets`; certify pair on compile; run-dev without owned `Theme parser error` |

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0 | Annex + log classification | `done` | `fb98b08` | Exit: OOO linked; no product code |
| P1 | GTK-legal `theme-selector.css` + keyframe split | `done` | `1b5533a` | T1–T4; GTK 4.18 parses theme CSS |
| P2 | picker.rs + TOOLS_PANE_CSS illegal properties | `done` | `bc47724` | T5–T6 |
| P3 | Done-glow paint target if P1 does not pulse | `done` | `b422bdb` | T7: icon-shadow + 16px halo |
| P4 | History expander markup order + escape | `done` | — | T8–T9; markup off before subtitle |

### Progress log (newest first, max ~15 lines)

- 2026-09-12 **runtime-v1 P4** History expander plain-text subtitle. Program complete; archive next.
- 2026-09-12 **runtime-v1 P3** `b422bdb` halo + `-gtk-icon-shadow` done-glow.
- 2026-09-12 **runtime-v1 P2** `bc47724` picker + Tools pane CSS GTK-legal.
- 2026-09-12 **runtime-v1 P1** `1b5533a` theme CSS GTK-legal; split pulse/glow keyframes.
- 2026-09-12 Registered **runtime-v1**. P0 annex `fb98b08`.
- 2026-09-11 **md-v3 complete.** Annex [archive/md-v3](./plan/archive/md-v3/). S5 `e269657`.
- 2026-09-11 **md-v3 S4** `43802e8` magnet ends + 200ms caret (T41–T45).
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
| md-v3 | 2026-09-11 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` · annex [archive/md-v3](./plan/archive/md-v3/) |
| quality-v1 | 2026-09-11 | [src/README.md](../src/README.md) · [src-map](./project_build/src-map.md) · annex [archive/quality-v1](./plan/archive/quality-v1/) |
| org-v1 | 2026-09-11 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [files.md](../kit/rules/files.md) · [docs/gnome-app-wrapper/README.md](./gnome-app-wrapper/README.md) · annex [archive/org-v1](./plan/archive/org-v1/) |
| nav-v1 | 2026-09-08 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` · annex [archive/nav-v1](./plan/archive/nav-v1/) |
| md-v2 | 2026-09-08 | [CHANGELOG.md](../CHANGELOG.md) · [README.md](../README.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` |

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
