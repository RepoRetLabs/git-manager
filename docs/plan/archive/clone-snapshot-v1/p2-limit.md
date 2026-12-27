---
title: "Limit the clone fetch"
description: "Working text for downloading a new linked clone at the recorded history depth."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ./p1-record.md
  - path: ../../../../ARCHITECTURE.md
last_updated: "2026-12-26"
---

# Limit the clone fetch

Working text for downloading a new linked clone at the recorded history depth.

## Do

Depends on `p1`. Change the linked public clone in [resolve.rs](../../../../src/git/resolve.rs). A repository the user can edit stays a full clone.

Map the stored depth onto libgit2:

| Record | Fetch |
|--------|--------|
| `depth` absent, or the user chose All | No depth limit. Today's full fetch. |
| `depth` 0 | Fetch depth 1. One commit, the snapshot. |
| `depth` N | Fetch depth N+1. The snapshot plus N parents. |

Fetch the default branch only. Do not download tags. Checkout that snapshot. Write `depth` onto the private record when the clone finishes. The default for this path is `0` once `p3` offers the control. Until that control exists, this phase's caller passes `0`.

The tip at clone time is not pinned. `pinned` stays false. Store `base` as that tip, plus `snapshot_subject` and `snapshot_at` when the commit provides them.

Local-only files and the cannot-commit rule are unchanged. This phase does not add the calendar and does not change Update from source.

## Done when

- A new linked clone with depth 0 contains the tip commit and does not contain its parent.
- Depth N contains that commit and N parents, and no further parents.
- A full choice still downloads history as today.
- An editable repository still clones in full.
- The checks named on the workboard pass for this edit.
