---
title: "Pin one commit"
description: "Working text for choosing a day's commit, reading its message, and cloning that snapshot."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ./p5-month.md
  - path: ./p4-update.md
last_updated: "2026-12-26"
---

# Pin one commit

Working text for choosing a day's commit, reading its message, and cloning that snapshot.

## Do

Depends on `p4` and `p5`. Choosing a dotted day in [clone_panel.rs](../../../../src/app/window/clone_panel.rs) loads that day's commits on the default branch and no other day. Each row shows the subject and the short commit id. The short id is the commit number on the row.

Choosing a row fills the right panel with that commit's full message from the same payload. The selection becomes the snapshot. Clone is still a separate press. Until that press, nothing is written to disk.

Clone then fetches that commit at the depth chosen in `p3`, checks out its tree, and writes the private record: `base` is that commit, `pinned` is true, and `snapshot_subject` and `snapshot_at` come from that commit. A selection that is the tip at clone time stores `pinned` false.

After clone, `p4` keeps the pin quiet. No update badge and no notification. Update from source remains manual and asks before leaving the pin.

## Done when

- A day request returns that day's rows only.
- The right panel shows the full message of the selected commit.
- Confirming Clone checks out that commit, stores the pin, and does not download history beyond the chosen depth.
- The tip selection stays unpinned.
- The checks named on the workboard pass for this edit.
