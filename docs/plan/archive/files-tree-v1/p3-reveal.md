---
title: "Open a path in GNOME Files"
description: "Working text for a Files menu command that opens the target path in GNOME Files."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../../ARCHITECTURE.md
  - path: ./p2-terminal.md
last_updated: "2026-12-24"
---

# Open a path in GNOME Files

Working text for a Files menu command that opens the target path in GNOME Files.

## Do

Add **Open in Files** to the folder menu and to the empty-area menu. Use the same target rule as the terminal command: the folder, or the repository root on empty space. Launch `gio open` on the jailed absolute path. Show a toast when the launch fails.

The many-row menu does not gain this verb. A symlink that leaves the worktree is refused.

## Done when

- A folder right-click opens that folder in GNOME Files.
- An empty-area right-click opens the repository root in GNOME Files.
- A failed launch shows a toast and leaves the tree unchanged.
- The checks named on the workboard pass for this edit.
