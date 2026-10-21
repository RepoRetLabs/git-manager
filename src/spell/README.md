---
title: "src/spell/"
description: "Operating-system spell check for editable text. Enchant supplies the word list and suggestions. A missing dictionary is unavailable and does not block editing. Open when changing underlines, the suggestion menu, or the system dictionary."
version: "1.0.1"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../../kit/rules/files.md
last_updated: "2026-10-21"
---

# src/spell/

Spell check for editable text. The checker returns byte spans and suggestion strings and does not use GTK. A text view paints an error underline from those spans. A right-click on a marked word adds that dictionary's suggestions and Ignore to the view's existing menu. Ignore applies in that buffer only and does not write a word list. Word lists come from Enchant on this operating system. No library or no dictionary is unavailable, and editing continues. The underline stays. The Tools terminal is not checked.

**Related:** [src/README.md](../README.md) · [files.md](../../kit/rules/files.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment face. The checker modules do not use GTK. `bind` is the text-view underline and suggestion menu |
| `broker.rs` | Enchant 2 opened at runtime (`libenchant-2.so.2`). A missing library or word list is unavailable. Suggestions use the same broker |
| `check.rs` | Misspelling spans and suggestion strings for one string. Offsets are bytes. No widgets |
| `check_tests.rs` | System dictionary, a missing dictionary, a fixture word list, and fixture suggestions (`#[cfg(test)]`) |
| `bind.rs` | Error underline and the suggestion section on a GTK text view. Ignore stays in that buffer. A buffer over 200000 bytes is left unmarked. Not the Tools terminal |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). A new leaf is a noun file in this directory, not a child folder.
