---
title: "Vendored hayro"
description: Hayro 0.7.1 under src/build/vendor, patched with render_region so a PDF tile can stay inside the 8192 edge cap. Records the re-vendor steps, the licences, the upstream URL credits that stay, including hayro/Cargo.lock index URLs, and the rule that cargo audit does not cover this copy. A re-vendor reads hayro's advisories and changelog by hand, and nothing changes until Shaine approves when a security concern turns up.
version: "1.0.3"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../README.md
  - ../../../kit/RULES.md
  - ../../../SECURITY.md
  - ../../../packaging/linux/debian/deb13/copyright
last_updated: "2026-10-24"
---

# Vendored hayro

Hayro 0.7.1 is copied here so a PDF page can be drawn as tiles. A full page at a high zoom can pass 8192 pixels on one edge. Hayro sizes a pixmap with `u16`, and this product keeps each edge at or below 8192. `render_region` translates the page by the tile origin, then applies the same scale and page clip as `render`. `render` calls it with origin `(0, 0)`. Product paint calls `render` for a whole page and `render_region` for a tile. The low-resolution page stays underneath that tile.

`hayro-interpret` and `hayro-syntax` stay registry crates. They are not copied here.

**Related:** [src/build](../README.md) · [kit/RULES.md](../../../kit/RULES.md) · [SECURITY.md](../../../SECURITY.md) · [debian copyright](../../../packaging/linux/debian/deb13/copyright)

## Files

| File | Function |
|------|----------|
| `hayro/` | Untouched hayro 0.7.1, except `src/lib.rs`, which has `render_region` |
| `hayro.patch` | Unified diff that adds `render_region` to `lib.rs` |
| `lib.rs.orig` | Untouched hayro 0.7.1 `src/lib.rs`. The patch applies to this text |

## Re-vendor

1. Copy the new hayro crate over `hayro/`. Drop `.cargo-ok`, `.cargo_vcs_info.json`, and `Cargo.toml.orig`. Keep `LICENSE-APACHE` and `LICENSE-MIT`.
2. Save the new `hayro/src/lib.rs` as `lib.rs.orig`.
3. `git apply hayro.patch` onto that untouched `lib.rs`. If it fails, fix `hayro/src/lib.rs` by hand, then refresh `hayro.patch` so it still rebuilds that file from `lib.rs.orig`.
4. Pin `hayro = "=<version>"`. Keep the `[patch.crates-io]` path and the workspace exclude.

## Licences

Hayro is Apache-2.0 OR MIT. Copyright is The Hayro Authors. Both licence texts stay in `hayro/`. The Debian copyright file names this copy.

## Upstream URL credits

These upstream URLs stay as published. Do not delete them when cleaning this copy.

| Where | Why it stays |
|-------|----------------|
| `hayro/Cargo.toml` `repository` line | Credit for the upstream project |
| `hayro/src/lib.rs` line 25 | Doc link to the upstream example |
| `hayro/src/lib.rs` line 30 | Doc link for the `embed-fonts` feature |
| `hayro/Cargo.lock` | Upstream lock data (index URLs) |

## Security

`cargo audit` does not cover this copy. On every re-vendor, read hayro's advisories and its changelog by hand. If a possible security concern turns up, nothing changes until Shaine approves.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | Debian copyright path is `packaging/linux/debian/deb13/copyright` (2026-10-24) |
| 1.0.2 | Product paint draws a sharp tile through `render_region` when a full page would pass 8192 pixels on one edge (2026-10-10) |
| 1.0.1 | A re-vendor reads hayro's advisories and changelog, and the lock file stays as an upstream URL credit (2026-10-10) |
| 1.0.0 | Vendored hayro 0.7.1 and the `render_region` patch (2026-10-10) |
