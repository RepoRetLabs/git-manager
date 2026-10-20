---
title: "src/markdown/"
description: "List continuation, caret inserts, asterisk mark edits, and the GTK-free markdown intermediate form. Offsets are bytes. Open when changing a list, an insert, a mark, or preview syntax; not the preview painter."
version: "1.3.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../../kit/rules/files.md
  - ../../docs/plan/markdown-enhance-v1/OOO.md
last_updated: "2026-10-20"
---

# src/markdown/

String edits for list continuation, caret inserts, and asterisk marks, and the GTK-free markdown intermediate form. The Files editor and the preview call this segment. Preview paint stays in `src/worktree/md_preview.rs`.

**Related:** [src/README.md](../README.md) · [files.md](../../kit/rules/files.md) · [markdown-enhance-v1](../../docs/plan/markdown-enhance-v1/OOO.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment face. Declares `insert`, `lists`, `marks`, and `syntax`. Pulls in no GTK, VTE, or git2 |
| `insert.rs` | Caret text for one bullet, number, task, or a two-column table. Every table row starts with `\|` |
| `insert_tests.rs` | The four snippets and a fence caret (`#[cfg(test)]`) |
| `lists.rs` | Enter continues a bullet, number, or task, and an empty marker drops one indent level |
| `lists_tests.rs` | Continuation, in-place demotion, renumber, and the two-space Tab request (`#[cfg(test)]`) |
| `marks.rs` | Toggle `*`, `**`, and `***` on a byte range. A caret edits one span. A selection can join spans |
| `marks_tests.rs` | Caret map, two-word join, and code or fence left unchanged (`#[cfg(test)]`) |
| `syntax.rs` | Intermediate form: tables, strikethrough, task lists, footnotes, five alerts, and a two-space nest. No widgets |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). A new leaf is a noun file in this directory, not a child folder.
