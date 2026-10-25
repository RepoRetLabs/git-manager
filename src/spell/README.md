---
title: "src/spell/"
description: "Spell checker for editable text. It returns byte spans and does not use GTK. Enchant and the text-view tags are the Linux host."
version: "1.1.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../../kit/rules/files.md
  - ../host/linux/common/spell/README.md
last_updated: "2026-10-24"
---

# src/spell/

Spell check for editable text. The checker returns byte spans and suggestion strings and does not use GTK. Enchant and the text-view tags are the Linux host. A right-click on a marked word adds that dictionary's suggestions and Ignore to the view's existing menu. Ignore applies in that buffer only and does not write a word list. No library or no dictionary is unavailable, and editing continues. The Tools terminal is not checked.

**Related:** [src/README.md](../README.md) · [files.md](../../kit/rules/files.md) · [host spell](../host/linux/common/spell/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment face. The checker stays. Enchant and text tags are the Linux host |
| `check.rs` | Misspelling spans and suggestion strings for one string. Offsets are bytes. No widgets |
| `check_tests.rs` | System dictionary, a missing dictionary, a fixture word list, and fixture suggestions (`#[cfg(test)]`) |
| [broker.rs](../host/linux/common/spell/broker.rs) | Enchant 2 opened at runtime (`libenchant-2.so.2`). A missing library or word list is unavailable |
| [bind.rs](../host/linux/common/spell/bind.rs) | Error underline and the suggestion section on a GTK text view. Ignore stays in that buffer. A buffer over 200000 bytes is left unmarked |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). A new leaf is a noun file in this directory, not a child folder.

## Document history

| Version | Notes |
|---------|--------|
| 1.1.0 | Checker stays. Enchant and text-view tags moved to the Linux host (2026-10-24) |
