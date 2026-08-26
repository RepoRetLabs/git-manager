---
title: "Git Manager — Security and code-validation certification"
description: Operator guide for tracked pre/post compile self-attestation certificates.
version: "1.0.1"
status: current
audience:
  - developers
  - security
doc_type: other
related:
  - ../kit/RULES.md
  - ../kit/rules/security.md
  - ../SECURITY.md
last_updated: "2026-08-25"
---

# Git Manager — Certification

Developer **self-attestation** that declared Domain A (SAST) and Domain B (style / validation) passed **before** compile, and that declared hardening / packaging checks passed **after**. Not a third-party audit, SOC 2, or ISO seal. The Git Manager binary must **not** read this folder.

**Related:** [kit security](../kit/rules/security.md#security-and-code-validation-certification) · [SECURITY.md](../SECURITY.md) · [RULES](../kit/RULES.md#language-surface-inventory)

Concept copied from Markdown Editor: one `certification/` folder, a **pre** pair then a **post** pair, fail logs gitignored, missing tools fail.

## When recipes run

| Recipe | Pre | Compile | Post |
|--------|-----|---------|------|
| Product compile (when `run-dev.sh` / Meson exists) | Declared Domain B + Domain A | meson / cargo | Declared hardening (e.g. ELF RELRO) |
| Installable `.deb` (when `build-deb.sh` exists) | same pre | meson `--prefix=/usr` | hardening + host `lintian` as packaging policy requires |

P0 still has **no certify harness** (that is P4). Do **not** invent `last_certification.*` by hand. When recipes land, they should call a harness (typical: `build-aux/certify.py`) that:

1. Clears `certification/logs/` at the start of **pre**.
2. Runs declared Domain B then Domain A; writes `last_certification.pre.json` / `.txt` and copies that snapshot to `last_certification.*`.
3. After compile, runs declared post checks; writes the canonical `last_certification.*` pair.
4. On any failure: writes `logs/`, `OverallPass: false`, exits non-zero. Stops the recipe.

## Declared surfaces

Declared inventory is **Rust** ([RULES](../kit/RULES.md#language-surface-inventory)). P0 still has no certify harness (P4); recipes write the pair later.

| Surface | Domain B | Domain A | Pass |
|---------|----------|----------|------|
| Rust | `cargo fmt --check` + kit clippy (`cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`) | `cargo audit` | exit 0 |

Post-compile checks are **not** Domain A/B. Name them on the recipe when packaging exists.

## Outputs

| File | Git |
|------|-----|
| `last_certification.pre.json` / `.txt` | **tracked** — after pre gates |
| `last_certification.json` / `.txt` | **tracked** — canonical pair (post, or pre if compile never ran) |
| `logs/` | gitignored; cleared at the start of each pre run |

JSON shape: [Certificate shape](../kit/rules/security.md#certificate-shape-illustrative). Include `Phase` (`pre` / `post`). Privacy: paths, versions, rule ids, counts — never secrets.

## Disclaimer

This attests automated checks for one git tree at one time. It does not prove Git Manager privacy/network locks in [SECURITY.md](../SECURITY.md), Debian NEW, or end-user install health.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | Rust surfaces declared; P0 still has no certify harness (P4) |
| 1.0.0 | Pre/post tracked pair; logs gitignored; recipes deferred until product compile exists |
