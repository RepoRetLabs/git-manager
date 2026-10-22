---
title: "p5 — Popover chrome"
description: "Style the Table, Picture, and Link menus and the Link Helper panel like the app popover, and offset the helper by 2 px."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ./p4-link-helper-open.md
last_updated: "2026-10-21"
---

# p5 — Popover chrome

One style pass. The Link Helper panel is included because it is the same popover family.

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| Table, Picture, and Link menus do not match the app | They are raw popovers. Table cells use a frame and an 18 px size. Picture and Link rows use 6 px by 12 px padding. Header buttons are flat, 34 px, and round. `popover.file-pdf-settings` is the chrome these menus do not use | Style the three popovers with that existing popover content. Do not give the cells a button frame |
| Border and padding do not match the app | The panel adds the class `md-link-panel` and that class has no rules. The popover keeps the default frame. The inner box adds its own 8 px margin. Picture and Link rows already use a private `.md-link-menu` instead of `popover.file-pdf-settings` | Style this panel with that existing popover content. Drop the extra 8 px margin |
| The handle sits on the caret, and the caret stops blinking | `place_link_panel` points the popover at the caret rectangle with no offset. `has_arrow` is false, so the handle is flush with the caret. `display.grab_focus()` then moves focus into the text field, and a text view stops blinking when it does not have focus | Offset the panel by 2 px. Leave focus in the display field. The caret does not need to keep blinking once the gap shows where the handle belongs |

## Waits on

`p4`. Styling the panel before it stays open means styling it twice.

## Unlocks

`p12`.
