---
title: "Markdown enhancement workboard"
description: "Open multi-phase work for the Rust markdown renderer, editor marks, lists, hyperlinks, and operating-system print."
version: "0.1.3"
status: current
audience:
  - ai-agents
  - maintainers
doc_type: other
related:
  - PLAN.md
  - docs/plan/README.md
  - ../README.md
last_updated: "2026-10-20"
---

# Workboard

Decisions for the Rust markdown enhancement. Live status is [docs/WORKBOARD.md](../../WORKBOARD.md) program `markdown-enhance-v1`. This file is not a second execution board.

**Updated:** 2026-10-20  
**Primary program:** markdown-enhancement  
**Rules:** Decisions live in [PLAN.md](PLAN.md). This board tracks status only. Promote a product promise to the L4 owner when a phase lands.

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
| **Goal** | Rust-only syntax expansion, editor marks and lists, repository-relative hyperlinks, and operating-system print, with keystroke work limited to the caret paragraph |
| **Base** | `pulldown-cmark` 0.10, GTK preview, GtkSourceView editor, existing Index and Worklist |
| **L4 docs to update** | `CLI-GUIDE.md`, `CHANGELOG.md`, and `SECURITY.md` when a phase changes a shortcut, a click, or a write |
| **Optional annex** | docs/plan/ |
| **Smoke / gates** | `cargo fmt --check`, kit clippy, `cargo test --all-targets`. Declared Domain A/B stays `cargo audit` and, for `src/nautilus/`, pylint and bandit |

### Decisions

| Rule | Owner |
|------|--------|
| Parser stays `pulldown-cmark` 0.10. Color engine stays | PLAN.md |
| Portable code is `src/markdown/`: flat noun leaves, no GTK, crate deferred. p0 is born there; p1 starts by moving the intermediate form | PLAN.md |
| Asterisk marks, `***text***` for both, caret span versus selection | PLAN.md |
| **Ctrl+I** / **Ctrl+B** / **Ctrl+E** / **Ctrl+M**. **Ctrl+P** reserved | PLAN.md |
| Enter demotes one list level in place. Tab is two spaces outside the Tools terminal | PLAN.md |
| Isolated fences stay source. Print uses the operating-system dialog | PLAN.md |
| Outside-repo drop warns, then full path or `docs/import/` | PLAN.md |

### Phases

| ID | Work | File | Status | Notes |
|----|------|------|--------|-------|
| p0 | Chords and italic/bold | [docs/plan/p0-marks-and-chords.md](docs/plan/p0-marks-and-chords.md) | open | String edits born in `src/markdown/`. Versions chords move |
| p1 | Renderer syntax | [docs/plan/p1-render-syntax.md](docs/plan/p1-render-syntax.md) | open | Move the intermediate form first, then tasks, footnotes, alerts, fences, nests |
| p2 | Lists and Tab | [docs/plan/p2-lists-and-indent.md](docs/plan/p2-lists-and-indent.md) | open | After p1 so preview matches the editor |
| p3 | Insert templates | [docs/plan/p3-insert-templates.md](docs/plan/p3-insert-templates.md) | open | Caret inserts. Selection keeps marks |
| p4 | Hyperlinks | [docs/plan/p4-hyperlinks.md](docs/plan/p4-hyperlinks.md) | open | After p0 so Markdown Map has Ctrl+M |
| p5 | Print | [docs/plan/p5-print.md](docs/plan/p5-print.md) | open | Ctrl+P. Same intermediate form |

Each phase has a brief under `docs/plan/`.

### Progress log (newest first, max ~15 lines)

- 2026-10-20: Execution registered as `markdown-enhance-v1` on the live workboard. This file keeps decisions only.
- 2026-10-20: `duo-link` parked. Ctrl+click or the link menu opens the other of two files. Plain click stays in this half.
- 2026-10-20: Placement locked in PLAN.md. `src/markdown/`, flat noun leaves, app chrome stays put, crate deferred.
- 2026-10-20: Initial workboard from the design discussion. All phases open.

## Deferred

| ID | Note |
|----|------|
| cross-file-anchor | `[label](../Guide.md#install)` after in-file and repository links work |
| rust-math | A Rust math crate may replace the labeled math fence later |
| diagram-draw | Mermaid, GeoJSON, TopoJSON, and STL stay source until a Rust drawer exists |
| scheme-review | `javascript:`, `data:`, `file:`, and network shares stay copy-only until Open is explicitly allowed |
| rewrite-old-links | Existing absolute links are left as written |
| duo-link | After the hyperlink slice: Ctrl+click or right-click a link in one of two open files and open it in the other file. Plain click stays in this half |

## Not on this board

| Concern | Where |
|---------|--------|
| Light-theme sizes and colors | [markdown-syntax-parametric-research.md](../markdown-syntax-parametric-research.md) |
| Live product phases | [docs/WORKBOARD.md](../../WORKBOARD.md) |
| Click trust already shipped | [SECURITY.md](../../../SECURITY.md) 0.1.149 |
