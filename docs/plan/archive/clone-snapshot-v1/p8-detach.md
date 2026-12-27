---
title: "Detach without a depth control"
description: "Working text for Detach removing only the source link."
version: "1.0.2"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ./p3-choose.md
  - path: ./p7-earlier.md
last_updated: "2026-12-26"
---

# Detach without a depth control

Working text for Detach removing only the source link.

## Do

Depends on `p7`. [library_picker.rs](../../../../src/app/window/library_picker.rs) already asks before **Detach from GitHub source**. History depth is the dropdown on the History tab. The Detach dialog does not carry a second copy.

**Choose Snapshot Date** sits directly above Detach while the clone is linked. It opens the same calendar as the History clock. It is not inside the Detach dialog. Restore Link does not show it.

**Detach** clears the link. It does not fetch history and it does not change the stored depth. **Cancel** leaves the link and the depth. Restore Link keeps the stored pin and depth. A stored depth keeps the shallow file, so Restore Link still accepts that repository.

## Done when

- The dialog has Cancel and Detach. It has no depth dropdown, no calendar, and no Set depth.
- A linked clone shows Choose Snapshot Date above Detach. Detach still only removes the link.
- Cancel leaves the link and the depth.
- Detach removes the link and leaves the depth.
- Restore Link keeps the same pin and the same depth.
- The checks named on the workboard pass for this edit.
