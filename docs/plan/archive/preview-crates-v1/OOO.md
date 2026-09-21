---
title: "preview-crates-v1 — order of operations"
description: Owns goals, locked Rust-crate decode model, QA contracts, and phased order of operations to replace poppler-glib FFI and pixbuf SVG/raster with image, resvg, and hayro.
version: "1.0.4"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/workboard.md
  - ../../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-20"
---

# preview-crates-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**QA:** tests a phase ships are contracts (same change set).

Display stays GTK (`gdk::MemoryTexture` + `gtk::Picture`). **Decode** of jailed preview bytes becomes Rust crates. GTK / VTE / libgit2 / libsoup / libsecret stay distro C — this program does not replace those.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Evaluation](#2-evaluation)
3. [Locked crate model](#3-locked-crate-model)
4. [Runtime order](#4-runtime-order)
5. [Constraint map](#5-constraint-map)
6. [QA contracts](#6-qa-contracts)
7. [Master order of operations](#7-master-order-of-operations)
8. [Verification](#8-verification)
9. [Docs and CHANGELOG](#9-docs-and-changelog)
10. [Risks](#10-risks)
11. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Raster jpg/jpeg/png/bmp decode with the **`image`** crate (not gdk-pixbuf `Texture::from_bytes` as the decoder). |
| G2 | SVG decode with **`resvg` / `usvg` / `tiny-skia`**. Keep `svg_external_denied`. No librsvg / PixbufLoader. |
| G3 | PDF first page with **`hayro`**. Delete `src/preview/pdf.rs` poppler FFI. |
| G4 | Remove meson `dependency('poppler-glib')` and debian `libpoppler-glib8t64`. |
| G5 | Jail, caps, fail-closed, no WebKit, no HTTP — unchanged from files-preview-v1. |

### Non-goals

| Item | Why |
|------|-----|
| Replace GTK / VTE / git2 / soup / libsecret | Product stack |
| WebKit / pdf.js / pdfium / mupdf | Still C/C++ or a browser |
| Dual Before/After image panes | Not this program |
| CMake | Unused |

### Invariants

```text
Do not start a product phase until it is active on the workboard.
No poppler, no PixbufLoader, no Picture::for_filename as the jail.
Decode in Rust crates; pixels go to gdk::MemoryTexture.
http(s)/file/data/javascript, .git, .git-mgr, oversize → Deny / Binary.
Encrypted PDF / hayro error → fail closed (binary StatusPage).
Tests never open live github.com.
```

---

## 2. Evaluation

| Surface | Today | After |
|---------|--------|--------|
| Raster | `gdk::Texture::from_bytes` (pixbuf) | `image` → RGBA → `MemoryTexture` |
| SVG | `PixbufLoader` svg+xml (librsvg) | `resvg` pixmap → `MemoryTexture` |
| PDF | `pdf.rs` `extern "C"` poppler-glib | `hayro::render` first page → `MemoryTexture` |
| meson / .deb | `poppler-glib` / `libpoppler-glib8t64` | gone |
| `rust-version` | 1.83 | **1.92** (hayro 0.7 / resvg current) |

Host `rustc` is 1.98. Debian 13 rustc (~1.85) cannot build hayro 0.7; this `.deb` already vendors a prebuilt binary.

---

## 3. Locked crate model

Pins (workspace `Cargo.toml`; do not float majors):

| Crate | Pin | Features |
|-------|-----|----------|
| `image` | `0.25` | default-features **false**; `jpeg`, `png`, `bmp` only |
| `resvg` | `0.48` | default |
| `usvg` | `0.48` | default (or re-export via resvg if sufficient) |
| `tiny-skia` | `0.11` or whatever `resvg 0.48` requires — **do not dual-pin against resvg** |
| `hayro` | `0.7` | default; optional `embed-fonts` only if Default interpreter cannot paint text |

`rust-version = "1.92"`. Edition stays **2021**.

Shared output: `gdk::MemoryTexture::new(w, h, B8g8r8a8Premultiplied or R8g8b8a8, bytes, stride)` after a documented channel convert. Caps still `IMAGE_BYTES_MAX` / `PDF_BYTES_MAX` / `DECODE_PIXEL_MAX` / `SVG_RASTER_LONG_EDGE_MAX` / `PDF_PREVIEW_PAGES == 1`.

Hayro: `Pdf::new(bytes)` → first `pages()` → `render` with `RenderSettings` scale from `pdf_page_pixel_size` (or hayro x_scale/y_scale). `InterpreterSettings::default()`. No custom font HTTP. Fail closed if `Pdf::new` or empty pages.

resvg: `usvg::Tree::from_data`; do **not** set `resources_dir`. After parse, if `svg_external_denied` on the original markup, omit (keep that check **before** parse too).

---

## 4. Runtime order

```text
preview_kind + jail + cap
  Raster → image::load_from_memory → RGBA8 → MemoryTexture
  Svg    → svg_external_denied? omit
           usvg Tree → resvg render to tiny-skia Pixmap (svg_output_size)
           → MemoryTexture
  Pdf    → hayro first page → MemoryTexture
  err    → existing binary StatusPage
```

---

## 5. Constraint map

| Fact | Implication |
|------|-------------|
| Continuity: markdown, editor, preview | Surgical `paint.rs` / `pdf.rs` / `md_preview.rs` |
| Cargo.toml forbids undeclared crates | Declare in the S1 change set |
| hayro 0.7 is Rust 2024 internally | rust-version 1.92; our crate edition stays 2021 |
| meson only probes toolkit .pc | Delete poppler line; do not add cmake |
| files-preview-v1 oracles pin PixbufLoader / pdf.rs FFI | Update in the same phase that removes them |

**Surfaces**

| Surface | Paths |
|---------|--------|
| Crates | `Cargo.toml`, `Cargo.lock` |
| Decode | `src/preview/{paint.rs,pdf.rs,mod.rs,README.md,media.rs comments}` |
| Markdown images | `src/worktree/md_preview.rs` (call paint helper, not a second decoder) |
| Packaging | `meson.build`, `packaging/debian/control` |
| L4 | CLI-GUIDE, SECURITY, CHANGELOG, catalogs |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | `docs/WORKBOARD.md`, `docs/plan/preview-crates-v1/`, `docs/plan/README.md`, `docs/README.md` | Product Rust; L4 claims |
| **S1** | `Cargo.toml`, `Cargo.lock`, CHANGELOG rust-version/crates row if needed, `src/preview/README.md` note only | paint.rs; pdf.rs delete; meson; workboard |
| **S2** | `src/preview/paint.rs`, `paint_tests.rs`, `src/worktree/md_preview.rs` (raster path), `markdown_tests.rs` oracles if they pin `from_bytes`, catalogs | SVG/PDF crates usage yet; poppler delete; workboard |
| **S3** | `src/preview/paint.rs`, `paint_tests.rs`, `md_preview.rs` SVG path, tests | hayro; poppler delete; workboard |
| **S4** | `src/preview/{paint.rs,pdf.rs,mod.rs,media.rs comments,tests}`, meson, debian control, CLI-GUIDE, SECURITY, CHANGELOG, catalogs | WebKit; workboard; full rewrites |

---

## 6. QA contracts

| ID | Contract | Phase |
|----|----------|-------|
| T1 | `Cargo.toml` has `image` 0.25 (jpeg/png/bmp), `resvg` 0.48, `hayro` 0.7; no WebKit | S1 |
| T2 | `rust-version` is `1.92`; crate edition still 2021 | S1 |
| T3 | `cargo check` / `cargo test --all-targets` compile with those crates | S1 |
| T4 | Raster decode uses `image::` (not `Texture::from_bytes` as decoder) | S2 |
| T5 | jpg/png/bmp fixture bytes produce a texture; oversize still Deny | S2 |
| T6 | SVG uses `resvg` / `usvg`; no `PixbufLoader` | S3 |
| T7 | `svg_external_denied` still omits; long-edge cap still applied | S3 |
| T8 | PDF uses `hayro`; `pdf.rs` has **no** `extern "C"` / poppler | S4 |
| T9 | meson has no `poppler-glib`; debian Depends has no `libpoppler-glib8t64` | S4 |
| T10 | SECURITY / CLI-GUIDE / CHANGELOG: crates, not poppler; still no WebKit | S4 |

---

## 7. Master order of operations

```text
S0  Register annex + board
        │
        ▼
S1  Declare image / resvg / hayro; rust-version 1.92; lockfile
        │
        ▼
S2  Raster via image → MemoryTexture
        │
        ▼
S3  SVG via resvg
        │
        ▼
S4  PDF via hayro; delete poppler FFI + meson/debian; L4
        │
        ▼
Done  Archive annex
```

### S1 *(done `c6ecd44`)*

`image` 0.25.10, `resvg` 0.48.1, `hayro` 0.7.1; `rust-version` 1.92.

### S2 *(done `6688681`)*

Raster: `image::load_from_memory` → `MemoryTexture` `R8g8b8a8`. Markdown raster uses `paint::texture_from_media_bytes`.

### S3 *(done `2bc07ce`)*

SVG: resvg/usvg; no PixbufLoader; markdown uses `texture_from_media_bytes`.

### S4 *(done `7c37cbf`)*

| Field | Value |
|-------|--------|
| **Current state** | `pdf.rs` is poppler-glib `extern "C"`. meson `dependency('poppler-glib')`. debian `libpoppler-glib8t64`. Raster/SVG already crates. |
| **Issue** | PDF is still C FFI. |
| **Fix** | Rewrite `first_page_texture` with `hayro`: `Pdf::new`, first page, `render` with scale from `pdf_page_pixel_size` / `RenderSettings`. `InterpreterSettings::default()`. Fail closed. `MemoryTexture` `R8g8b8a8`. No `extern "C"`, no poppler, no cairo page render. Delete meson poppler line and debian Depends. T8–T10 L4. Minimal PDF fixture if hayro accepts a tiny generated file; else oracle + fail-closed garbage bytes. |
| **Allow** | `src/preview/{paint.rs,pdf.rs,mod.rs,media.rs comments,tests}`, meson.build, packaging/debian/control, CLI-GUIDE, SECURITY, CHANGELOG, catalogs |
| **Deny** | WebKit; workboard; full rewrites of editor/preview_host |
| **Exit** | T8–T10; fmt; kit clippy; `cargo test --all-targets`; `cargo audit`. Do not edit `docs/WORKBOARD.md`. |

---

## 8. Verification

| Phase | Gates |
|-------|--------|
| **S0** | Author checklist; annex index |
| **S1–S4** | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 9. Docs and CHANGELOG

| Phase | L4 |
|-------|-----|
| **S0** | — |
| **S1** | CHANGELOG rust-version / crates declared |
| **S2** | preview/worktree README if decoder described |
| **S3** | same |
| **S4** | CLI-GUIDE, SECURITY (untrusted content + Libraries), CHANGELOG, meson/debian, catalogs |

---

## 10. Risks

| Risk | Mitigation |
|------|------------|
| hayro incomplete vs poppler | Fail closed; first page only; SECURITY says crate rasterizer not poppler |
| Channel order wrong (RGBA vs BGRA) | Unit test round-trip a tiny PNG; document MemoryFormat |
| resvg font/network | No `resources_dir`; `svg_external_denied` first |
| rust-version 1.92 vs Debian rustc 1.85 | Vendor `.deb` already ships a binary; note in CHANGELOG |
| crate size / audit | `cargo audit` in every phase; jpeg/png/bmp features only on `image` |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.4 | Archive: S4 done `7c37cbf`; program complete (2026-09-20) |
| 1.0.3 | S3 done; S4 brief filled (hayro PDF; drop poppler) (2026-09-20) |
| 1.0.2 | S2 done; S3 brief filled (resvg SVG) (2026-09-20) |
| 1.0.1 | S1 done; S2 brief filled (image raster) (2026-09-20) |
| 1.0.0 | Register S0: image / resvg / hayro replace poppler (2026-09-20) |
