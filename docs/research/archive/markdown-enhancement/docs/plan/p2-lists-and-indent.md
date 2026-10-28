---
title: "p2 — Lists and indent"
description: "Continue a list on Enter, drop one level in place on an empty marker, and insert two spaces for Tab in app-owned text."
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

# p2 — Lists and indent

Continue a list on Enter, drop one level in place on an empty marker, and insert two spaces for Tab in app-owned text.

**Goal.** Bullets, numbers, and task markers behave like a chat composer, and the preview from p1 matches each keystroke after the next paint.

## Scope

- Enter on a filled item inserts the next marker at the same indent. `-` stays `-`. `1.` continues from the first marker in that list (`3.` becomes `4.`). `- [ ]` continues as `- [ ]`.
- Enter on an empty marker removes one indent level and leaves the cursor on that same line. A level-2 marker becomes level 1. A level-1 marker becomes a plain line. The marker character disappears with the level.
- Enter on a plain line inserts a newline, including repeated Enter for blank lines.
- Enter in the middle of an item splits the item. The new line keeps the indent and receives the next marker. The following markers in that list renumber when they are numbers.
- Tab inserts two spaces in text buffers the app owns, including the Files editor. A list item then becomes a child of the item above when those two spaces are the nest gap from p1.
- The Tools terminal does not take this Tab binding. The shell still receives Tab.
- The edit is the caret paragraph plus the following markers of that list when numbers change. It is one undo step. It does not reparse the file on the keystroke.

## Out of scope

- Shift+Tab as a second way to outdent. Demotion is Enter on an empty marker.
- Starting a list from a plain caret. That insert is p3.
- Changing theme colors.

## Acceptance

- A three-item list grows a fourth item on Enter, and a second Enter on the empty item leaves a plain line with the cursor unmoved.
- A child indented two spaces demotes to the parent marker, then to a plain line, across two Enter keystrokes, without adding a blank line in between.
- A list that starts at `3.` continues `4.` and `5.`.
- Tab in the Files editor inserts two spaces. Tab in the Tools terminal does not.
- After paint, the two-space child is nested in the preview, including under `10.`.

## Notes

p1 has to be in place first. An editor-only nest that the 0.10 parser still treats as paragraph text would look like a broken list.
