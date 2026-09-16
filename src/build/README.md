---
title: "src/build/"
description: Catalog of developer/build procedure scripts (cargo wrapper, certify, uninstalled run). Open when changing compile or certificate recipes; not product GTK.
version: "1.0.1"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../certification/README.md
  - ../../meson.build
last_updated: "2026-09-16"
---

# src/build/

Procedure scripts (verb filenames allowed only here). Meson calls `cargo.sh`. Uninstalled launch: `./src/build/run-dev.sh`.

**Related:** [files.md](../../kit/rules/files.md) · [certification](../../certification/README.md) · [meson.build](../../meson.build)

## Files

| File | Function |
|------|----------|
| `cargo.sh` | Meson → `cargo build` → copy `git-mgr` (temp+mv; `LIBGIT2_NO_VENDOR=1`) |
| `certify.py` | Pre/post compile certificates into `certification/last_certification.*` |
| `run-dev.sh` | Uninstalled meson compile + launch; runs certify unless `--no-build` |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
