---
title: "Markdown enhancement 2 workboard"
description: "Phase status for the implementation order in this research folder. Not the live product workboard."
version: "0.1.16"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - PLAN.md
  - docs/plan/README.md
  - ../markdown-enhancement/LOG.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# Workboard

Order for the log. Live product status stays [docs/WORKBOARD.md](../../../WORKBOARD.md). This file is not a second execution board until that board registers a program.

**Updated:** 2026-10-28  
**Primary program:** markdown-enhancement-2  
**Rules:** Relations live in [PLAN.md](PLAN.md). Each row's issue, explanation, and recommendation live in the phase brief.

| Status | Meaning |
|--------|---------|
| `open` | Not started |
| `active` | Current phase (prefer exactly one) |
| `blocked` | Waiting on a decision |
| `done` | Finished |
| `cancelled` | Dropped |
| `deferred` | Parked |

## Active program

| Field | Value |
|-------|--------|
| **Goal** | Repair parser nouns, helper geometry, the link helper, picture paths, YAML frontmatter, print, two-file slides, Ctrl+Click other-pane links, one-to-two pane reuse, and one preview writer, in the order in PLAN.md |
| **Source** | [LOG.md](../markdown-enhancement/LOG.md) |
| **L4 docs to update** | `CLI-GUIDE.md` and `CHANGELOG.md` when a phase changes a label, a click, or a write. `SECURITY.md` only if a link confirm changes |
| **Optional annex** | docs/plan/ |
| **Gates** | Fail-first for a behavior change, then `cargo fmt --check`, kit clippy, and `cargo test` for the phase filter |

### Phases

| ID | Work | Status | Brief |
|----|------|--------|-------|
| p0 | `paths.rs` and `front_matter.rs` | done | [p0](docs/plan/p0-parser-nouns.md) |
| p1 | Drop the helper width request | done | [p1](docs/plan/p1-helper-width.md) |
| p2 | Center on the live Editor column | done | [p2](docs/plan/p2-helper-center.md) |
| p3 | Collapse buttons from the right | done | [p3](docs/plan/p3-helper-collapse.md) |
| p4 | Keep the Link Helper open | done | [p4](docs/plan/p4-link-helper-open.md) |
| p5 | One popover chrome, and a 2 px gap | done | [p5](docs/plan/p5-popover-chrome.md) |
| p6 | Preview a `../` picture | done | [p6](docs/plan/p6-picture-climb.md) |
| p7 | YAML gaps, hidden and shown | done | [p7](docs/plan/p7-yaml-gaps.md) |
| p8 | Frontmatter words | done | [p8](docs/plan/p8-yaml-words.md) |
| p9 | Slide the YAML body | done | [p9](docs/plan/p9-yaml-slide.md) |
| p10 | Print the light preview | done | [p10](docs/plan/p10-print-preview.md) |
| p11 | Two-file slide, four directions | done | [p11](docs/plan/p11-duo-slide.md) |
| p12 | Two-file Editor edits | done | [p12](docs/plan/p12-duo-editor.md) |
| p13 | Ctrl+Click on a link opens the target in the other pane | done | [p13](docs/plan/p13-duo-link-ctrl.md) |
| p14 | Reuse the open pane between one file and two | done | [p14](docs/plan/p14-duo-pane-reuse.md) |
| p15 | One preview writer for the kept markdown file | done | [p15](docs/plan/p15-preview-owner.md) |
| p16 | One scroller per slot | done | [p16](docs/plan/p16-one-scroller.md) |

p0 through p16 are done. Live status is [docs/WORKBOARD.md](../../../WORKBOARD.md).

## Document history

| Version | Notes |
|---------|--------|
| 0.1.16 | p16 done. File 1 keeps its scroller (2026-10-28) |
| 0.1.15 | p16 open. One scroller per slot (2026-10-28) |
| 0.1.14 | p15 done (2026-10-28) |
| 0.1.13 | p15 open. One preview writer (2026-10-28) |
| 0.1.12 | p14 done (2026-10-27) |
| 0.1.11 | p13 done. Next is p14 (2026-10-27) |
| 0.1.10 | p11 and p12 corrected to done. p13 and p14 open (2026-10-27) |
| 0.1.9 | p10 done. Next is p11 (2026-10-27) |
| 0.1.8 | p7 through p9 done. Next is p10 (2026-10-26) |
| 0.1.7 | p4 through p6 done. Next is p7 (2026-10-26) |
| 0.1.6 | p4 reopened and blocked on `md-modular-v1` (2026-10-22) |
| 0.1.5 | p4 done. Next is p5 (2026-10-22) |
| 0.1.4 | p2 and p3 done. p4 is next (2026-10-22) |
| 0.1.3 | Collapse uses measured buttons and the mode slot (2026-10-22) |
| 0.1.2 | Pill tracks the editor host. Full screen and p3 remain (2026-10-22) |
| 0.1.1 | p2 and p3 reopened. The overlay slot is not the Editor toolbar (2026-10-21) |
| 0.1.0 | Phase status for this order (2026-10-21) |
