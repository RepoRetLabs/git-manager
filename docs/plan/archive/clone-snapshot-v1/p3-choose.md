---
title: "Choose history depth"
description: "Working text for the history-depth dropdown on the clone URL row."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ./p2-limit.md
  - path: ../../../../ARCHITECTURE.md
last_updated: "2026-12-26"
---

# Choose history depth

Working text for the history-depth dropdown on the clone URL row.

## Do

Depends on `p2`. Add one dropdown on the clone URL row in [clone_panel.rs](../../../../src/app/window/clone_panel.rs), on the same horizontal line as the URL entry. The steps are 0, 5, 10, 20, 50, 100, and All. The selected step is 0.

The dropdown is idle until the URL is a public GitHub repository. Clone passes that step to the limited fetch from `p2`. All means a full fetch and a record with no `depth`. Every other step is written as that integer.

The clock and the calendar are `p5` and `p6`. This phase does not open them. A clone from this row uses the branch tip as the snapshot and leaves `pinned` false.

## Done when

- The row shows the dropdown, and 0 is selected.
- Choosing 0, a listed step, or All changes what the clone downloads and what `clone.json` stores.
- The URL line still queues and refuses the same URLs it refuses today.
- The checks named on the workboard pass for this edit.
