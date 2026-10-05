---
title: "repo-icons-ux-v1 — order of operations"
description: Archived order of operations. Logo click installs the repository icon, the overflow menu replaces the peer links, and Files opens .git-mgr/data only.
version: "1.0.1"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ./README.md
  - ../../../project_build/git-mgr-dir.md
last_updated: "2026-10-05"
---

# repo-icons-ux-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology.  
**Ship:** `93fb5eb`

## Goal

Cloned-repo icons stay one file, `{workdir}/.git-mgr/data/icon.svg`. The logo installs it. The **⋯** menu holds **Change icon**, **Choose SVG…**, and **Reveal in Files**. Files can open and save paths under `data/` and cannot see `github/`, `worklist/`, or `library.json`.

## Order

| Id | Work | Status |
|----|------|--------|
| **L1** | Logo click runs **Choose SVG…**. Repository Management paints `icon.svg`. Peer links become the **⋯** menu. Catalog cloned preview uses the same pattern | done |
| **H1** | **Change icon** closes GitHub Center and the account cover, switches to Files, and shows the embedded how-to without the empty **Select a file** / **Folder** page. No open repository toasts | done |
| **F1** | `allow_files_rel` is the jail, media preview, and list filter. `list_children` shows `.git-mgr` and, inside it, only `data`. Create, rename, and delete of those two directories stay refused. Status still omits `.git-mgr/**`. The watch descends into `data/` only | done |

## Do not

- Unhide `github/`, `worklist/`, or `library.json`.
- List those paths without the jail.
- Rewire conflict Local / Pull marks.
- Write the how-to into the worktree.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | L1, H1, and F1 shipped in `93fb5eb` (2026-10-05) |
| 1.0.0 | Registered L1, H1, and F1 (2026-10-05) |
