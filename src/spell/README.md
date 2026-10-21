---
title: "src/spell/"
description: "Operating-system spell check for editable text. Enchant supplies the word list. A missing dictionary is unavailable and does not block editing. Open when changing underlines or the system dictionary."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../../kit/rules/files.md
last_updated: "2026-10-20"
---

# src/spell/

Spell check for editable text. The checker returns byte spans and does not use GTK. A text view paints an error underline from those spans. Word lists come from Enchant on this operating system. No library or no dictionary is unavailable, and editing continues.

**Related:** [src/README.md](../README.md) · [files.md](../../kit/rules/files.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment face. The checker modules do not use GTK. `bind` is the text-view underline |
| `broker.rs` | Enchant 2 opened at runtime (`libenchant-2.so.2`). A missing library or word list is unavailable |
| `check.rs` | Misspelling spans for one string. Offsets are bytes. No widgets |
| `check_tests.rs` | System dictionary, a missing dictionary, and a fixture word list (`#[cfg(test)]`) |
| `bind.rs` | Error underline on a GTK text view. A buffer over 200000 bytes is left unmarked. Not the Tools terminal |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). A new leaf is a noun file in this directory, not a child folder.
