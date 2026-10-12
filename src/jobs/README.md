---
title: "src/jobs/"
description: "Keyed background jobs whose results return on the GTK main thread. The same key cancels the older job. Open when a worker should replace an older run."
version: "1.0.0"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../kit/RULES.md
  - ../../docs/WORKBOARD.md
last_updated: "2026-10-12"
---

# src/jobs/

Background work the main thread can cancel. A newer job with the same key replaces the older one. Dropping the handle cancels that job. A result from an older generation is not delivered.

**Related:** [files.md](../../kit/rules/files.md) · [RULES.md](../../kit/RULES.md) · [WORKBOARD.md](../../docs/WORKBOARD.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Keyed job runner and the cancel-flag helpers. Results return on the GTK main thread through a 16 ms poll. Sync tracking's compare and its quiet probe are the callers. Apply and undo stay on their own worker |
| `tests.rs` | Same-key cancel, a dropped stale result, cancel on drop, and no worker left after the job ends (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
