---
title: "src/host/linux/common/markdown/"
description: "Index of Linux host Markdown GTK views moved whole from src/markdown. Widget-free text is not in this folder."
version: "1.0.2"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../../../README.md
  - ../../../../../kit/rules/files.md
  - ../../../../markdown/README.md
last_updated: "2026-10-27"
---

# src/host/linux/common/markdown/

Markdown GTK views on the Linux host. Each leaf is one noun file, moved whole. Preview, the header helper, the Link Helper, the heading index, split layout, link review, the YAML fold, and the print dialog live here. Widget-free text stays in [src/markdown/](../../../../markdown/README.md).

**Related:** [src/README.md](../../../../README.md) · [files.md](../../../../../kit/rules/files.md) · [src/markdown/](../../../../markdown/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment face. Declares the Markdown GTK nouns |
| `split.rs` | Viewer, Split, and Editor layout for a Markdown file |
| `index.rs` | Heading index list. A left click jumps. A right-click inserts an in-file link |
| `link_review.rs` | Link review popover shared by the preview and the editor. An executable is not run |
| `link_review_tests.rs` | Link click tests: nothing launches until Open (`#[cfg(test)]`) |
| `preview.rs` | Markdown preview widgets. A remote image is a placeholder and is not loaded |
| `yaml_view.rs` | Collapsible YAML front matter in that preview |
| `yaml_view_tests.rs` | YAML fold tests for the preview (`#[cfg(test)]`) |
| `printer.rs` | In-app Print Preview dialog, Save as PDF, and OS printer handoff for `src/markdown/print.rs` |
| `helper.rs` | Editor header helper: marks, lists, table, picture, and the Link button |
| `link_panel.rs` | Link Helper popover: file choice, heading list, and the grab handle |
| `link_panel_tests.rs` | The helper stays open for the heading list and the grab (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../../../kit/rules/files.md). A new leaf is a noun file in this directory, not a child folder.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Save as PDF is one visible text layer with vector boxes and compressed pages (2026-10-27) |
| 1.0.1 | `printer.rs` opens in-app Print Preview, writes a vector PDF, and hands pages to the system dialog (2026-10-27) |
| 1.0.0 | GTK Markdown leaves moved whole from `src/markdown/` (2026-10-24) |
