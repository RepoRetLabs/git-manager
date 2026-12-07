---
title: "Title-bar worktree total"
description: Sketch of the title-bar popover with files ordered by latest edit and a Copy control for the full diff.
version: "1.0.3"
status: draft
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../README.md
  - ../../WORKBOARD.md
  - ../../../CLI-GUIDE.md
last_updated: "2026-12-07"
---

# Title-bar worktree total

Working sketch for a click on the title-bar `+N / -M`. **Not** a product promise. The window now does this. [CLI-GUIDE](../../../CLI-GUIDE.md) is the contract. The picture predates the single **All changes** list, the **Last commit:** label, and opening a file on **Files**.

**Related:** [research index](../README.md) · [WORKBOARD](../../WORKBOARD.md) · [CLI-GUIDE](../../../CLI-GUIDE.md)

The numbers keep today's footprint. A hover washes the figures. A click opens the panel. The date and short id use the History row form `YYYY-MM-DD HH:MM` plus the short id, with the subject under them. **Copy** sits at the top right. It places the full diff of the worktree against that commit on the clipboard, the same comparison as the total, so the paste is ordinary diff text. New files are included. Conflicts left out of the total are left out of the paste.

**Recent changes** lists each path once, newest edit first. The age is when that file last changed in the worktree. The rows still add up to the total (`96+48+22+7` and `12+9+4+1`). The last line appears when conflicts were left out.

![Title bar total open. Recent changes run newest first, and Copy sits at the top right.](./example.png)

## Files

| File | Function |
|------|----------|
| [example.png](./example.png) | Header sketch with Recent changes in edit order and Copy at the top right |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | The picture also predates the single All changes list and the Last commit label (2026-12-07) |
| 1.0.2 | The window now does this. CLI-GUIDE is the contract. The picture predates All changes and Files open (2026-12-07) |
| 1.0.1 | Recent changes sort by latest edit. Copy places the full diff on the clipboard (2026-12-07) |
| 1.0.0 | Record the title-bar total sketch (2026-12-07) |
