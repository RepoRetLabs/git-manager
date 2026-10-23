---
title: "src/markdown/"
description: "Markdown text and the Markdown GTK views. Each leaf is a noun in this directory. Offsets are bytes. Open when changing a list, an insert, a mark, a link, a picture, a path, YAML, a task, preview widgets, the header helper, print, or scroll anchors."
version: "1.9.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../../kit/rules/files.md
  - ../../docs/plan/archive/markdown-enhance-v1/OOO.md
last_updated: "2026-10-22"
---

# src/markdown/

Markdown text and the Markdown GTK views live here. Each leaf is `src/markdown/<noun>.rs`. Path targets, the YAML split, print items, and the scroll formula stay free of widgets. The header helper, preview, heading index, split layout, link review, and print dialog are noun files in this same directory. The Files editor calls this segment. Link text, picture text, print items, task flips, and the scroll formula do not fetch.

**Related:** [src/README.md](../README.md) · [files.md](../../kit/rules/files.md) · [markdown-enhance-v1](../../docs/plan/archive/markdown-enhance-v1/OOO.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment face. Declares the Markdown nouns, including the GTK views |
| `split.rs` | Viewer, Split, and Editor layout for a Markdown file |
| `index.rs` | Heading index list. A left click jumps. A right-click inserts an in-file link |
| `link_review.rs` | Link review popover shared by the preview and the editor. An executable is not run |
| `link_review_tests.rs` | Link click tests: nothing launches until Open (`#[cfg(test)]`) |
| `preview.rs` | Markdown preview widgets. A remote image is a placeholder and is not loaded |
| `yaml_view.rs` | Collapsible YAML front matter in that preview |
| `yaml_view_tests.rs` | YAML fold tests for the preview (`#[cfg(test)]`) |
| `printer.rs` | System print dialog. The page uses the light preview colors |
| `helper.rs` | Editor header helper: marks, lists, table, picture, and the Link button |
| `link_panel.rs` | Link Helper popover: file choice, heading list, and the grab handle |
| `link_panel_tests.rs` | The helper stays open for the heading list and the grab (`#[cfg(test)]`) |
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
| `print.rs` | Print items from that form: headings, tables, tasks, alerts, labeled fences, jailed images, and link or code pieces. No widgets and no network |
| `print_tests.rs` | Heading, table, task, alert, mermaid label, and a skipped remote image (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). A new leaf is a noun file in this directory, not a child folder. A Markdown GTK view belongs in this directory.
