---
title: "repo-icons-v1 — order of operations"
description: Owns goals, constraints, phased order of operations, verification, and risks for per-repo icons from `.git-mgr/data/icon.svg`.
version: "1.0.4"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./change-icon-help.md
  - ../../WORKBOARD.md
  - ../../../SECURITY.md
  - ../../../kit/rules/workboard.md
  - ../../project_build/git-mgr-dir.md
  - ../../concept/PLAN-CONCEPT.md
last_updated: "2026-10-04"
---

# repo-icons-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Layout:** [git-mgr-dir.md](../../project_build/git-mgr-dir.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — icon SVG is untrusted data on the existing preview decode path (no silent network).

---

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Constraint map](#2-constraint-map)
3. [Master order of operations](#3-master-order-of-operations)
4. [Verification](#4-verification)
5. [Docs and CHANGELOG on ship](#5-docs-and-changelog-on-ship)
6. [Risks and rollback](#6-risks-and-rollback)
7. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Fixed path `{workdir}/.git-mgr/data/icon.svg` is the only cloned-repo icon source in this program. |
| G2 | When that file is present and valid, it replaces the default themed icon on the Ctrl+O library row prefix (`library_prefix_icon` / `paint_library_session`) and the catalog logo (`paint_github_catalog_local` / `paint_github_catalog_preview`). |
| G3 | Conflict Local / Pull side marks stay `APP_ICON_SYMBOLIC` and `github-symbolic`. Custom icons do not replace them. |
| G4 | Decode through the existing resvg path (`svg_external_denied`, small byte cap on the order of about.json’s 64 KiB, fixed raster size). Invalid or oversize files fall back to the themed icon. |
| G5 | Cache by absolute path plus mtime. Refresh when library / catalog paints and when the open worktree icon mtime changes. |
| G6 | Ship **B** first: **Change icon** opens the how-to in the right preview pane (preview only), including a fenced AI prompt. Optional **Choose SVG…** (A) that writes only into `.git-mgr/data/` comes after. |
| G7 | Uncloned GitHub icons from `.git-mgr/data` stay deferred until Phase 4. |

### Non-goals (must not)

| Item | Why |
|------|-----|
| Uncloned / cloud-only icon install | Phase 4 undefined |
| Repo-root or `.github/icon.svg` | Pollutes Files; not app convention |
| Help essay under `data/` or `.git-mgr/data/` | `data/` is installables; `.git-mgr/data/` is app state |
| librsvg / `gdk_pixbuf_new_from_file` / `Picture::for_filename` | Preview already uses resvg |
| Replacing conflict pane side marks | Those name Local vs Pull, not the repo |
| Editing `docs/research/git-manager-feature-enhancement-list.md` | Out of scope for this program |
| Silent GitHub HTTP for icons | SECURITY |
| L4 CLI-GUIDE / CHANGELOG edits in S0 | Plan-only scaffolding; ship with product phases |

### Invariants (hard)

```text
icon path == mgr_root(workdir)/data/icon.svg
decode == preview paint path (resvg) + svg_external_denied
byte cap ~= LOCAL_ABOUT_MAX_BYTES (64 KiB), not IMAGE_BYTES_MAX
conflict Local/Pull marks never use custom icon
cloned worktrees only in this program
Change-icon help is embedded (include_str!), not a data/ or .git-mgr help file
Do not start a product phase until it is active on the workboard
```

---

## 2. Constraint map

| Fact | Implication |
|------|-------------|
| `.git-mgr/data/` already owns about.json | Add `icon.svg` on the same continuity map |
| Library prefix Image already flips busy/done | Custom paint must coexist with `paint_library_session` session chrome |
| Catalog logo is a 64px Image | Same loader; different pixel size |
| Preview SVG decode is shared | Reuse `paint::` helpers; do not add a second SVG stack |
| SECURITY Untrusted content already covers SVG via resvg | No new trust class; on ship, optionally name `icon.svg` in that row |
| `data/` is desktop installables only | Do not put the how-to essay there |

**Shipped Change-icon help (pin):** At S2, embed the how-to from a source file with `include_str!` — preferred path `src/app/help/repository_icon.md` (new directory + [files.md](../../../kit/rules/files.md) index in that same change set). Until then the draft text lives only in [change-icon-help.md](./change-icon-help.md).

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Docs / board | `docs/WORKBOARD.md`, `docs/plan/repo-icons-v1/`, `docs/plan/README.md`, `docs/README.md` |
| Continuity | `docs/project_build/git-mgr-dir.md` |
| Load | `src/worktree/data.rs` |
| Paint | `src/app/window/library_picker.rs`, related window tests |
| Decode | `src/preview/paint.rs`, `src/preview/media.rs` (caps / deny only as needed) |
| Help embed (S2) | `src/app/help/repository_icon.md`; `src/app/help/README.md`; `src/app/README.md` |
| L4 on ship | CLI-GUIDE, CHANGELOG, SECURITY if naming icon.svg |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | Board, annex, `git-mgr-dir.md`, plan/docs indexes | Product Rust; `data/help/`; module README rewrites; L4 behavior claims |
| **S1** | `data.rs`, library/catalog paint, preview caps as needed, catalogs, L4 on ship | Conflict mark rewires; uncloned icon path; new SVG crates; help embed (S2) |
| **S2** | **Change icon** chrome; `src/app/help/repository_icon.md`; `src/app/help/README.md`; `src/app/README.md`; L4 | Writing the help into the worktree; picker install (S3) |
| **S3** | Jailed SVG chooser → `.git-mgr/data/icon.svg` only | Writes outside `.git-mgr/data/`; non-SVG |

---

## 3. Master order of operations

```text
S0  Scaffolding: annex, board, continuity row, draft help in annex. No product Rust.
        │
        ▼
S1  Load + paint for cloned repos (data.rs + library / catalog Images)
        │
        ▼
S2  Change icon (B): button opens embedded how-to in preview
        │
        ▼
S3  Optional Choose SVG… (A): jailed picker → write icon.svg
        │
        ▼
Done  Archive annex
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Docs scaffolding | Continuity + board before code | Board links annex; `icon.svg` on git-mgr-dir map; draft help in annex |
| **S1** | Load + paint | Visible value without UI chrome | Done. Valid icon paints library + catalog; conflict marks unchanged |
| **S2** | Change icon (B) | Needs paint path first | Done. Preview-only how-to from embedded source |
| **S3** | Choose SVG (A) | Optional after B | Installs only into `.git-mgr/data/icon.svg` |

### Active phase brief

S2 is done. Fill **only** the phase that is `active` on the board.

### S1

Shipped. Valid `icon.svg` paints the library prefix and the catalog logo. Conflict marks stay themed.

### S2

Shipped. **Change icon** opens [repository_icon.md](../../../src/app/help/repository_icon.md) in the Files preview. It does not write a file.

### S3

| Field | Value |
|-------|--------|
| **Current state** | Help is embedded and preview-only. No file chooser |
| **Issue** | Installing `icon.svg` is still a manual write |
| **Fix** | Optional **Choose SVG…** file chooser; write only to `.git-mgr/data/icon.svg` |
| **Allow** | Jailed SVG chooser into that path; L4 |
| **Deny** | Writes outside `.git-mgr/data/`; non-SVG; conflict mark rewires |
| **Exit** | Installs only into `.git-mgr/data/icon.svg` |

### Later phases (outline only)

| Phase | Outline |
|-------|---------|
| **S2** | **Change icon** opens embedded how-to (`include_str!` from `src/app/help/repository_icon.md`) preview-only; promote [change-icon-help.md](./change-icon-help.md) into that source file; update `src/app/README.md` and `src/app/help/README.md` in the same change set |
| **S3** | Optional **Choose SVG…** file chooser; write only to `.git-mgr/data/icon.svg` |

---

## 4. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| **S0** | Author checklist; relative links; annex directory index |
| **S1–S3** | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit --no-fetch` |

Python Nautilus gates only if that surface is touched (it is not).

QA contracts (product phases): themed fallback on missing/invalid/oversize; `svg_external_denied`; library + catalog paint; conflict marks untouched; cache path+mtime; S2 preview-only help; S3 writes only under `.git-mgr/data/`.

---

## 5. Docs and CHANGELOG on ship

| Phase | L4 / continuity owners |
|-------|------------------------|
| **S0** | `git-mgr-dir.md` only (no CLI-GUIDE / CHANGELOG / SECURITY edits) |
| **S1** | CLI-GUIDE · CHANGELOG when paint ships; optionally name `icon.svg` in SECURITY Untrusted content (same resvg class) |
| **S2** | CLI-GUIDE · CHANGELOG for **Change icon**; `src/app/help/` directory index + `src/app/README.md` row in the same change set |
| **S3** | CLI-GUIDE · CHANGELOG for **Choose SVG…** if shipped |

Do not treat this annex as the product contract.

---

## 6. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Huge or hostile SVG | Cap ~64 KiB; `svg_external_denied`; themed fallback |
| Busy/done session chrome fights custom icon | Keep session CSS; only swap paintable when idle path allows |
| Help opens as editable Files buffer | Preview-only; embedded bytes, not a worktree path |
| Trust confusion | SECURITY already covers SVG; cite `icon.svg` on ship if operators need the path named |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.4 | S2 shipped: **Change icon** opens the embedded how-to in the Files preview. S3 is next (2026-10-04) |
| 1.0.3 | S1 shipped: load and paint cloned-repo `icon.svg`. S2 is next (2026-10-04) |
| 1.0.2 | Contents list; S2 Allow names `src/app/README.md` (2026-10-04) |
| 1.0.1 | Kit alignment: TEMPLATE 1–6; help draft in annex; embed pin for S2; drop `data/help/` (2026-10-04) |
| 1.0.0 | Register S0: cloned-repo icons from `.git-mgr/data/icon.svg` (2026-10-04) |
