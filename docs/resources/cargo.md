---
title: "Cargo"
description: "How to compile, certify, and run the git-mgr tests. The suite report is n/N, each failure with one suite-context line and no stack backtrace, and a closing summary."
version: "1.0.3"
status: current
doc_type: other
related:
  - path: ../../src/build/README.md
  - path: ../../README.md
  - path: ../../certification/README.md
  - path: ../project_build/testing.md
  - path: ../../kit/RULES.md
last_updated: "2026-12-24"
---

# Cargo

How to compile, certify, and run the git-mgr tests. The suite report is n/N, each failure with one suite-context line and no stack backtrace, and a closing summary.

## Test `git-mgr`

From the repository root:

```bash
python3 src/build/test_git_mgr.py
```

That runs `cargo test --offline --quiet --bin git-mgr` one test at a time. Progress is `n/N`. `n` is how many tests have finished, including passed and ignored tests. `N` is how many this run started. On a terminal the counter stays on one line. A passing test prints nothing else. A failing test prints, at that moment, its name, panic location, assertion, and captured output. The stack backtrace is left off. The summary is the counts, then the failed names, for example `3/3  passed 1, failed 1, ignored 1, 0.02s`. The process exits with cargo's status.

A failure also prints one `suite-context` line before the panic. It names how many toplevels are visible, whether one is active (`yes` or `no`), and the clipboard formats. It does not include clipboard text. Example: `suite-context: toplevels 2 visible, active no, clipboard formats text/uri-list`. No formats prints `none`. No display prints `unavailable`.

When a window permit ends, the harness closes every leftover toplevel and drains main-loop work that is already queued. The next test does not inherit that window. The drain stops after 80 iterations.

Words after the script are a libtest filter or option:

```bash
python3 src/build/test_git_mgr.py tree_guide_lines --test-threads=1
```

A compile error prints the compiler text and does not print a counter.

A one-test proof that must show `running 1 test` stays the raw command in [testing.md](../project_build/testing.md). This script is the suite report.

## Other cargo commands

| You want | Command |
|----------|---------|
| Build through Meson | Meson calls [src/build/cargo.sh](../../src/build/cargo.sh). `LIBGIT2_NO_VENDOR=1` comes from `.cargo/config.toml`. `CARGO_NET_OFFLINE` defaults to true |
| Launch uninstalled | `./src/build/run-dev.sh` |
| Certify before and after that build | `python3 src/build/certify.py --pre`, then `--post`. Audit is `cargo audit --no-fetch` |
| List tests for changed Rust files | `python3 src/build/test_scope.py`. `--run` executes each filter through `test_git_mgr.py` |
| Seed the offline caches | `CARGO_NET_OFFLINE=false cargo fetch` and `CARGO_NET_OFFLINE=false cargo audit` |

The running app does not use those caches. GitHub network stays on explicit Sign in, Fetch, and Push.
