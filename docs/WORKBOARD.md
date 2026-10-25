---
title: "Git Manager — Active Workboard"
description: "Live multi-phase board. Column shape follows repo-kit (Decisions, File, Draft) and keeps Commit. Path stays docs/WORKBOARD.md."
version: "1.609.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../kit/rules/workboard.md
  - ../kit/RULES.md
  - ./plan/core-host-v1/README.md
  - ./research/core-host-architecture/README.md
  - ../CHANGELOG.md
  - ./concept/PLAN-CONCEPT.md
last_updated: "2026-10-24"
---

# Workboard

Open multi-phase work. One program is active at a time.

**Updated:** 2026-10-24  
**Primary program:** `core-host-v1`  
**Rules:** [kit/rules/workboard.md](../kit/rules/workboard.md)

| Status | Meaning |
|--------|---------|
| `open` | Not started |
| `active` | Current phase (prefer exactly one) |
| `blocked` | Waiting on a decision |
| `done` | Finished |
| `cancelled` | Dropped |
| `deferred` | Parked |

The board path stays `docs/WORKBOARD.md`. Columns follow upstream [repo-kit WORKBOARD.md](https://github.com/shainemeister/repo-kit/blob/main/WORKBOARD.md) (Decisions, File, Draft) and keep **Commit** plus **Recently completed**.

## Active program

| Field | Value |
|-------|--------|
| **Goal** | Core / host rewire. `p3` through `p11` are done. Parent still fills the commit SHAs. |
| **Base** | Research pack `docs/research/core-host-architecture/` (`c7f37885`) |
| **L4 docs to update** | `kit/RULES.md`, `kit/rules/architecture.md`, `kit/rules/files.md`, `kit/rules/workboard.md`, `CHANGELOG.md` |
| **Optional annex** | [docs/plan/core-host-v1/](./plan/core-host-v1/README.md) |
| **Smoke / gates** | Docs-only. No product compile. |

### Decisions

| Rule | Owner |
|------|--------|
| Native UI per OS; GTK 4 is the shipped Linux host | [architecture.md](../kit/rules/architecture.md) · [RULES.md](../kit/RULES.md) |
| Host path allowed; do not empty-scaffold foreign hosts | [files.md](../kit/rules/files.md) |
| Rust leaves are snake_case nouns; verbs are functions | [structure.md](./research/core-host-architecture/structure.md) |
| Density stays a report | [code-density.md](../kit/rules/code-density.md) |
| One payload OS per artifact | [channels.md](./research/core-host-architecture/channels.md) |
| Board stays under `docs/`; Commit column stays | [workboard.md](../kit/rules/workboard.md) |

### Phases

| ID | Work | File | Draft | Status | Commit | Notes |
|----|------|------|-------|--------|--------|-------|
| `p0-board` | Adopt repo-kit board columns on `docs/WORKBOARD.md` | `docs/WORKBOARD.md` | — | `done` | — | Parent fills SHA |
| `p1-remap` | High-level placement map | `docs/plan/core-host-v1/README.md` | `docs/plan/core-host-v1/README.md` | `done` | — | No source moves |
| `p2-kit` | Architecture, files, hub UI, workboard law | `kit/rules/architecture.md` | — | `done` | — | Cites research; does not replace the hub with upstream RULES 3.5 |
| `p3-fence` | Import fence on modules that are already host-free | `src/host_fence.rs` | [splits](./plan/core-host-v1/splits.md) | `done` | — | `cargo test host_fence` 3 passed. Also SourceView. No tree rename |
| `p4-markdown` | Move whole GTK markdown leaves to `host/linux/common/markdown/` | `src/host/linux/common/markdown/` | [splits](./plan/core-host-v1/splits.md) | `done` | — | Eleven leaves moved. Host-fence still passes. Scan failures are pre-existing |
| `p5-github` | Split secret, soup, and GSettings adapters out of mixed GitHub leaves | `src/host/linux/common/github/` | [splits](./plan/core-host-v1/splits.md) | `done` | — | QA: github:: 161 passed. TokenStore stays core |
| `p6-preview` | Split preview leaves that mix jail or raster with a GDK or launch job | `src/host/linux/common/preview/` | [splits](./plan/core-host-v1/splits.md) | `done` | — | QA: preview:: 141 passed |
| `p7-worktree` | Promote host-free leaves. Split excludes watch and review dialog | `src/host/linux/common/worktree/` | [splits](./plan/core-host-v1/splits.md) | `done` | — | Editor moves whole. `policy.rs` and `pins.rs` stay core |
| `p8-library-jobs` | Split recents, trash, and cache-dir probes from library | `src/host/linux/common/library/` | [splits](./plan/core-host-v1/splits.md) | `done` | — | Jobs moved whole. QA: library:: 108, jobs:: 9, host_fence 3. Parent fills SHA |
| `p9-app-shell` | Split job-mixed window leaves. Move `files_tree.rs` whole | `src/github/sync_plan.rs` | [splits](./plan/core-host-v1/splits.md) | `done` | — | Files tree is `src/host/linux/common/ui/files_tree.rs`. Parent fills SHA |
| `p10-host-rest` | Host Tools under `linux/common/tools/`. Split `process.rs` | `src/host/linux/common/tools/` | [splits](./plan/core-host-v1/splits.md) | `done` | — | Notice text is `src/tools/task_notice.rs`. Spell checker stays core. No ConPTY or WinUI. Parent fills SHA |
| `p11-payload` | Rename packaging to `packaging/linux/debian/deb13/` | `packaging/linux/debian/deb13/` | [splits](./plan/core-host-v1/splits.md) | `done` | — | Host code stays `linux/common`. data/ and certification/ stayed put |

### Progress log (newest first, max ~15 lines)

- 2026-10-24 **`p11-payload` done.** Debian packaging is `packaging/linux/debian/deb13/`. QA passed after the plan row was retargeted. No next phase.
- 2026-10-24 **`p10-host-rest` done.** VTE, slide, and the busy probe are under `src/host/linux/common/tools/`. Spell checker stayed core.
- 2026-10-24 **`p9-app-shell` done.** Sync plan, sync graph, picker facts, and repo path are core. Files tree is `src/host/linux/common/ui/files_tree.rs`.
- 2026-10-24 **`p8-library-jobs` done.** Library host adapters and the job runner moved. QA: library:: 108, jobs:: 9, host_fence 3.
- 2026-10-24 **`p7-worktree` done.** Editor, scroll, excludes watch, and the review dialog are under `src/host/linux/common/worktree/`.
- 2026-10-24 **`p7-worktree` done.** Editor moved whole. QA passed on the new core halves.
- 2026-10-24 **`p6-preview` done.** QA preview:: 141 passed.
- 2026-10-24 **`p5-github` done.** Adapters under `src/host/linux/common/github/`. QA 161 passed.
- 2026-10-24 **`p4-markdown` done.** GTK leaves live under `src/host/linux/common/markdown/`. QA passed.
- 2026-10-24 **`p3-fence` done.** `src/host_fence.rs`. `cargo test host_fence` 3 passed.
- 2026-10-24 **Fidelity audit.** Phase notes corrected. Split list is [plan/core-host-v1/splits.md](./plan/core-host-v1/splits.md). Still no source moves.
- 2026-10-24 **Rewire order recorded.** `p3-fence` through `p11-payload` are `open`. None is `active`. No source moves.
- 2026-10-24 **`core-host-v1` registered.** `p0`–`p2` written. `md-modular-v1` `m5` parked.
- 2026-10-22 **`md-modular-v1` `m0`–`m4` done** (`486a1da0`). `m5` was active (Link Helper). Parked when `core-host-v1` became primary.

## Deferred

| ID | Note |
|----|------|
| `md-modular-v1` / `m5-p4-link-panel-fix` | Link Helper in `src/markdown/link_panel.rs`. Was `active` on 2026-10-22. Annex [plan/md-modular-v1](./plan/md-modular-v1/). |
| `review-close` | Display soak on the 0.5.0 tree. DBG16 stays in [FAILURE-HISTORY.md](./FAILURE-HISTORY.md). |
| `duo-motion-v1` | Two-file load and Tools motion. Annex [plan/duo-motion-v1](./plan/duo-motion-v1/). |

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| [md-fix-v1](./plan/archive/md-fix-v1/) | 2026-10-21 | Drop, YAML, spell, helper, pictures, light print |
| [markdown-enhance-v2](./plan/archive/markdown-enhance-v2/) | 2026-10-20 | `duo-link` is `8d45523e` |
| [markdown-enhance-v1](./plan/archive/markdown-enhance-v1/) | 2026-10-20 | Print `b1cf0a04` |
| [duo-polish-v1](./plan/archive/duo-polish-v1/) | 0.5.0 | Number circle, split tuck, wrap hold |
| [duo-display-v1](./plan/archive/duo-display-v1/) | 0.5.0 | Reflow, first-slice open, one split header |

## Not on this board

| Concern | Where |
|---------|--------|
| Mission / shipped stack | [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) (no root `PLAN.md`) |
| Working architecture map | [core-host-architecture](./research/core-host-architecture/README.md) |
| Kit law | [kit/RULES.md](../kit/RULES.md) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Deep history | [plan/archive](./plan/archive/) |
| Session order | `AGENTS.md` |

## Document history

| Version | Notes |
|---------|--------|
| 1.609.0 | `p11-payload` done. Debian packaging is `packaging/linux/debian/deb13/` (2026-10-24) |
| 1.608.0 | `p10-host-rest` done. Tools host leaves and the spell checker split. `p11-payload` stays open (2026-10-24) |
| 1.607.0 | `p9-app-shell` done. Core facts split out of the window leaves. Files tree moved whole (2026-10-24) |
| 1.606.0 | `p8-library-jobs` done. Library host adapters and the job runner moved. `p9-app-shell` stays open (2026-10-24) |
| 1.604.0 | Audit versus the architecture pack. Split list recorded. Phase notes corrected (2026-10-24) |
| 1.603.0 | `p3-fence` through `p11-payload` recorded as `open`. No source moves (2026-10-24) |
| 1.602.0 | `core-host-v1` primary. Repo-kit columns. `md-modular-v1` m5 parked (2026-10-24) |
| 1.601.0 | `md-modular-v1` m0–m4 done; m5 active (2026-10-22) |
