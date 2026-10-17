---
title: "docs/project_build/ (git-manager)"
description: Index of Git Manager build context (as-built src map, continuity overlay, .git-mgr layout, and GUI test practice). Open before adding or splitting a source path.
version: "1.1.6"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../WORKBOARD.md
  - ../plan/archive/quality-v1/OOO.md
  - ../../kit/rules/files.md
  - ../../kit/rules/continuity.md
  - ../../kit/rules/ai-docs-workspace.md
  - ../../kit/rules/testing.md
last_updated: "2026-10-16"
---

# docs/project_build/ (git-manager)

Implementation / build context for the living `src/` tree.

**Related:** [WORKBOARD](../WORKBOARD.md) · [quality-v1](../plan/archive/quality-v1/OOO.md) · [files.md](../../kit/rules/files.md) · [continuity policy](../../kit/rules/continuity.md) · [ai-docs-workspace](../../kit/rules/ai-docs-workspace.md) · [testing gates](../../kit/rules/testing.md)

| Note | Status | Summary |
|------|--------|---------|
| [src-map.md](./src-map.md) | current | As-built `src/<segment>/<module>` (org-v1 shipped) |
| [continuity.md](./continuity.md) | current | Protected surfaces and gates for surgical edits |
| [git-mgr-dir.md](./git-mgr-dir.md) | current | Reserved worktree `.git-mgr/` layout (GitHub About cache, local About, Ctrl+O library snapshot, Worklist pins and undo). Export packs `data/**` only |
| [testing.md](./testing.md) | current | GUI test practice (settle helpers, isolated `git-mgr` run). Gates stay in [kit/rules/testing.md](../../kit/rules/testing.md) |

Do not invent new top-level segments. Noun leaves stay under frozen segments ([quality-v1](../plan/archive/quality-v1/OOO.md)).
