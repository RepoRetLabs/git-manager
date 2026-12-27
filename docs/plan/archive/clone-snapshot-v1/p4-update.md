---
title: "Update at the stored depth"
description: "Working text for Update from source when the clone stores a limited history."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ./p1-record.md
  - path: ../../../project_build/git-mgr-dir.md
last_updated: "2026-12-26"
---

# Update at the stored depth

Working text for Update from source when the clone stores a limited history.

## Do

Depends on `p1`. A missing `depth` keeps today's full fetch and today's behind count. This phase does not shrink an existing full clone.

For a recorded depth, [remote.rs](../../../../src/git/remote.rs) fetches the new tip of the default branch at that same depth: libgit2 depth 1 when `depth` is 0, and depth N+1 when `depth` is N. It does not download tags. The source-update writer then replaces the files from that tip, as it does today. The progress line keeps counting files.

Do not walk commits that were never stored in order to paint a behind count. A depth-limited clone that is not pinned may still offer Update from source. The badge uses a count only when that count is already known without that walk.

A pinned clone shows no update badge and no update notification. The button stays available. Pressing it asks before the files leave the pin. Confirm fetches the tip at the stored depth, clears `pinned`, and moves `base`. Cancel leaves the snapshot in place. `p6` is what sets `pinned`. This phase honors the flag when it is already true.

The idle row check still does not fetch.

## Done when

- Update on a depth-0 clone fetches the new tip and does not fetch its parents.
- A missing `depth` still updates as today.
- A pinned clone does not show an update badge, and Cancel keeps the current snapshot.
- A confirmed pin exit updates the files, clears `pinned`, and keeps the same depth.
- The checks named on the workboard pass for this edit.
