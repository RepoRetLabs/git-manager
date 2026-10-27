---
title: "Git Manager — Active Workboard"
description: "Live multi-phase board. Column shape follows repo-kit (Decisions, File, Draft) and keeps Commit. Path stays docs/WORKBOARD.md."
version: "1.614.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../kit/rules/workboard.md
  - ../kit/RULES.md
  - ./research/markdown-enhancement-2/PLAN.md
  - ./research/markdown-enhancement/LOG.md
  - ../CHANGELOG.md
  - ./concept/PLAN-CONCEPT.md
last_updated: "2026-10-27"
---

# Workboard

Open multi-phase work. One program is active at a time.

**Updated:** 2026-10-27  
**Primary program:** `markdown-enhancement-2`  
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
| **Goal** | Finish the markdown enhancement order. `p4`–`p10` are done. Next is `p11`. `p12` stays queued. |
| **Base** | [PLAN.md](./research/markdown-enhancement-2/PLAN.md) · [LOG.md](./research/markdown-enhancement/LOG.md) |
| **L4 docs to update** | `CLI-GUIDE.md` and `CHANGELOG.md` when a phase changes a label, a click, or a write. `SECURITY.md` only if a link confirm changes |
| **Optional annex** | Briefs under [markdown-enhancement-2/docs/plan/](./research/markdown-enhancement-2/docs/plan/) |
| **Smoke / gates** | Fail-first for a behavior change, then `cargo fmt --check`, kit clippy, and `cargo test` for the phase filter |

### Decisions

| Rule | Owner |
|------|--------|
| One job per leaf. Do not split on line count alone | [code-density.md](../kit/rules/code-density.md) |
| Markdown GTK leaves stay on the Linux host | [architecture.md](../kit/rules/architecture.md) |
| No new widget file per button or popover | [PLAN.md](./research/markdown-enhancement-2/PLAN.md) |
| `p5` waits until the Link Helper stays open | This board. `p4` is that gate |

### Phases

| ID | Work | File | Draft | Status | Commit | Notes |
|----|------|------|-------|--------|--------|-------|
| `p4` | Keep the Link Helper open across a file choice and the heading list | `src/host/linux/common/markdown/link_panel.rs` | [p4](./research/markdown-enhancement-2/docs/plan/p4-link-helper-open.md) | `done` | `fd0c03cf` | Confirmed working. Was `md-modular-v1` `m5` |
| `p5` | One popover chrome, and a 2 px gap | `src/host/linux/common/markdown/helper.rs` | [p5](./research/markdown-enhancement-2/docs/plan/p5-popover-chrome.md) | `done` | `7e47cc40` | Helper menus, code block submenu, More toggle, and popover chrome |
| `p6` | Preview a `../` picture | `src/markdown/paths.rs` | [p6](./research/markdown-enhancement-2/docs/plan/p6-picture-climb.md) | `done` | `ed6abe74` | Preview call stays in the host preview leaf |
| `p7` | YAML gaps, hidden and shown | `src/host/linux/common/markdown/yaml_view.rs` | [p7](./research/markdown-enhancement-2/docs/plan/p7-yaml-gaps.md) | `done` | `da232509` | Collapsed heading top margin and shown YAML text height |
| `p8` | Frontmatter words | `src/host/linux/common/markdown/yaml_view.rs` | [p8](./research/markdown-enhancement-2/docs/plan/p8-yaml-words.md) | `done` | `da232509` | `YAML - Frontmatter`, `Hide - Frontmatter`, and `frontmatter` copy |
| `p9` | Slide the YAML body | `src/host/linux/common/markdown/yaml_view.rs` | [p9](./research/markdown-enhancement-2/docs/plan/p9-yaml-slide.md) | `done` | `da232509` | `SlideDown` revealer without locking height mid-slide |
| `p10` | Print the light preview | `src/host/linux/common/markdown/printer.rs` | [p10](./research/markdown-enhancement-2/docs/plan/p10-print-preview.md) | `done` | — | In-app Print Preview, pure-Rust pages, and vector PDF. The phase brief still describes a snapshot |
| `p11` | Two-file slide, four directions | `src/host/linux/common/markdown/split.rs` | [p11](./research/markdown-enhancement-2/docs/plan/p11-duo-slide.md) | `open` | — | Next. Open, wide Tools, close file 2, close file 1 |
| `p12` | Two-file Editor edits | `src/host/linux/common/worktree/editor.rs` | [p12](./research/markdown-enhancement-2/docs/plan/p12-duo-editor.md) | `open` | — | Turns editing on. No new `duo_edit.rs` |

### Progress log (newest first, max ~15 lines)

- 2026-10-27 **`p10` done.** In-app Print Preview and vector PDF. Next is `p11`.
- 2026-10-26 **`p7`–`p9` done** (`da232509`). YAML frontmatter gaps, `YAML - Frontmatter` / `Hide - Frontmatter` labels, and `SlideDown` revealer.
- 2026-10-26 **`p6` done** (`ed6abe74`). In-repository `..` picture climb resolves in `paths.rs` and paints in the preview.
- 2026-10-26 **`p5` done** (`7e47cc40`). Helper menus, code block submenu, More toggle, and popover chrome.
- 2026-10-25 **`markdown-enhancement-2` is primary.** `p4` is done. `p5`–`p12` are `open`. None is `active`.
- 2026-10-25 **`core-host-v1` complete.** Rewire is `53f9d9f8`. Icon sources are `598626f6`. Theme card is `10351782`.
- 2026-10-22 **`md-modular-v1` `m0`–`m4` done** (`486a1da0`). `m5` was the Link Helper grab. Confirmed done with `p4`.

## Deferred

| ID | Note |
|----|------|
| `review-close` | Display soak on the 0.5.0 tree. DBG16 stays in [FAILURE-HISTORY.md](./FAILURE-HISTORY.md). |
| `duo-motion-v1` | Two-file load and Tools motion. Annex [plan/duo-motion-v1](./plan/duo-motion-v1/). |

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| [core-host-v1](./plan/core-host-v1/README.md) | 2026-10-25 | Host split `53f9d9f8` |
| [md-fix-v1](./plan/archive/md-fix-v1/) | 2026-10-21 | Drop, YAML, spell, helper, pictures, light print |
| [markdown-enhance-v2](./plan/archive/markdown-enhance-v2/) | 2026-10-20 | `duo-link` is `8d45523e` |
| [markdown-enhance-v1](./plan/archive/markdown-enhance-v1/) | 2026-10-20 | Print `b1cf0a04` |
| [duo-polish-v1](./plan/archive/duo-polish-v1/) | 0.5.0 | Number circle, split tuck, wrap hold |

## Not on this board

| Concern | Where |
|---------|--------|
| Mission / shipped stack | [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) (no root `PLAN.md`) |
| Phase briefs | [markdown-enhancement-2](./research/markdown-enhancement-2/WORKBOARD.md) is not the live board |
| Core / host map | [core-host-architecture](./research/core-host-architecture/README.md) |
| Kit law | [kit/RULES.md](../kit/RULES.md) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Deep history | [plan/archive](./plan/archive/) |
| Session order | `AGENTS.md` |

## Document history

| Version | Notes |
|---------|--------|
| 1.614.0 | `p10` done. Next is `p11` (2026-10-27) |
| 1.613.0 | `p7`–`p9` done. Next is `p10` (2026-10-26) |
| 1.612.0 | `p6` done. Next is `p7` (2026-10-26) |
| 1.611.0 | `p5` done. Next is `p6` (2026-10-26) |
| 1.610.0 | `markdown-enhancement-2` is primary. `p4` done. `p5`–`p12` queued. `core-host-v1` closed (2026-10-25) |
| 1.609.0 | `p11-payload` done. Debian packaging is `packaging/linux/debian/deb13/` (2026-10-24) |
| 1.608.0 | `p10-host-rest` done. Tools host leaves and the spell checker split (2026-10-24) |
| 1.607.0 | `p9-app-shell` done. Files tree moved whole (2026-10-24) |
| 1.606.0 | `p8-library-jobs` done (2026-10-24) |
