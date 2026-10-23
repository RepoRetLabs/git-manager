---
title: "Markdown enhancement 2 workboard"
description: "Phase status for the implementation order in this research folder. Not the live product workboard."
version: "0.1.6"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - PLAN.md
  - docs/plan/README.md
  - ../markdown-enhancement/LOG.md
  - ../../WORKBOARD.md
last_updated: "2026-10-22"
---

# Workboard

Order for the log. Live product status stays [docs/WORKBOARD.md](../../WORKBOARD.md). This file is not a second execution board until that board registers a program.

**Updated:** 2026-10-22  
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
| **Goal** | Repair parser nouns, helper geometry, the link helper, picture paths, YAML frontmatter, print, and two-file slides, in the order in PLAN.md |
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
| p4 | Keep the Link Helper open | blocked | [p4](docs/plan/p4-link-helper-open.md) |
| p5 | One popover chrome, and a 2 px gap | open | [p5](docs/plan/p5-popover-chrome.md) |
| p6 | Preview a `../` picture | open | [p6](docs/plan/p6-picture-climb.md) |
| p7 | YAML gaps, hidden and shown | open | [p7](docs/plan/p7-yaml-gaps.md) |
| p8 | Frontmatter words | open | [p8](docs/plan/p8-yaml-words.md) |
| p9 | Slide the YAML body | open | [p9](docs/plan/p9-yaml-slide.md) |
| p10 | Print the light preview | open | [p10](docs/plan/p10-print-preview.md) |
| p11 | Two-file slide, four directions | open | [p11](docs/plan/p11-duo-slide.md) |
| p12 | Two-file Editor edits | open | [p12](docs/plan/p12-duo-editor.md) |

p0 through p3 are done. p4 is reopened and blocked on `md-modular-v1` on [docs/WORKBOARD.md](../../WORKBOARD.md), which moves all Markdown GTK modules out of `src/worktree/` into `src/markdown/` and splits `md_helper.rs` into `helper.rs` and `link_panel.rs` before any further Link Helper changes.

## Document history

| Version | Notes |
|---------|--------|
| 0.1.6 | p4 reopened and blocked on `md-modular-v1` (2026-10-22) |
| 0.1.5 | p4 done. Next is p5 (2026-10-22) |
| 0.1.4 | p2 and p3 done. p4 is next (2026-10-22) |
| 0.1.3 | Collapse uses measured buttons and the mode slot (2026-10-22) |
| 0.1.2 | Pill tracks the editor host. Full screen and p3 remain (2026-10-22) |
| 0.1.1 | p2 and p3 reopened. The overlay slot is not the Editor toolbar (2026-10-21) |
| 0.1.0 | Phase status for this order (2026-10-21) |
