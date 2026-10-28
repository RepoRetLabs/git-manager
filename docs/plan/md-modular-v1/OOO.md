---
title: "md-modular-v1 — order of operations"
description: "Owns goals, constraints, target src/markdown/ noun map, phased order of operations, and verification for moving Markdown GTK modules out of src/worktree/."
version: "1.0.0"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../../kit/rules/workboard.md
  - ../../../kit/rules/files.md
  - ../../../kit/rules/code-density.md
last_updated: "2026-10-22"
---

# md-modular-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Update the L4 rule in `kit/RULES.md` and `src/markdown/README.md` so `src/markdown/` is the canonical home for **all** Markdown modules (both GTK-free logic and Markdown-specific GTK widgets). |
| G2 | Move every Markdown-specific GTK module out of `src/worktree/` (`md_split.rs`, `md_index.rs`, `md_link_review.rs`, `md_preview.rs`, `md_print.rs`, `md_helper.rs`, plus `md_link_tests.rs` and `md_yaml_tests.rs`) into `src/markdown/` as three-layer noun modules (`src/markdown/<noun>.rs`). |
| G3 | Split multi-job, over-budget Markdown GTK files into single-job noun leaves under `src/markdown/` (`helper.rs` for the header toolbar vs `link_panel.rs` for the Link Helper popover; `preview.rs` vs `front_matter_view.rs`), with matching `<noun>_tests.rs` files instead of appending to `src/worktree/editor_tests.rs`. |
| G4 | Leave `p4` (Link Helper) and `p5`–`p12` paused until `md-modular-v1` is complete, then resume `p4` inside `src/markdown/link_panel.rs`. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Add a fourth directory layer (`src/markdown/gtk/...`) | Forbidden by [kit/rules/files.md](../../../kit/rules/files.md) (`src/<segment>/<module>`) |
| Split non-Markdown `src/worktree/editor.rs` chrome | Out of scope for the Markdown segment consolidation; `editor.rs` only drops its Markdown submodules and delegates to `crate::markdown::*` |
| Patch `p4` Link Helper behavior during the move phases | Behavior fixes wait until `link_panel.rs` is isolated in `m4-helper-and-link-panel` |

### Invariants (hard)

```text
1. Path shape is strictly three layers: src/markdown/<noun>.rs (and <noun>_tests.rs).
2. One job per module, stated in the first //! line; product modules target <= 800 lines (hard 1,500).
3. Directory indexes (src/markdown/README.md, src/worktree/README.md, src/README.md, src-map.md) update in the same change set as each move.
```

---

## 2. Target `src/markdown/` module map

| Current path in `src/worktree/` | Current lines | Target path in `src/markdown/` | Single job (`//!`) |
|---------------------------------|---------------|--------------------------------|--------------------|
| `src/worktree/md_split.rs` | 243 | `src/markdown/split.rs` | Markdown Viewer / Split / Editor mode and pane allocation |
| `src/worktree/md_index.rs` | 481 | `src/markdown/index.rs` | Markdown heading outline panel and overlay |
| `src/worktree/md_link_review.rs` | 187 | `src/markdown/link_review.rs` | Markdown link safety review popover |
| `src/worktree/md_link_tests.rs` | 399 | `src/markdown/link_review_tests.rs` | Link click and safety review tests (`#[cfg(test)]`) |
| `src/worktree/md_preview.rs` | 1,979 | `src/markdown/preview.rs` + `src/markdown/yaml_view.rs` | `preview.rs`: Markdown block/inline GTK widget builder. `yaml_view.rs`: Collapsible YAML frontmatter widget in the preview |
| `src/worktree/md_yaml_tests.rs` | 349 | `src/markdown/yaml_view_tests.rs` | YAML frontmatter preview widget tests (`#[cfg(test)]`) |
| `src/worktree/md_print.rs` | 1,118 | `src/markdown/printer.rs` | GTK `PrintOperation` and Cairo page draw for the open Markdown buffer (`print.rs` stays the GTK-free print item builder) |
| `src/worktree/md_helper.rs` | 2,230 | `src/markdown/helper.rs` + `src/markdown/link_panel.rs` | `helper.rs`: Editor header formatting bar, center, and overflow. `link_panel.rs`: Caret Link Helper popover, heading picker, file chooser, and placement |
| Markdown helper tests in `src/worktree/editor_tests.rs` | ~550 | `src/markdown/helper_tests.rs` + `src/markdown/link_panel_tests.rs` | Isolated unit/GTK tests for the header helper and Link Helper |

Existing GTK-free modules in `src/markdown/` (`front_matter.rs`, `insert.rs`, `links.rs`, `lists.rs`, `marks.rs`, `paths.rs`, `print.rs`, `scroll.rs`, `syntax.rs`, `tasks.rs` and their `*_tests.rs`) remain in place.

---

## 3. Phased order of operations

| ID | Phase | Allow list | Exit criterion |
|----|-------|------------|----------------|
| `m0-rules-contract` | Update `kit/RULES.md`, `src/README.md`, `src/markdown/README.md`, and research plans to lift the "no GTK in `src/markdown/`" ban | `kit/RULES.md`, `src/README.md`, `src/markdown/README.md`, `docs/research/archive/markdown-enhancement-2/**` | L4 docs state that `src/markdown/` owns both pure Markdown logic and Markdown GTK views under `src/markdown/<noun>.rs` |
| `m1-split-index-review` | Move `md_split.rs`, `md_index.rs`, `md_link_review.rs`, and `md_link_tests.rs` into `src/markdown/` (`split.rs`, `index.rs`, `link_review.rs`, `link_review_tests.rs`) | `src/markdown/**`, `src/worktree/**`, `src/worktree/README.md`, `src/markdown/README.md`, `docs/project_build/src-map.md` | Files moved with `git mv`, wired in `src/markdown/mod.rs`, `cargo fmt --check`, kit clippy, and `cargo test` green |
| `m2-preview-and-yaml` | Move `md_preview.rs` and `md_yaml_tests.rs` into `src/markdown/preview.rs`, `src/markdown/yaml_view.rs`, and `src/markdown/yaml_view_tests.rs` | `src/markdown/**`, `src/worktree/**`, `src/worktree/README.md`, `src/markdown/README.md`, `docs/project_build/src-map.md` | `preview.rs` and `yaml_view.rs` each have one job and sit within density budgets; all preview/YAML tests pass |
| `m3-printer` | Move `md_print.rs` into `src/markdown/printer.rs` | `src/markdown/**`, `src/worktree/**`, `src/worktree/README.md`, `src/markdown/README.md`, `docs/project_build/src-map.md` | `src/worktree/md_print.rs` removed; `src/markdown/printer.rs` owns the GTK print dialog; print tests pass |
| `m4-helper-and-link-panel` | Split `src/worktree/md_helper.rs` into `src/markdown/helper.rs` (toolbar) and `src/markdown/link_panel.rs` (Link Helper), and move helper/link-panel tests out of `src/worktree/editor_tests.rs` | `src/markdown/**`, `src/worktree/**`, `src/worktree/README.md`, `src/markdown/README.md`, `docs/project_build/src-map.md` | `src/worktree/md_helper.rs` removed; `helper.rs` and `link_panel.rs` are separate single-job nouns under 800 lines; `density.py` no longer flags `md_helper.rs` |

---

## 4. Active phase brief — `m5-p4-link-panel-fix`

- **Current state:** `m0` through `m4` are done. The Link Helper lives in `src/markdown/link_panel.rs` (875 lines). It is still an autohide popover parented on the source view.
- **Issue:** A real pointer grab on the handle still crashes. The moved tests emit drag signals. They do not create a window-system pointer grab.
- **Fix:** Rebuild the panel so it does not toggle autohide during a press, and prove that with a test that presses the handle.
- **Allow:** `src/markdown/link_panel.rs`, `src/markdown/link_panel_tests.rs`, `CHANGELOG.md`, `docs/WORKBOARD.md`, `docs/research/archive/markdown-enhancement-2/**`.
- **Deny:** Another patch stack of `LinkHold` idle popups. Do not grow `src/worktree/editor.rs`.
- **Exit:** A real handle press, a file choice, and the heading list leave the panel open.

## 5. Closed phase brief — `m0-rules-contract`

- **Current state:** `kit/RULES.md` line 56 says `src/markdown/ stays free of GTK.` Because of that line, six Markdown GTK modules (~6,200 lines) and their tests were placed in `src/worktree/` and `src/worktree/editor_tests.rs`.
- **Issue:** Every Markdown UI change bloats `src/worktree/editor.rs`, `src/worktree/md_helper.rs`, and `src/worktree/editor_tests.rs` instead of living in modular noun files under `src/markdown/`.
- **Fix:** Update `kit/RULES.md`, `src/README.md`, `src/markdown/README.md`, and `docs/research/archive/markdown-enhancement-2/PLAN.md` so `src/markdown/` is the single home for Markdown parsing, edits, and GTK widgets (`src/markdown/<noun>.rs`).
- **Allow:** `kit/RULES.md`, `src/README.md`, `src/markdown/README.md`, `docs/research/archive/markdown-enhancement-2/**`, `docs/WORKBOARD.md`, `docs/plan/md-modular-v1/**`.
- **Deny:** Product `.rs` changes before `m0-rules-contract` is recorded.
- **Exit:** Authority docs and the research plan agree on `src/markdown/<noun>.rs` placement.
