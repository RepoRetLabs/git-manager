---
title: "src/build/"
description: Catalog of developer/build procedure scripts (cargo wrapper, certify, uninstalled run, schema tool). Open when changing compile or certificate recipes; not product GTK.
version: "1.0.3"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../certification/README.md
  - ../../meson.build
last_updated: "2026-10-09"
---

# src/build/

Procedure scripts (verb filenames allowed only here). Meson calls `cargo.sh`. Uninstalled launch: `./src/build/run-dev.sh`.

**Related:** [files.md](../../kit/rules/files.md) · [certification](../../certification/README.md) · [meson.build](../../meson.build)

## Files

| File | Function |
|------|----------|
| `cargo.sh` | Meson → `cargo build` → copy `git-mgr` (temp+mv; `LIBGIT2_NO_VENDOR=1`; `CARGO_NET_OFFLINE` default true) |
| `certify.py` | Pre/post compile certificates into `certification/last_certification.*`; `cargo audit --no-fetch` |
| `certify_tests.py` | Unit tests: audit argv stays `--no-fetch` and fetch failures are recognized |
| `run-dev.sh` | Uninstalled meson compile + launch; runs certify unless `--no-build`; `CARGO_NET_OFFLINE` default true |
| `schema_tool.rs` | Build-script helper that runs the schema compiler, or returns a warning when that tool is missing or fails |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).

## Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | Schema compiler helper used by the build script (2026-10-09) |
| 1.0.2 | Offline certify (`cargo audit --no-fetch`) and `CARGO_NET_OFFLINE` on compile/launch (2026-09-21) |
| 1.0.1 | Catalog of cargo wrapper, certify, and uninstalled run |
