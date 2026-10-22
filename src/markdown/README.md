---
title: "src/markdown/"
description: "List continuation and Tab nest, caret inserts, asterisk mark edits, link and relative picture text, jailed path and image targets, a document-start YAML split, task-marker flips, the GTK-free markdown intermediate form, print items for the system dialog, and the split-view scroll formula. Offsets are bytes. Open when changing a list, an insert, a mark, a link, a picture, a path target, YAML front matter, a task flip, preview syntax, print items, or scroll anchors; not the preview painter."
version: "1.8.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../../kit/rules/files.md
  - ../../docs/plan/archive/markdown-enhance-v1/OOO.md
last_updated: "2026-10-21"
---

# src/markdown/

String edits for list continuation and Tab nest, caret inserts, asterisk marks, link text, relative picture text, and task-marker flips, the GTK-free markdown intermediate form, print items for the system dialog, and the split-view scroll formula. Path targets and the YAML split are their own files. The Files editor and the preview call this segment. Preview paint and the scroll bars stay in `src/worktree/`. Link text, picture text, print items, task flips, and the scroll formula do not fetch.

**Related:** [src/README.md](../README.md) · [files.md](../../kit/rules/files.md) · [markdown-enhance-v1](../../docs/plan/archive/markdown-enhance-v1/OOO.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment face. Declares `front_matter`, `insert`, `links`, `lists`, `marks`, `paths`, `print`, `scroll`, `syntax`, and `tasks`. Pulls in no GTK, VTE, or git2 |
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

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). A new leaf is a noun file in this directory, not a child folder.
