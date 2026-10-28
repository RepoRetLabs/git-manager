---
title: "Git Manager — Active Workboard"
description: "Live multi-phase board. Column shape follows repo-kit (Decisions, File, Draft) and keeps Commit. Path stays docs/WORKBOARD.md."
version: "1.624.0"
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
last_updated: "2026-10-28"
---

# Workboard

Open multi-phase work. One program is active at a time.

**Updated:** 2026-10-28  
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
| **Goal** | Finish the markdown enhancement order. `p4`–`p16` are done. |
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
| Ctrl+Click on a Markdown link opens the target in the other pane. Read Ctrl on the capture press, then the seat keyboard | [p13](./research/markdown-enhancement-2/docs/plan/p13-duo-link-ctrl.md) |
| Between one file and two, the kept file reuses its preview widget and scroller. No rebuild and no disk re-read, both ways | [p14](./research/markdown-enhancement-2/docs/plan/p14-duo-pane-reuse.md) |
| A feature that does not need to redraw or refresh does not | [p14](./research/markdown-enhancement-2/docs/plan/p14-duo-pane-reuse.md) |
| With two files picked, a third Ctrl+Click in Files adds a third pick | [p14](./research/markdown-enhancement-2/docs/plan/p14-duo-pane-reuse.md) |
| A parked pair stays while Tools is narrow | [p13](./research/markdown-enhancement-2/docs/plan/p13-duo-link-ctrl.md) |
| One preview tree has one painted record. Moving it does not repaint it. An empty box is not already painted | [p15](./research/markdown-enhancement-2/docs/plan/p15-preview-owner.md) |
| File 1 keeps the scroller already on screen. File 2 is the only new column. Scroll is not copied | [p16](./research/markdown-enhancement-2/docs/plan/p16-one-scroller.md) |

### Phases

| ID | Work | File | Draft | Status | Commit | Notes |
|----|------|------|-------|--------|--------|-------|
| `p4` | Keep the Link Helper open across a file choice and the heading list | `src/host/linux/common/markdown/link_panel.rs` | [p4](./research/markdown-enhancement-2/docs/plan/p4-link-helper-open.md) | `done` | `fd0c03cf` | Confirmed working. Was `md-modular-v1` `m5` |
| `p5` | One popover chrome, and a 2 px gap | `src/host/linux/common/markdown/helper.rs` | [p5](./research/markdown-enhancement-2/docs/plan/p5-popover-chrome.md) | `done` | `7e47cc40` | Helper menus, code block submenu, More toggle, and popover chrome |
| `p6` | Preview a `../` picture | `src/markdown/paths.rs` | [p6](./research/markdown-enhancement-2/docs/plan/p6-picture-climb.md) | `done` | `ed6abe74` | Preview call stays in the host preview leaf |
| `p7` | YAML gaps, hidden and shown | `src/host/linux/common/markdown/yaml_view.rs` | [p7](./research/markdown-enhancement-2/docs/plan/p7-yaml-gaps.md) | `done` | `da232509` | Collapsed heading top margin and shown YAML text height |
| `p8` | Frontmatter words | `src/host/linux/common/markdown/yaml_view.rs` | [p8](./research/markdown-enhancement-2/docs/plan/p8-yaml-words.md) | `done` | `da232509` | `YAML - Frontmatter`, `Hide - Frontmatter`, and `frontmatter` copy |
| `p9` | Slide the YAML body | `src/host/linux/common/markdown/yaml_view.rs` | [p9](./research/markdown-enhancement-2/docs/plan/p9-yaml-slide.md) | `done` | `da232509` | `SlideDown` revealer without locking height mid-slide |
| `p10` | Print the light preview | `src/host/linux/common/markdown/printer.rs` | [p10](./research/markdown-enhancement-2/docs/plan/p10-print-preview.md) | `done` | `a893c6fa` | In-app Print Preview, pure-Rust pages, and vector PDF. Text layer follow-up is `9c059230`. The phase brief still describes a snapshot |
| `p11` | Two-file slide, four directions | `src/host/linux/common/markdown/split.rs` | [p11](./research/markdown-enhancement-2/docs/plan/p11-duo-slide.md) | `done` | `f621512a` | File 2 enters and leaves at the right edge. Narrow Tools tuck stays |
| `p12` | Two-file Editor edits | `src/host/linux/common/worktree/editor.rs` | [p12](./research/markdown-enhancement-2/docs/plan/p12-duo-editor.md) | `done` | `f621512a` | Non-Markdown and Markdown Editor sides accept typing |
| `p13` | Ctrl+Click on a link opens the target in the other pane | `src/host/linux/common/markdown/preview.rs` | [p13](./research/markdown-enhancement-2/docs/plan/p13-duo-link-ctrl.md) | `done` | `f621512a` | Ctrl is read on the capture press. The fallback is the seat keyboard. Parked-pair and Wayland checks remain manual |
| `p14` | Reuse the open pane between one file and two | `src/host/linux/common/worktree/editor.rs`, `src/host/linux/common/ui/files_tree.rs` | [p14](./research/markdown-enhancement-2/docs/plan/p14-duo-pane-reuse.md) | `done` | `f621512a` | The open preview moves into file 1 and back. The kept file is not read again. A third Files pick still summarizes |
| `p15` | One preview writer for the kept markdown file | `src/host/linux/common/worktree/editor.rs` | [p15](./research/markdown-enhancement-2/docs/plan/p15-preview-owner.md) | `done` | `f621512a` | The kept buffer stays loaded. An empty preview box paints. No new leaf |
| `p16` | One scroller per slot | `src/host/linux/common/worktree/editor.rs` | [p16](./research/markdown-enhancement-2/docs/plan/p16-one-scroller.md) | `done` | `f621512a` | File 1's preview scroller is the left column. File 2 starts at the top. The editor scroll stays on its scroller |

### Progress log (newest first, max ~15 lines)

- 2026-10-28 **`p16` done.** File 1's preview scroller is the left column. File 2 starts at the top. Replacing one side scrolls only that side. In Split, the editor scroll stays on its scroller. Commit `f621512a`.
- 2026-10-28 **`p16` registered.** One scroller per slot. File 1 keeps the scroller already on screen. Status `open`.
- 2026-10-28 **`p15` done.** The kept file's text stays in the compare buffer. An empty preview box paints again. Commit `f621512a`.
- 2026-10-28 **`p15` registered.** One preview writer. The painted record travels with the widgets. An empty box is not already painted. Status `open`.
- 2026-10-27 **`p14` done.** One file to two keeps the open preview and does not read that file again. Two back to one puts the same preview back. A kept side does not start another stream.
- 2026-10-27 **`p13` done.** Ctrl+Click is read on the capture press and falls back to the seat keyboard. One open file opens the second pane; each compare side opens the other. Parked-pair and Wayland checks remain manual. Next is `p14`.
- 2026-10-27 **`p13` and `p14` registered.** Both are `open`. Ctrl+Click opens the target in the other pane (`preview.rs`). One file and two files reuse the kept preview widget and scroller (`editor.rs`, `files_tree.rs`). A new leaf waits on a structure ruling for those three files.
- 2026-10-27 **`p11` and `p12` done.** File 2 slides in from the right and leaves that way. A slot change stays in place. Non-Markdown and Markdown Editor sides accept typing. Narrow Tools tuck stays.
- 2026-10-27 **`p10` done** (`a893c6fa`). In-app Print Preview and vector PDF. Text layer follow-up is `9c059230`. Next is `p11`.
- 2026-10-26 **`p7`–`p9` done** (`da232509`). YAML frontmatter gaps, `YAML - Frontmatter` / `Hide - Frontmatter` labels, and `SlideDown` revealer.
- 2026-10-26 **`p6` done** (`ed6abe74`). In-repository `..` picture climb resolves in `paths.rs` and paints in the preview.
- 2026-10-26 **`p5` done** (`7e47cc40`). Helper menus, code block submenu, More toggle, and popover chrome.
- 2026-10-25 **`markdown-enhancement-2` is primary.** `p4` is done. `p5`–`p12` are `open`. None is `active`.
- 2026-10-25 **`core-host-v1` complete.** Rewire is `53f9d9f8`. Icon sources are `598626f6`. Theme card is `10351782`.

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
