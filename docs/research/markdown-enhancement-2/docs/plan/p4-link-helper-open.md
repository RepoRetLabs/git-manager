---
title: "p4 — Link Helper stays open"
description: "Keep the Link Helper open across a file choice and the heading list, and do not leave a hidden panel holding the keyboard."
version: "0.1.3"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ./p3-helper-collapse.md
last_updated: "2026-10-22"
---

# p4 — Link Helper stays open

The panel is one `gtk::Popover` with `autohide` on. `connect_closed` removes it from the editor.

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| Choosing a file hides the helper and the editor ignores keys until Esc | Opening the file dialog takes focus, so the autohide popover closes. `choosing` skips `unparent` and tries to `popup` again after the dialog. The hidden panel still owns the key grab. Esc is handled on that panel and calls `popdown`, which is why Esc is the only way back | Keep the helper open for the whole file choice. Do not close it when the dialog opens, and do not leave a hidden panel holding keys. After a choice, focus returns to the address field |
| Markdown Map dismisses the helper | The button labeled Markdown Map only shows a list inside this same popover. Showing that list resizes the popover. Autohide treats the resize as a click outside, `closed` runs, and `unparent` destroys the panel. The same destroy happens if the header Markdown Map is clicked, because that click is outside the popover | The heading list stays inside the helper and must not close it. A click on the header map may hide the helper, and that click must not destroy it or take the keyboard |

## Waits on

`p3`, so the button that opens this panel is in its final bar.

## Unlocks

`p5` styles the panel that survives this phase. `p12` enables that same panel on a two-file Editor.

## Resume

The placement mark is a 3 px accent bar in the editor. The grab handle sits 4 px to its left, about 175% larger than the old strip, and paints above the text. The bar snaps onto each character. The popup eases after the handle, 5 px clear of it. The editor caret stays hidden. Display text shares the close button’s row. A close button, and Escape, close the panel. Insert writes at the bar.
