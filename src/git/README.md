---
title: "src/git/"
description: Catalog of local git2 (walk, status, restore, commit, conflicts, explicit fetch/push). Open when splitting this module; not GitHub HTTP.
version: "1.0.0"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../docs/project_build/continuity.md
  - ../../SECURITY.md
last_updated: "2026-09-11"
---

# src/git/

Local Git via distro libgit2. Continuity: [continuity.md](../../docs/project_build/continuity.md). Still one leaf (`mod.rs`); quality-v1 P8 splits nouns if still ≳ 1500 prod.

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Worktree resolve, commit walk, status, restore, confirmed commit, conflicts, fetch/push/pull |
| `tests.rs` | git2 walk/status/restore/commit tests (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). New `.rs` leaves get a row in this table in the same change set.
