---
title: "src/pack/"
description: Zip export engine. Membership, sanitized gitdir, STORE-first data files, and atomic temp rename. Not the Export menu.
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../docs/project_build/git-mgr-dir.md
  - ../../SECURITY.md
last_updated: "2026-10-05"
---

# src/pack/

Local zip export. No shell `tar`, `zip`, or `git`. Trust: [SECURITY.md](../../SECURITY.md). Layout: [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md).

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md) · [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | `PackError`, staged temp zip, `stage_worktree`, off-thread pack |
| `membership.rs` | Push-parity worktree via `load_status` plus unmodified status; forced `.git-mgr/data/**` through `list_children` and `allow_files_rel` |
| `gitdir.rs` | Sanitized `.git/` (objects, refs, HEAD, packed-refs, index, minimal local config). Drops hooks, logs, and credential material |
| `write.rs` | STORE `.git-mgr/data/*` first, deflate the rest, temp file then the caller renames |
| `tests.rs` | Include/exclude, STORE order, token absence, off-thread pack, no partial final zip |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Pack engine for Export (2026-10-05) |
