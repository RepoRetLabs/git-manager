---
title: "Git Manager — Active Workboard"
description: "Live multi-phase board. Column shape follows repo-kit (Decisions, File, Draft) and keeps Commit. Path stays docs/WORKBOARD.md."
version: "1.637.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../kit/rules/workboard.md
  - ../kit/RULES.md
  - ../CHANGELOG.md
  - ./concept/PLAN-CONCEPT.md
last_updated: "2026-10-29"
---

# Workboard

Open multi-phase work. One program is active at a time.

**Updated:** 2026-10-29  
**Primary program:** `none`  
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
| **Goal** | — |
| **Base** | This board |
| **L4 docs to update** | — |
| **Optional annex** | — |
| **Smoke / gates** | — |

### Decisions

| Rule | Owner |
|------|--------|
| — | — |

### Phases

| ID | Work | File | Draft | Status | Commit | Notes |
|----|------|------|-------|--------|--------|-------|
| — | — | — | — | — | — | — |

### Progress log (newest first, max ~15 lines)

- 2026-10-29 **No active program.** Failure history, future optimizations, and the timing-test list were removed. They were not a program.
- 2026-10-29 **No active program.** The long road is parked at [product-road](./plan/product-road/WORKBOARD.md). Phases and bug sessions stay on those version boards.
- 2026-10-28 **No active program.** Release 0.6.0 is in CHANGELOG. The phase table is empty.

## Deferred

| ID | Note |
|----|------|
| — | — |

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| [files-list-v1](./plan/archive/files-list-v1/README.md) | 2026-10-28 | Files list, trash undo, and OS open at `2b5335af` |
| [markdown-enhancement-2](./research/archive/markdown-enhancement-2/README.md) | 2026-10-28 | `p4`–`p16` at `f621512a` |
| [core-host-v1](./plan/core-host-v1/README.md) | 2026-10-25 | Host split `53f9d9f8` |
| [md-fix-v1](./plan/archive/md-fix-v1/) | 2026-10-21 | Drop, YAML, spell, helper, pictures, light print |
| [markdown-enhance-v2](./plan/archive/markdown-enhance-v2/) | 2026-10-20 | `duo-link` is `8d45523e` |

## Not on this board

| Concern | Where |
|---------|--------|
| Mission / shipped stack | [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) (no root `PLAN.md`) |
| Finished markdown order | [markdown-enhancement-2](./research/archive/markdown-enhancement-2/README.md) |
| Parked plan packs | [duo-motion-v1](./plan/duo-motion-v1/), [md-modular-v1](./plan/md-modular-v1/), [core-host-v1](./plan/core-host-v1/README.md) |
| Product road | [product-road](./plan/product-road/WORKBOARD.md). Parked. Not the active program. Bug sessions stay on the version boards |
| Zip and 7z browsing | [archive-browse-v1](./plan/product-road/archive-browse-v1/WORKBOARD.md). Version 0.16.0 on that road |
| Core / host map | [core-host-architecture](./research/core-host-architecture/README.md) |
| Kit law | [kit/RULES.md](../kit/RULES.md) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Deep history | [plan/archive](./plan/archive/) |
| Session order | `AGENTS.md` |

## Document history

| Version | Notes |
|---------|--------|
| 1.637.0 | Drop the failure-history, optimizations, and timing-test notes (2026-10-29) |
| 1.636.0 | Point at the parked product road. No active program (2026-10-29) |
| 1.635.0 | No active program. Release 0.6.0 is in CHANGELOG (2026-10-28) |
| 1.634.0 | `files-list-v1` recorded at `2b5335af` (2026-10-28) |
| 1.633.0 | No active program. `files-list-v1` archived. The phase table is empty (2026-10-28) |
| 1.632.0 | `launch-jail` through `open-native` done. Commit — (2026-10-28) |
| 1.631.0 | Open checkpoint. `launch-jail` through `preview-gate`, then `open-native` (2026-10-28) |
| 1.630.0 | `open-native` order of operations is open-native.md (2026-10-28) |
| 1.629.0 | `open-native` open. Double-click and preview **Open** use the OS default app (2026-10-28) |
| 1.628.0 | Files Ctrl+Z, outside paste, drag acceleration, and row hover (2026-10-28) |
| 1.627.0 | `files-list-v1` done. Gap, tail, drag scroll, copy, paste, undo delete, folder marks (2026-10-28) |
| 1.626.0 | `files-list-v1` open. Files gap, tail, drag scroll, copy, paste, undo delete, folder marks (2026-10-28) |
| 1.625.0 | No active program. `markdown-enhancement-2` closed. The phase table is empty (2026-10-28) |
| 1.624.0 | `p11`–`p16` recorded at `f621512a` (2026-10-28) |
| 1.623.0 | `p16` done. File 1 keeps its scroller when a second file opens (2026-10-28) |
| 1.622.0 | `p16` open. One scroller per slot (2026-10-28) |
| 1.621.0 | `p15` done. The kept buffer stays loaded. An empty preview box paints (2026-10-28) |
| 1.620.0 | `p15` open. One preview writer. The painted record travels with the widgets (2026-10-28) |
| 1.619.0 | `p14` done. The open preview is reused between one file and two (2026-10-27) |
| 1.618.0 | `p13` done. Ctrl is read on press. Next is `p14` (2026-10-27) |
| 1.617.0 | `p13` and `p14` open. Ctrl+Click other-pane link and one-to-two pane reuse (2026-10-27) |
| 1.616.0 | `p11` and `p12` done. File 2 enters and leaves at the right edge. Duo typing is on (2026-10-27) |
| 1.615.0 | `p10` commit is `a893c6fa` (2026-10-27) |
| 1.614.0 | `p10` done. Next is `p11` (2026-10-27) |
| 1.613.0 | `p7`–`p9` done. Next is `p10` (2026-10-26) |
| 1.612.0 | `p6` done. Next is `p7` (2026-10-26) |
| 1.611.0 | `p5` done. Next is `p6` (2026-10-26) |
| 1.610.0 | `markdown-enhancement-2` is primary. `p4` done. `p5`–`p12` queued. `core-host-v1` closed (2026-10-25) |
| 1.609.0 | `p11-payload` done. Debian packaging is `packaging/linux/debian/deb13/` (2026-10-24) |
| 1.608.0 | `p10-host-rest` done. Tools host leaves and the spell checker split (2026-10-24) |
| 1.607.0 | `p9-app-shell` done. Files tree moved whole (2026-10-24) |
| 1.606.0 | `p8-library-jobs` done (2026-10-24) |
