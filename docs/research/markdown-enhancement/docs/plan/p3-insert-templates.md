---
title: "p3 — Insert templates"
description: "With no selection, insert a table or a list at the caret. With a selection, the menu uses the p0 mark commands."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ./README.md
last_updated: "2026-10-20"
---

# p3 — Insert templates

With no selection, insert a table or a list at the caret. With a selection, the menu uses the p0 mark commands.

**Goal.** A right-click or a small popup can start a structure without typing the Markdown by hand, and the list it inserts then follows p2.

## Scope

- A right-click with no selection moves the caret to the pointer, then offers inserts: bullet list, numbered list, task list, and a two-column table.
- The inserted list is one item. The next Enter uses the p2 continuation rule.
- The inserted table is a header row, a `| --- | --- |` separator, and one body row.
- A right-click with a selection offers italic and bold, and those actions call the p0 commands. It does not also wrap the selection in a list.
- The popup and the shortcuts share one command for each mark. There is no second implementation.
- The insert is one undo step and does not reparse on the keystroke.
- Inside a fence, the insert menu is not offered. The text menu stays the buffer's usual menu.

## Out of scope

- Hyperlink rows. Those are p4.
- Picking column count, alignment, or a multi-row table starter.
- Images, footnotes, and alerts as templates.

## Acceptance

- A caret in a paragraph can insert `- `, `1. `, `- [ ] `, or a 2×2 table, and Undo restores the paragraph in one step.
- Enter after the new list item adds the next marker. A second Enter on the empty item clears the marker in place.
- A selection's menu toggles `*`, `**`, and `***` the same way **Ctrl+I** and **Ctrl+B** do.
- A right-click inside a fence does not insert a list.

## Notes

The table starter uses a leading `|` on every row so the 0.10 table rule, which requires that pipe to interrupt a paragraph, previews the insert as a table.
