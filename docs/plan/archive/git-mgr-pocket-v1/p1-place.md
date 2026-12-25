---
title: "Place keep and resource"
description: "Working text for creating keep and resource and for what Files shows under .git-mgr."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../../ARCHITECTURE.md
  - path: ../../../concept/PLAN-CONCEPT.md
  - path: ../../../project_build/git-mgr-dir.md
last_updated: "2026-12-25"
---

# Place keep and resource

Working text for creating `keep/` and `resource/` and for what Files shows under `.git-mgr`.

## Do

Create `.git-mgr/keep/` and `.git-mgr/resource/` when the app ensures `.git-mgr/data/`. `keep/` holds anything the user wants retained. `resource/` is the categorized tree. The app does not create subfolders inside `resource/`. A file or folder the user adds under `resource/` belongs to that tree.

Files lists `.git-mgr/`, `.git-mgr/README.md` when that file exists, `data/`, `keep/`, and `resource/`, including the files under those three folders. The user can create, rename, edit, and delete inside `keep/` and `resource/`. The user still cannot rename or delete the `.git-mgr`, `data`, `keep`, or `resource` directory nodes.

`github/`, `worklist/`, `log/`, `library.json`, `archive-auto.json`, and any other top-level name the user adds under `.git-mgr/` stay out of Files. Those extra names are junk. Update [git-mgr-dir.md](../../../project_build/git-mgr-dir.md) in this phase so the layout map matches.

A path stays inside the worktree. A symlink that leaves the repository is refused.

## Done when

- Opening a repository creates `keep/` and `resource/` beside `data/`.
- Files shows those two folders and the files under them.
- Files does not show `github/`, `worklist/`, `log/`, the root JSON prefs, or a junk top-level name.
- The checks named on the workboard pass for this edit.
