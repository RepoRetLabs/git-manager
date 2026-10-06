---
title: "src/pack/"
description: Zip export engine. Membership, sanitized gitdir, STORE-first data files, and atomic temp rename. Not the Export menu.
version: "1.0.6"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../docs/project_build/git-mgr-dir.md
  - ../../SECURITY.md
last_updated: "2026-10-06"
---

# src/pack/

Local zip export. No shell `tar`, `zip`, or `git`. Trust: [SECURITY.md](../../SECURITY.md). Layout: [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md).

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md) · [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | `PackError`, staged temp zip, `stage_worktree_scope`, `stage_archive` (adds the stored manifest), scope, export file name, closed-zip source. The window calls `stage_export` off the GTK thread. `stage_worktree` is the full-scope test helper |
| `manifest.rs` | `.git-mgr/archive.json` read and write, worktree fingerprint (`Oid::hash_file`, `/` paths, no mtime), and not-archived / current / out-of-date |
| `membership.rs` | Push-parity worktree via `load_status` plus unmodified status; forced `.git-mgr/data/**` through `allow_files_rel`. In-worktree symlinks are stored as the target's bytes. A link into `.git/**`, `.git-mgr/**`, or an ignored path is skipped |
| `gitdir.rs` | Sanitized `.git/` (objects, refs, HEAD, packed-refs, index, minimal local config). Drops hooks, logs, and credential material |
| `gate.rs` | Decimal 24.9 MB gate and Cancel / Save anyway / without Git history |
| `closed.rs` | Closed-archive byte copy, and a filtered copy that skips `.git/**` without recompressing |
| `write.rs` | STORE `.git-mgr/data/*` first, deflate the rest, regular file entries only, temp file then the caller renames |
| `tests.rs` | Include/exclude, STORE order, token absence, size gate, closed-archive copy, no partial final zip |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).

## Document history

| Version | Notes |
|---------|--------|
| 1.0.6 | Archive packs store `.git-mgr/archive.json` and a content fingerprint (2026-10-06) |
| 1.0.5 | Test-only pack helpers stay out of the release build (2026-10-05) |
| 1.0.4 | Link targets under `.git/`, `.git-mgr/`, and ignore rules are skipped (2026-10-05) |
| 1.0.3 | In-worktree symlinks are stored as target bytes; zip symlink entries are not written (2026-10-05) |
| 1.0.2 | Export file name and closed-zip source for the Save dialog (2026-10-05) |
| 1.0.1 | Size gate, exclude-git, closed-archive copy (2026-10-05) |
| 1.0.0 | Pack engine for Export (2026-10-05) |
