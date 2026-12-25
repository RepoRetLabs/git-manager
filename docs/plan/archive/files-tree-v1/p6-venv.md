---
title: "Activate a Python virtual environment"
description: "Working text for a distinct virtual-environment row and an Activate command."
version: "1.3.1"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../../ARCHITECTURE.md
  - path: ./p2-terminal.md
last_updated: "2026-12-25"
---

# Activate a Python virtual environment

Working text for a distinct virtual-environment row and an Activate command.

## Do

A visible directory is a virtual environment when `pyvenv.cfg` is a file directly inside it. The folder name does not matter. The first time that directory is listed, the tree stats `pyvenv.cfg` once. It does not read the file, does not list `bin/`, and does not look inside a collapsed folder. Selecting a row, scrolling, and opening a file do not run the check.

The result is remembered with the directory mtime the listing already has. While that mtime is unchanged, later refreshes use the memory and do not stat again. A found environment stays found. An ordinary folder stays ordinary. Creating or removing `pyvenv.cfg` changes the directory mtime, and that is the only reason to look once more. The Files list rebuilds only when that look changes the mark. Closing the repository drops the memory. Nothing is written under `.git-mgr/`. Draw a remembered environment with `utilities-terminal-symbolic`.

**└─ /activate** sits on that menu, directly under **Open in Terminal**, when `bin/activate` is also a file. That second stat runs only in the same first look that found `pyvenv.cfg`, and the answer is remembered with it. The command opens a new Tools terminal in the parent directory, the same spawn as `p2`, and types `source <name>/bin/activate` into that interactive shell. An existing tab keeps its directory. A directory without `pyvenv.cfg` stays an ordinary folder. A directory with `pyvenv.cfg` and no `bin/activate` keeps the icon and does not show Activate.

## Done when

- A visible directory with `pyvenv.cfg` shows the distinct icon, whatever its name.
- An unchanged directory is not stat'd again for `pyvenv.cfg` or `bin/activate`.
- `└─ /activate` is directly under Open in Terminal when `bin/activate` is there, and it types `source <name>/bin/activate` into a new Tools tab opened in the parent.
- A directory without `pyvenv.cfg` stays an ordinary folder and has no Activate item.
- The checks named on the workboard pass for this edit.
