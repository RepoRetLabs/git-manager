---
title: "src/host/linux/common/library/"
description: "Linux host library adapters: GSettings recent paths, desktop trash, and the archive identity cache directory."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../../../README.md
  - ../../../../../kit/rules/files.md
  - ../../../../library/README.md
last_updated: "2026-10-24"
---

# src/host/linux/common/library/

Linux host half of the projects library. Listing, zip policy, and the identity reader stay in [src/library/](../../../../library/README.md).

**Related:** [src/README.md](../../../../README.md) · [files.md](../../../../../kit/rules/files.md) · [src/library/](../../../../library/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Host face. Declares recent-path settings, desktop trash, and the identity cache directory |
| `recents.rs` | `load` and `remember` for `recent-repositories` in `gio::Settings`. Merge and labels stay in `src/library/recents.rs` |
| `trash.rs` | `trash_path` through `gio::File::trash`. Zip and close policy stay in `src/library/archive_write.rs` |
| `identity_cache_dir.rs` | `platform_identity_cache_dir` from `glib::user_cache_dir`. Key, cap, and zip read stay in `src/library/identity_cache.rs` |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../../../kit/rules/files.md). A new leaf is a noun.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | GSettings recents, desktop trash, and the identity cache directory split out of `src/library/` (2026-10-24) |
