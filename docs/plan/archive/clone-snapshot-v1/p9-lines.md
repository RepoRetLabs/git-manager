---
title: "Depth on the selected line"
description: "Working text for per-line history depth and snapshot on the clone dialog."
version: "1.1.4"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ./p3-choose.md
  - path: ./p5-month.md
  - path: ./p6-pin.md
last_updated: "2026-12-26"
---

# Depth on the selected line

Working text for per-line history depth and snapshot on the clone dialog.

## Do

Depends on `p3`, `p5`, and `p6`. [clone_panel.rs](../../../../src/app/window/clone_panel.rs) today keeps one depth beside the whole URL box and applies it to every URL at Clone. This phase edits one numbered line.

Move the History dropdown and the clock onto the help row, on the same line as “Paste public GitHub repository URLs, one per line.” The help text stays on the left. The selected line’s gutter number, the History dropdown, and the clock sit at the right end of that row. The URL box is full width directly under that row. The window stays 594×428. The side column goes away.

The header number is the gutter number of the selected line (1, 2, 3 for non-empty lines). The dropdown and the clock read and write that line only. Moving the cursor to another numbered public GitHub URL loads that line’s depth into the dropdown and points the clock at that repository. A line with no stored choice shows 0.

A selection is the cursor on a non-empty line that is a public GitHub URL. A blank line, any other text, the add row, or an empty box is not a selection. The highlight follows the cursor and does not start a clone.

The selected line is a Files row. Each entry has space above the glyphs and a dark gap under the row, so the lines are not packed on editor leading. The active row paints `@accent_bg_color` on that band: the gutter number, the space above and below the URL, and the clock mark. A short gap of that same accent sits between the text box and the clock mark. The glyph strip stays the text view’s own fill, the dark text box. The number and the clock on that row use `@accent_fg_color`. The URL stays the normal text color. There is no text tag. Other lines, including the add row, stay unpainted. The caret stays. Characters the user selects with the pointer or with Shift and the arrows keep the text view’s own selection, and that character selection is separate from the row. A blue fill under the URL, or a highlight only as tall as the glyphs, is the look this correction removes.

Under the last line of text, one empty row offers the next entry. Its gutter shows `list-add-symbolic` and no number. The row is a place to type, and the current placeholder stays on it while the box has no text. Focusing that row, or typing in it, makes it a normal line and shows a new add row under it. Enter in a URL line still inserts a line. The add row is not numbered, not cloned, and not a history selection. A paste of several URLs leaves one add row at the bottom. Deleting every URL leaves that one add row.

With no selection, the dropdown and the clock are inactive. An inactive dropdown does not write a depth. An inactive clock does not open the month. Clone stays available when any non-empty line is present.

A line shows `preferences-system-time-symbolic` on its right when its depth is 5, 10, 20, 50, 100, or All, or when a commit is chosen, including at depth 0. Depth 0 with no chosen commit leaves that side empty. The icon is a mark. Tooltip: “Commit history changed”. The header clock still opens the month. Setting the line back to depth 0 and clearing its commit removes the icon. Changing that line to a different repository clears its depth and its commit. Deleting the line drops them. Inserting a line above keeps each mark on its own text.

Each URL clones with that line’s depth and that line’s commit. An unmarked line stays depth 0, the tip, and unpinned. A chosen day still pins that commit. A tip chosen from the calendar stays unpinned. The queue still takes the lines in order. Two lines that name the same repository stay an error.

History depth after clone is the History tab dropdown. Update from source and `clone.json` stay as they are. A repository the user can edit stays a full clone. The steps stay 0, 5, 10, 20, 50, 100, All. The panel passes each line’s existing depth and snapshot.

## Done when

- The help row holds the selected line number, the History dropdown, and the clock, and the URL box is full width.
- The dropdown and the clock read and write only the selected public GitHub URL line, and a line with no stored choice shows 0.
- The selected line is a Files row. `@accent_bg_color` marks the band, including the number and the clock. A short gap of that accent sits between the text box and the clock mark. A dark gap sits under the row. The URL stays on the text-box fill. Character selection stays the text view’s own selection. The row does not start a clone.
- One add row sits under the last line. Its gutter is `list-add-symbolic` and it has no number. Typing there starts a line and leaves a new add row below. That row is not cloned and is not a history selection.
- With no selection, the dropdown and the clock are inactive and do not write or open the month. Clone stays available when any non-empty line is present.
- A line that is not at depth 0, or that has a chosen commit, shows the clock mark on its right. Depth 0 with no chosen commit does not. The mark follows that line’s text.
- Each URL clones with that line’s depth and that line’s commit. An unmarked line stays depth 0, the tip, and unpinned.
- Update from source and `clone.json` stay as they are. History depth after clone is the History tab.
- The checks named on the workboard pass for this edit.
