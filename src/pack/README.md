---
title: "src/pack/"
description: Zip export engine. Membership, sanitized gitdir, STORE-first data files, and atomic temp rename. Not the Export menu.
version: "1.0.10"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../docs/project_build/git-mgr-dir.md
  - ../../SECURITY.md
last_updated: "2026-12-25"
---

# src/pack/

Local zip export. No shell `tar`, `zip`, or `git`. Trust: [SECURITY.md](../../SECURITY.md). Layout: [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md).

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md) · [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Staged temp zip for worktree export and archive under the shared operation lock. The window packs off the GTK thread. |
| `manifest.rs` | `.git-mgr/archive.json` read and write, worktree/recovery fingerprint, not-archived / current / out-of-date, and a fast HEAD-and-clean check with no fingerprint |
| `membership.rs` | Which worktree paths enter an archive or export zip. Pockets are `data/**`, `keep/**`, `resource/**`, and `.git-mgr/README.md`. |
| `gitdir.rs` | Sanitized `.git/` (objects, refs, HEAD, packed-refs, index, minimal local config, private clone state and completed source-update recovery snapshots). Drops hooks, logs, live operation locks and credential material; incomplete source updates refuse |
| `gate.rs` | Decimal 24.9 MB gate and Cancel / Save anyway / without Git history |
| `closed.rs` | Closed-archive byte copy, and a filtered copy that skips `.git/**` without recompressing |
| `write.rs` | STORE `.git-mgr/data/*` first, deflate the rest, regular file entries only, temp file then the caller renames |
| `tests.rs` | Include/exclude, STORE order, token absence, size gate, closed-archive copy, no partial final zip |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).

Recovery snapshots may contain captured ignored files and app cache/undo text;
live worktree cache exclusions still apply. See
[source replacement privacy](../../SECURITY.md#source-managed-replacement).

## Document history

| Version | Notes |
|---------|--------|
| 1.0.10 | Pack `keep/**`, `resource/**`, and `.git-mgr/README.md` with `data/**`. The archive manifest records tracking (2026-12-25) |
| 1.0.9 | Preserve and fingerprint completed source-update recovery data with Git history (2026-12-03) |
| 1.0.8 | Fast archive check compares HEAD and a clean tree, with no content fingerprint (2026-10-09) |
| 1.0.6 | Archive packs store `.git-mgr/archive.json` and a content fingerprint (2026-10-06) |
| 1.0.5 | Test-only pack helpers stay out of the release build (2026-10-05) |
| 1.0.4 | Link targets under `.git/`, `.git-mgr/`, and ignore rules are skipped (2026-10-05) |
| 1.0.3 | In-worktree symlinks are stored as target bytes; zip symlink entries are not written (2026-10-05) |
| 1.0.2 | Export file name and closed-zip source for the Save dialog (2026-10-05) |
| 1.0.1 | Size gate, exclude-git, closed-archive copy (2026-10-05) |
| 1.0.0 | Pack engine for Export (2026-10-05) |
