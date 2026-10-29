---
title: "P13 edge cases"
description: "Procedure and checklist for P13 of afs-fcn: streaming, minified lines, out-of-repo symlinks, mid-scan changes, and the watcher trait."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P12-cli.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P13 edge cases

Procedure and checklist for P13 of afs-fcn: streaming, minified lines, out-of-repo symlinks, mid-scan changes, and the watcher trait.

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P12](P12-cli.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 13. Very large files fall back to streaming. Handle minified files whose single lines run to megabytes. Symlinks that point outside the repo. Files that change while a scan is running. Watcher: `notify` or GIO behind a swappable trait.

Review agreements to encode (not OD-*):

- Do not follow out-of-repo symlinks; show them as skipped.
- Cut minified excerpts by a window of columns, not by lines; mark truncated/minified.
- Mark mid-scan changes stale and offer re-scan; avoid mmap that crashes if a file shrinks.

## Dependencies

Scan paths from P01–P03; invalidation hooks on the engine.

## Approved crates

- `notify` **or** GIO, behind a swappable trait (AP-3)

## Procedure

1. Define a watcher trait; implement with `notify` or GIO; keep core search free of a hard watcher choice.
2. Stream very large files instead of loading them whole.
3. For megabyte-long minified lines, excerpt by column/byte window and mark truncated or minified.
4. Detect symlinks whose targets leave the repo; do not follow; surface as skipped.
5. On mid-scan modification, mark results stale and offer re-scan; prefer chunked reads over fragile mmap.
6. Watch directories with care on large repos if watch limits bite (review guidance); exact fallback policy is an open point.

## Checklist — declared checks

- [ ] Watcher is behind a trait; implementation is `notify` or GIO
- [ ] Large files can stream
- [ ] Minified long lines use a column/byte window with a truncated/minified mark
- [ ] Out-of-repo symlinks are skipped visibly, not followed
- [ ] Mid-scan changes mark results stale with a re-scan path
- [ ] Core search has no hard dependency on a single watcher crate
