---
title: "Git Manager — Security and code-validation certification"
description: Operator guide for tracked pre/post compile self-attestation. Post checks cover ELF hardening and a byte scan that the release binary omits test-only names and the picker debug switch.
version: "1.2.4"
status: current
audience:
  - developers
  - security
doc_type: other
related:
  - ../kit/RULES.md
  - ../kit/rules/security.md
  - ../SECURITY.md
last_updated: "2026-10-09"
---

# Git Manager — Certification

Developer **self-attestation** that declared Domain A (SAST) and Domain B (style / validation) passed **before** compile, and that declared hardening checks passed **after**. Not a third-party audit, SOC 2, or ISO seal. The Git Manager binary must **not** read this folder. Portable [kit/rules/security.md](../kit/rules/security.md) gitignores `last_certification.*`; this repository’s hub overlay tracks the pair.

**Related:** [kit security](../kit/rules/security.md#security-and-code-validation-certification) · [SECURITY.md](../SECURITY.md) · [RULES](../kit/RULES.md#language-surface-inventory)

Harness: `src/build/certify.py`. `./src/build/run-dev.sh` (with compile) runs `--pre`, meson compile, then `--post`. `--no-build` skips certify (launch only).

## When recipes run

| Recipe | Pre | Compile | Post |
|--------|-----|---------|------|
| Product compile (`./src/build/run-dev.sh`) | `python3 src/build/certify.py --pre` (Domain B then Domain A) | meson | `python3 src/build/certify.py --post --binary build/git-mgr` (ELF RELRO, BIND_NOW, PIE, strip-check) |
| Installable `.deb` (when `build-deb.sh` exists) | same pre | meson `--prefix=/usr` | hardening + host `lintian` as packaging policy requires (P5) |

The harness:

1. Clears `certification/logs/` at the start of **pre**.
2. Runs declared Domain B then Domain A; writes `last_certification.pre.json` / `.txt` and copies that snapshot to `last_certification.*`.
3. After compile, runs declared post checks; writes the canonical `last_certification.*` pair.
4. On any failure: writes `logs/`, `OverallPass: false`, exits non-zero. Stops the recipe.

Do **not** invent `last_certification.*` by hand. Missing required tools fail (`OverallPass: false`), they are not skipped.

`./src/build/run-dev.sh` and `src/build/cargo.sh` default `CARGO_NET_OFFLINE=true`. Certify runs `cargo audit --no-fetch`, so it does not git-fetch `https://github.com/RustSec/advisory-db.git` and does not update the crates.io index. A missing local advisory database fails the check. Seed the caches with an explicit online `CARGO_NET_OFFLINE=false cargo fetch` and `CARGO_NET_OFFLINE=false cargo audit` (that fetch is not a Git Manager GitHub action). The running app still networks only for explicit GitHub actions ([SECURITY.md](../SECURITY.md)).

## Declared surfaces

Declared inventory is **Rust** and **Python** (Nautilus extension) ([RULES](../kit/RULES.md#language-surface-inventory)). `certify.py` is a build helper, not the Python product surface.

| Surface | Domain B | Domain A | Pass |
|---------|----------|----------|------|
| Rust | `cargo fmt --check` + kit clippy (`cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`) | `cargo audit --no-fetch` (exit 0 against the local `~/.cargo/advisory-db`; allowed git2 unsound warnings still pass) | exit 0 |
| Python | `python3 -m pylint --rcfile=.pylintrc src/nautilus/git_manager_nautilus.py` | `python3 -m bandit -r src/nautilus` | pylint 10.00/10; bandit exit 0 |

Post-compile checks are **not** Domain A/B: GNU_RELRO, BIND_NOW, ELF Type DYN (PIE) on `build/git-mgr`. `strip-check` reads that binary as bytes and fails when a name from the strip list in [src/build/README.md](../src/build/README.md) is present, including test-only names and `GIT_MGR_PICKER_DEBUG`. The scan is pure Python. On Windows the `--binary` default is `build/git-mgr.exe`.

## Outputs

| File | Git |
|------|-----|
| `last_certification.pre.json` / `.txt` | **tracked** — after pre gates |
| `last_certification.json` / `.txt` | **tracked** — canonical pair (post) |
| `logs/` | gitignored; cleared at the start of each pre run |

JSON shape: [Certificate shape](../kit/rules/security.md#certificate-shape-illustrative). Include `Phase` (`pre` / `post`). Privacy: paths, versions, rule ids, counts — never secrets.

## Disclaimer

This attests automated checks for one git tree at one time. It does not prove Git Manager privacy/network locks in [SECURITY.md](../SECURITY.md), Debian NEW, or end-user install health.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.2.4 | Strip list includes `GIT_MGR_PICKER_DEBUG`. Windows `--binary` default is `build/git-mgr.exe` (2026-10-09) |
| 1.2.3 | Post `strip-check` reads the release binary and fails on test-only names (2026-10-09) |
| 1.2.2 | Domain A `cargo audit --no-fetch`; launch/compile default `CARGO_NET_OFFLINE` (2026-09-21) |
| 1.2.1 | Note portable kit gitignore vs this hub overlay tracking the pair |
| 1.2.0 | Python Nautilus extension: pylint + bandit in the harness |
| 1.1.0 | P4: `build-aux/certify.py` + `run-dev.sh` write the tracked pre/post pair |
| 1.0.1 | Rust surfaces declared; P0 still has no certify harness (P4) |
| 1.0.0 | Pre/post tracked pair; logs gitignored; recipes deferred until product compile exists |
