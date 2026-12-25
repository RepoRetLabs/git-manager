---
title: "Open a path in the Tools terminal"
description: "Working text for a Files menu command that opens a Tools terminal at the target path."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../../ARCHITECTURE.md
  - path: ./p6-venv.md
last_updated: "2026-12-24"
---

# Open a path in the Tools terminal

Working text for a Files menu command that opens a Tools terminal at the target path.

## Do

Add **Open in Terminal** to the folder menu and to the empty-area menu. A folder uses that folder. Empty space uses the open repository root. The command opens a new Tools terminal tab whose working directory is that path, and it shows the Tools pane.

Leave every existing terminal tab on its current directory. Refuse a path outside the worktree, including a symlink that leaves it. The many-row menu does not gain this verb.

The menu model stays in `src/worktree/workdir.rs`. The tab spawn stays in `src/host/linux/common/tools/terminal.rs`.

## Done when

- A folder right-click opens a new Tools tab in that folder.
- An empty-area right-click opens a new Tools tab at the repository root.
- An existing tab does not change directory.
- A path outside the worktree does not spawn a shell.
- The checks named on the workboard pass for this edit.
