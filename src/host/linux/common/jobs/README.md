---
title: "src/host/linux/common/jobs/"
description: "Linux host job runner. Keyed background jobs return on the GTK main thread. The same key cancels the older job."
version: "1.1.0"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../../../README.md
  - ../../../../../kit/rules/files.md
  - ../../../../../kit/RULES.md
last_updated: "2026-10-24"
---

# src/host/linux/common/jobs/

Background work the main thread can cancel. A newer job with the same key replaces the older one. Dropping the handle cancels that job. A result from an older generation is not delivered. Moved whole from `src/jobs/`. It is not split.

**Related:** [src/README.md](../../../../README.md) · [files.md](../../../../../kit/rules/files.md) · [RULES.md](../../../../../kit/RULES.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Keyed job runner and the cancel-flag helpers. Results return on the GTK main thread through a 16 ms poll. Sync tracking's compare and its quiet probe are the callers. Apply and undo stay on their own worker |
| `tests.rs` | Same-key cancel, a dropped stale result, cancel on drop, and no worker left after the job ends (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../../../kit/rules/files.md).

## Document history

| Version | Notes |
|---------|--------|
| 1.1.0 | Moved whole from `src/jobs/` to the Linux host (2026-10-24) |
| 1.0.0 | Keyed runner whose results return on the GTK main thread (2026-10-12) |
