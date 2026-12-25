---
title: "src/build/"
description: Catalog of cargo wrapper, certify, density report, changed-test filter list, quiet git-mgr test report, uninstalled run, schema tool, and vendored hayro 0.7.1. Post certify byte-scans the release binary and fails when a test-only or debug-only marker is present. The density report always exits 0 and is not a certify gate.
version: "1.0.16"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../certification/README.md
  - ../../meson.build
last_updated: "2026-12-24"
---

# src/build/

Procedure scripts (verb filenames allowed only here). Meson calls `cargo.sh`. Uninstalled launch: `./src/build/run-dev.sh`. `density.py` reports Rust line budgets and always exits 0. `test_scope.py` lists cargo filters for Rust files that differ from HEAD. `test_git_mgr.py` runs that suite and prints `n/N`, each failure without its stack backtrace, and a closing summary. Vendored hayro 0.7.1, with the `render_region` patch, lives in `vendor/`.

**Related:** [files.md](../../kit/rules/files.md) · [certification](../../certification/README.md) · [meson.build](../../meson.build)

## Files

| File | Function |
|------|----------|
| `cargo.sh` | Meson → `cargo build` → copy `git-mgr` (temp+mv; `LIBGIT2_NO_VENDOR=1`; `CARGO_NET_OFFLINE` default true) |
| `certify.py` | Pre/post certificates into `certification/last_certification.*`; `cargo audit --no-fetch`; `--post` byte-scans the release binary for test-only and debug-only names |
| `certify_tests.py` | Unit tests: audit argv stays `--no-fetch`; the strip-marker list matches the inventory below |
| `density.py` | Reports product and test lines for `.rs` files under `src/` that differ from HEAD, or every such file with `--all`; always exits 0 |
| `density_tests.py` | Unit tests for the inline `#[cfg(test)]` split, an over-soft product file, and a missing `//!` line |
| `test_scope.py` | Lists one cargo filter per changed `.rs` file under `src/`; `--run` executes each filter through `test_git_mgr.py` and is not a certify gate |
| `test_scope_tests.py` | Unit test that `src/worktree/excludes.rs` maps to `worktree::excludes` without git |
| `test_git_mgr.py` | Runs `cargo test --offline --quiet --bin git-mgr` one test at a time and prints `n/N`, each failure without its stack backtrace, and a closing summary |
| `test_git_mgr_tests.py` | Unit tests for that counter and for a failure block that omits passing names |
| `link-dev-icons.sh` | Symlinks `data/icons/Adwaita/` into `build/share/icons/` (`git-manager` and `hicolor`) using the `install_data` rows in `data/meson.build`. Does not copy SVG bytes |
| `run-dev.sh` | Uninstalled meson compile + launch. Sets `GIT_MGR_DEVEL=1` so the process id is `io.github.gitmanager.GitManager.Devel` and the window title is `Git Manager (dev)`. Settings stay on the installed schema. Runs certify unless `--no-build`; `CARGO_NET_OFFLINE` default true. Calls `link-dev-icons.sh` and puts `build/share` first on `XDG_DATA_DIRS` |
| `schema_build.rs` | Cargo build script. Copies the GSettings schema and may set `GM_TEST_SCHEMA_DIR` for tests |
| `schema_tool.rs` | Runs the schema compiler for `schema_build.rs`, or returns a warning when that tool is missing or fails |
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
| `schema_tool` | `src/build/schema_tool.rs`, module from `src/main.rs`. `schema_build.rs` uses the same file only for the build script | `#[cfg(test)]` in the product binary |
| `picker_size` | `src/app/window/picker_size.rs` from `window/mod.rs` | `#[cfg(test)]` |
| `card_shots` | `src/app/window/card_shots.rs` from `window/mod.rs` | `#[cfg(test)]` |
| `pane_tests` | `src/tools/pane_tests.rs` from `pane.rs` | `#[cfg(test)]` |
| `GM_TEST_SCHEMA_DIR` | `option_env!` in `src/app/settings.rs`. `schema_build.rs` may set it for the compiler | Lookup is `#[cfg(test)]` |
| `GM_VISUAL` | Read by the ignored `card_shots` test. The test never sets it | `#[cfg(test)]` |
| `run_enter_hits` | Hit counter on Enter in `src/app/window/center_keys.rs` | `#[cfg(test)]` |
| `GIT_MGR_PICKER_DEBUG` | Operator trace in `src/app/window/picker.rs` | debug builds only |

The memory settings backend in `settings.rs` is `#[cfg(test)]`. There is no debug slow-refresh log. `GIT_MGR_TEST_WINDOWS` is read only inside `test_support`. `GIT_MGR_PICKER_DEBUG` is an operator trace in `picker.rs` for debug builds only.

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).

## Document history

| Version | Notes |
|---------|--------|
| 1.0.16 | `test_git_mgr.py` leaves off the stack backtrace and still counts a test whose status stayed on the output line (2026-12-24) |
| 1.0.15 | `test_git_mgr.py` prints `n/N` for every finished test, the failure text when it happens, and a closing summary (2026-12-24) |
| 1.0.14 | `test_git_mgr.py` reports the `git-mgr` suite as a counter and failures (2026-12-24) |
| 1.0.13 | Cargo build script moved from the repo root to `schema_build.rs` (2026-10-29) |
| 1.0.12 | `link-dev-icons.sh` also builds the `git-manager` theme layout (2026-10-28) |
| 1.0.11 | `link-dev-icons.sh` builds the dev hicolor layout. `run-dev.sh` searches `build/share` first (2026-10-25) |
| 1.0.9 | `test_scope.py` lists cargo filters for changed Rust files; `--run` executes only those filters (2026-10-18) |
| 1.0.8 | `density.py` reports Rust line budgets and always exits 0 (2026-10-18) |
| 1.0.7 | Vendored hayro 0.7.1 with the `render_region` patch under `vendor/` (2026-10-10) |
| 1.0.6 | `GIT_MGR_PICKER_DEBUG` joins the release strip list. The trace is debug builds only (2026-10-09) |
| 1.0.5 | `card_shots` joins the release strip list. `GM_VISUAL` is the ignored review-shot gate (2026-10-09) |
| 1.0.4 | Post certify `strip-check` fails when the release binary contains a test-only marker (2026-10-09) |
| 1.0.3 | Schema compiler helper used by the build script (2026-10-09) |
| 1.0.2 | Offline certify (`cargo audit --no-fetch`) and `CARGO_NET_OFFLINE` on compile/launch (2026-09-21) |
| 1.0.1 | Catalog of cargo wrapper, certify, and uninstalled run |
