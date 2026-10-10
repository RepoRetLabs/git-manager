---
title: "src/build/"
description: Catalog of cargo wrapper, certify, uninstalled run, schema tool, and vendored hayro 0.7.1. Post certify byte-scans the release binary and fails when a test-only or debug-only marker is present.
version: "1.0.7"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../certification/README.md
  - ../../meson.build
last_updated: "2026-10-10"
---

# src/build/

Procedure scripts (verb filenames allowed only here). Meson calls `cargo.sh`. Uninstalled launch: `./src/build/run-dev.sh`. Vendored hayro 0.7.1, with the `render_region` patch, lives in `vendor/`.

**Related:** [files.md](../../kit/rules/files.md) · [certification](../../certification/README.md) · [meson.build](../../meson.build)

## Files

| File | Function |
|------|----------|
| `cargo.sh` | Meson → `cargo build` → copy `git-mgr` (temp+mv; `LIBGIT2_NO_VENDOR=1`; `CARGO_NET_OFFLINE` default true) |
| `certify.py` | Pre/post certificates into `certification/last_certification.*`; `cargo audit --no-fetch`; `--post` byte-scans the release binary for test-only and debug-only names |
| `certify_tests.py` | Unit tests: audit argv stays `--no-fetch`; the strip-marker list matches the inventory below |
| `run-dev.sh` | Uninstalled meson compile + launch; runs certify unless `--no-build`; `CARGO_NET_OFFLINE` default true |
| `schema_tool.rs` | Build-script helper that runs the schema compiler, or returns a warning when that tool is missing or fails |
| `vendor/` | Vendored hayro 0.7.1 and the `render_region` patch (`vendor/README.md`) |

## Release strip markers

`python3 src/build/certify.py --post` reads `build/git-mgr` as bytes and records `strip-check`. The check fails when any name below is present. `certify_tests.py` requires this fence to equal `STRIP_MARKERS` in `certify.py`.

```text
test_support
schema_tool
picker_size
card_shots
pane_tests
GM_TEST_SCHEMA_DIR
GM_VISUAL
run_enter_hits
GIT_MGR_PICKER_DEBUG
```

| Marker | Where it lives | Release build |
|--------|----------------|---------------|
| `test_support` | `src/test_support.rs`, module from `src/main.rs` | `#[cfg(test)]` |
| `schema_tool` | `src/build/schema_tool.rs`, module from `src/main.rs`. `build.rs` uses the same file only for the build script | `#[cfg(test)]` in the product binary |
| `picker_size` | `src/app/window/picker_size.rs` from `window/mod.rs` | `#[cfg(test)]` |
| `card_shots` | `src/app/window/card_shots.rs` from `window/mod.rs` | `#[cfg(test)]` |
| `pane_tests` | `src/tools/pane_tests.rs` from `pane.rs` | `#[cfg(test)]` |
| `GM_TEST_SCHEMA_DIR` | `option_env!` in `src/app/settings.rs`. `build.rs` may set it for the compiler | Lookup is `#[cfg(test)]` |
| `GM_VISUAL` | Read by the ignored `card_shots` test. The test never sets it | `#[cfg(test)]` |
| `run_enter_hits` | Hit counter on Enter in `src/app/window/center_keys.rs` | `#[cfg(test)]` |
| `GIT_MGR_PICKER_DEBUG` | Operator trace in `src/app/window/picker.rs` | debug builds only |

The memory settings backend in `settings.rs` is `#[cfg(test)]`. There is no debug slow-refresh log. `GIT_MGR_TEST_WINDOWS` is read only inside `test_support`. `GIT_MGR_PICKER_DEBUG` is an operator trace in `picker.rs` for debug builds only.

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).

## Document history

| Version | Notes |
|---------|--------|
| 1.0.7 | Vendored hayro 0.7.1 with the `render_region` patch under `vendor/` (2026-10-10) |
| 1.0.6 | `GIT_MGR_PICKER_DEBUG` joins the release strip list. The trace is debug builds only (2026-10-09) |
| 1.0.5 | `card_shots` joins the release strip list. `GM_VISUAL` is the ignored review-shot gate (2026-10-09) |
| 1.0.4 | Post certify `strip-check` fails when the release binary contains a test-only marker (2026-10-09) |
| 1.0.3 | Schema compiler helper used by the build script (2026-10-09) |
| 1.0.2 | Offline certify (`cargo audit --no-fetch`) and `CARGO_NET_OFFLINE` on compile/launch (2026-09-21) |
| 1.0.1 | Catalog of cargo wrapper, certify, and uninstalled run |
