---
title: "src/github/"
description: Catalog of GitHub device-flow OAuth, libsecret, and explicit REST/GraphQL. Open when splitting this module; not window chrome.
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

# src/github/

GitHub protocol. No sockets except through injected `GitHubTransport`. Continuity: [continuity.md](../../docs/project_build/continuity.md). Still one leaf (`mod.rs`); quality-v1 P6 splits nouns if still ≳ 1500 prod.

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Device flow, token store, user/repo/PR/issue lists, HTTPS git auth helper |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). New `.rs` leaves get a row in this table in the same change set.
