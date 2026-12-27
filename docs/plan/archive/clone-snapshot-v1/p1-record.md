---
title: "Record depth and pin"
description: "Working text for storing history depth and a pinned snapshot on the private clone record."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../project_build/git-mgr-dir.md
  - path: ../../../../ARCHITECTURE.md
last_updated: "2026-12-26"
---

# Record depth and pin

Working text for storing history depth and a pinned snapshot on the private clone record.

## Do

Extend `.git/git-manager/clone.json` in [clone_record.rs](../../../../src/worktree/clone_record.rs). Keep `version` at 1. Add these optional fields beside the existing `base`:

| Field | When present |
|-------|----------------|
| `depth` | A non-negative integer. `0` means the snapshot commit and no parents. `N` means that commit plus N parents. |
| `pinned` | True when the user chose a snapshot that was not the tip. |
| `snapshot_subject` | The one-line subject of that commit. |
| `snapshot_at` | The committer time as an RFC3339 string. |

A body with no `depth` parses as a full history. Do not rewrite an existing clone that lacks the field. A new writer in a later phase is what stores `0`.

`pinned` absent means false. `snapshot_subject` and `snapshot_at` absent mean the panel keeps using the commit it can already read. A malformed `depth`, `pinned`, or `snapshot_at` refuses the record the same way a malformed `base` does.

Update [git-mgr-dir.md](../../../project_build/git-mgr-dir.md) in this phase so the private clone row names these fields. `.git-mgr/github/` stays the unpacked GitHub cache. Do not put the preference there.

This phase reads and writes the record only. It does not change clone, fetch, or the window.

## Done when

- A record with no `depth` still parses as a full history and still round-trips.
- `depth` 0, a positive `depth`, `pinned`, `snapshot_subject`, and `snapshot_at` round-trip in the private file.
- A malformed new field refuses the record.
- The layout map names the fields and still says `github/` is not packed.
- The checks named on the workboard pass for this edit.
