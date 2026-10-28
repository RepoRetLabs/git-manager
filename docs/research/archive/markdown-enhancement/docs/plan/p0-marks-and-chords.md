---
title: "p0 — Chords and marks"
description: "Move Index and Worklist off Ctrl+I and Ctrl+B, and toggle asterisk italic and bold from the caret span or the selection."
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

# p0 — Chords and marks

Move Index and Worklist off **Ctrl+I** and **Ctrl+B**, and toggle asterisk italic and bold from the caret span or the selection.

**Goal.** The editor can add and remove `*text*`, `**text**`, and `***text***` without a preview reparse, and the old chords still open Index, Worklist, and the Versions lists.

## Scope

- **Ctrl+I** toggles italic. **Ctrl+B** toggles bold. Underscore markers are not written.
- The caret toggles only the span that contains it. A selection is required to cover more than one span.
- Both marks on one span are `***text***`. **Ctrl+I** on that span leaves `**text**`. **Ctrl+B** leaves `*text*`. Adding the missing mark to a single-mark span also becomes `***text***`.
- A selection that already has the requested mark loses it. Any other selection gains one pair, and same-kind markers inside the selection are removed.
- A caret on plain text, not inside a span, inserts `*italic*` or `**bold**`.
- A caret or selection inside inline code or a fenced block is left unchanged.
- Each command is one undo step.
- **Ctrl+E** opens and closes Worklist. Tooltip: **Edited-files List (Ctrl+E)**. The visible name stays Worklist.
- **Ctrl+M** toggles the heading Index. Tooltip: **Markdown Map (Ctrl+M)**.
- While Versions is open, **Ctrl+M** opens Commit message and **Ctrl+E** opens the commit list.
- Update the shortcut rows in `CLI-GUIDE.md` and `CHANGELOG.md` in the same change set.

## Out of scope

- List continuation, Tab, inserts, hyperlinks, and print.
- Parser options. The preview already shows single and double asterisks.
- Changing Index contents. This phase only moves its chord.

## Acceptance

- The caret map in [PLAN.md](../../PLAN.md) holds for plain, italic, bold, and `***text***`.
- A selection across two italic words becomes one italic span. A second **Ctrl+I** clears that span.
- Typing Enter after the chord change still inserts a newline. **Ctrl+M** still opens the Index.
- Worklist and the Versions commit list open on **Ctrl+E**. Index and Commit message open on **Ctrl+M**.
- A mark command does not parse the whole file.

## Notes

Bind **Ctrl+M** as Control plus the letter M. Some stacks report that combination as Return. The device check is part of acceptance.
