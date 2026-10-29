---
title: "p1 — Renderer syntax"
description: "Enable task lists and footnotes, paint the five alerts, and keep web-runtime fences as labeled source on pulldown-cmark 0.10."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ./README.md
  - ../../../../../../plan/product-road/files-search-v1/markdown-syntax-parametric-research.md
last_updated: "2026-10-20"
---

# p1 — Renderer syntax

Enable task lists and footnotes, paint the five alerts, and keep web-runtime fences as labeled source on `pulldown-cmark` 0.10.

**Goal.** The preview shows the syntax the later editor phases will write, still as GTK widgets, with the color engine left as it is.

## Scope

- Turn on `ENABLE_TASKLISTS` and `ENABLE_FOOTNOTES`. Leave `ENABLE_SMART_PUNCTUATION` off.
- Keep `ENABLE_TABLES` and `ENABLE_STRIKETHROUGH`. Keep the 0.10 pin in `Cargo.toml`.
- Recognize a blockquote whose first line is `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, or `[!CAUTION]` and paint it as an alert widget. The type line is the title, not body text.
- A fence tagged `mermaid`, `geojson`, `topojson`, `stl`, or `math` paints as a source block with that tag visible.
- A nested list indented two spaces under its parent is a child list, including when the parent marker is wider than two columns (`10.` then two spaces then `-`).
- New blocks use the existing preview widgets and theme tokens. Sizes in [markdown-syntax-parametric-research.md](../../../../../../plan/product-road/files-search-v1/markdown-syntax-parametric-research.md) are a reference, not a retune.
- Raw HTML stays dropped, as it is today.
- Tests cover a task list, a footnote, each alert, one isolated fence, and a two-space nest under `10.`.

## Out of scope

- Editor commands that insert this syntax. Those are p2 and p3.
- Drawing a diagram, map, model, or equation.
- A math crate. The `math` fence stays source until [PLAN.md](../../PLAN.md) takes math off the deferred list.
- WebKit, a network fetch, or a parser upgrade.

## Acceptance

- `- [ ]` and `- [x]` preview as checkboxes.
- A `[^1]` marker and its definition preview at the bottom of the document.
- Each of the five alerts shows its title and body.
- A `mermaid` fence shows the word mermaid and the source. It does not open a browser engine.
- `10.` followed by a two-space `-` child previews as a nested list.
- `cargo` metadata still names `pulldown-cmark` 0.10 and does not name WebKit.

## Notes

Alerts are a Rust pass over the intermediate form. `pulldown-cmark` 0.10 does not have an alert option. The two-space nest rule is the same kind of pass when the stock parser would keep the child as paragraph text.
