---
title: "core-host-v1 fidelity audit"
description: "Check of p3–p11 against the core-host architecture pack. The phase lines were corrected where they were only partial. No source moves."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ./README.md
  - ./splits.md
  - ../../WORKBOARD.md
  - ../../research/core-host-architecture/README.md
  - ../../research/core-host-architecture/layers.md
  - ../../research/core-host-architecture/structure.md
last_updated: "2026-10-24"
---

# core-host-v1 fidelity audit

Check of `p3`–`p11` against the core-host architecture pack. The phase lines were corrected where they were only partial. No source moves.

**Related:** [annex](./README.md) · [splits](./splits.md) · [WORKBOARD](../../WORKBOARD.md) · [architecture pack](../../research/core-host-architecture/README.md) · [layers](../../research/core-host-architecture/layers.md) · [structure](../../research/core-host-architecture/structure.md)

Three read-only passes compared the board and this annex to `docs/research/core-host-architecture/`.

## What already matched

Core versus host versus payload matches the pack for the clusters this annex separates. `p4-markdown` targets `src/host/linux/common/markdown/`. `deb13` stays the one payload. No empty Windows or macOS host. Rust leaves stay snake_case. Density stays a report. Nautilus stays a separate package. `TokenStore` stays core. Jobs are not called core while they use glib. The soft `src/*/README.md` cite stays a later template, not one of these phases.

## Corrections applied

| Phase | Was partial because | Now |
|-------|---------------------|-----|
| `p3-fence` | Fence omitted SourceView | Fence includes SourceView |
| `p4-markdown` | Implied a markdown split | No markdown leaf is a split. GTK leaves move whole |
| `p5-github` | Whole mixed leaves looked like host moves | Adapters split out. Device-flow and `TokenStore` stay core |
| `p7-worktree` | "GTK-free" was treated as "host-free" | Host-free leaves promote. OS probes split to host `fs/` |
| `p8-library-jobs` | Glib runner had no stated home | Runner stays Linux host until a host-free runner exists |
| `p9-app-shell` | Large window files looked like whole moves | Split on job. `files_tree.rs` is the exception that moves whole |
| `p10-host-rest` | Tools and spell had no path | Tools use `host/linux/common/tools/`. Spell splits checker from Enchant and text tags |
| `p11-payload` | Channel path was unnamed | `packaging/linux/debian/deb13/`. Host code stays `linux/common` |

`p6-preview` already matched. Jail rules stay core. `UriLauncher` stays host. The audit added three more preview splits (`pdf.rs`, `paint.rs`, `previewers/svg.rs`) because those files mix a pure raster job with a GDK texture job.

## Still later, not a phase rewrite

- Segment `README.md` Files tables must be updated in the same change set as any future move. That is the existing directory-index rule, not a new phase.
- `src/host/linux/debian/` is created only for a real compile delta.
- SECURITY and CI rows change only when `p11-payload` ships, and they stay on the channel owner. This audit does not invent a new certify path.
- `src/build/` procedure scripts stay payload with certify. Dev launchers are not a host UI.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Fidelity audit of `p3`–`p11`. Doc corrections only (2026-10-24) |
