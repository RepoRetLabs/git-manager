---
title: "src/markdown/"
description: "Widget-free Markdown text. Lists, inserts, marks, links, paths, the YAML split, tasks, print items, and scroll anchors. GTK views are not in this directory."
version: "1.10.2"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../../kit/rules/files.md
  - ../../docs/plan/archive/markdown-enhance-v1/OOO.md
  - ../host/linux/common/markdown/README.md
last_updated: "2026-10-27"
---

# src/markdown/

Widget-free Markdown text lives here. Each leaf is `src/markdown/<noun>.rs`. Offsets are bytes. Path targets, the YAML split, print items, and the scroll formula stay free of widgets. The Files editor and the Linux host views call this segment. Link text, picture text, print items, task flips, and the scroll formula do not fetch. GTK views are [host/linux/common/markdown/](../host/linux/common/markdown/README.md).

**Related:** [src/README.md](../README.md) · [files.md](../../kit/rules/files.md) · [markdown-enhance-v1](../../docs/plan/archive/markdown-enhance-v1/OOO.md) · [host markdown](../host/linux/common/markdown/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment face. Declares the widget-free Markdown nouns |
| `links.rs` | In-file, repository-relative, and web link text, the link-helper field fill, and relative picture text. Scheme class is copy, confirm, or editor. No I/O |
| `links_tests.rs` | Relative README link, an outside target, scheme flags, and the link-helper field fill (`#[cfg(test)]`) |
| `insert.rs` | Caret text for one bullet, number, task, or a sized table up to 5 by 5. Every table row starts with `\|` |
| `insert_tests.rs` | The snippets, a sized table, a table-row caret, and a fence caret (`#[cfg(test)]`) |
| `lists.rs` | Enter continues a bullet, number, or task. Tab nests those markers by two spaces. A selection can prefix those markers. An empty marker drops one indent level |
| `lists_tests.rs` | Continuation, in-place demotion, renumber, marker nest, and the two-space Tab request (`#[cfg(test)]`) |
| `marks.rs` | Toggle `*`, `**`, and `***` on a byte range. A caret edits one span. A selection can join spans |
| `marks_tests.rs` | Caret map, two-word join, and code or fence left unchanged (`#[cfg(test)]`) |
| `scroll.rs` | Heading-span scroll formula: align, end magnets, and caret follow while typing. No widgets |
| `scroll_tests.rs` | Placement proof that this module owns `anchor_at` and the worktree file only re-exports (`#[cfg(test)]`) |
| `front_matter.rs` | Closed line-1 `---` YAML split. An unclosed or mid-document rule stays markdown. No widgets |
| `front_matter_tests.rs` | A closed `---` block splits. Four dashes, a spaced dash, and a missing closer do not (`#[cfg(test)]`) |
| `paths.rs` | Jailed worktree target for a markdown file or picture, the suffix check, and a remote picture address. No fetch |
| `paths_tests.rs` | Suffix, titled dest, link class, jailed file, and a remote picture that does not resolve (`#[cfg(test)]`) |
| `syntax.rs` | Intermediate form: tables, strikethrough, task lists, footnotes, five alerts, and a two-space nest. A task item records the byte of `[`. No widgets |
| `tasks.rs` | Flip `- [ ]`, `- [x]`, and `- [X]` at a byte offset. One replacement. No widgets |
| `tasks_tests.rs` | An open marker becomes checked and the reverse (`#[cfg(test)]`) |
| `print.rs` | Print items, pure-Rust light-preview page renderer (`resvg`/`usvg`, `tiny-skia`, `image`), and a pure-Rust `.pdf` encoder (one visible text layer, vector boxes, compressed pages). No widgets and no network |
| `print_tests.rs` | Heading, table, task, alert, mermaid label, and a skipped remote image (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). A new leaf is a noun file in this directory, not a child folder. A Markdown GTK view belongs under [host/linux/common/markdown/](../host/linux/common/markdown/README.md).

## Document history

| Version | Notes |
|---------|--------|
| 1.10.2 | `print.rs` PDF export uses one visible text layer, vector boxes, and compressed pages (2026-10-27) |
| 1.10.1 | `print.rs` adds the pure-Rust light-preview page typesetter and renderer (2026-10-27) |
| 1.10.0 | GTK views moved whole to `src/host/linux/common/markdown/`. This directory keeps widget-free text (2026-10-24) |
