---
title: "src/markdown/"
description: "Pure string edits for asterisk italic and bold. Offsets are bytes. Open when changing a mark command; not the preview painter."
version: "1.0.0"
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

String edits for asterisk marks. The Files editor calls this segment. Preview paint stays in `src/preview/`.

**Related:** [src/README.md](../README.md) · [files.md](../../kit/rules/files.md) · [markdown-enhance-v1](../../docs/plan/markdown-enhance-v1/OOO.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment face. Declares `marks` and pulls in no GTK, VTE, or git2 |
| `marks.rs` | Toggle `*`, `**`, and `***` on a byte range. A caret edits one span. A selection can join spans |
| `marks_tests.rs` | Caret map, two-word join, and code or fence left unchanged (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). A new leaf is a noun file in this directory, not a child folder.
