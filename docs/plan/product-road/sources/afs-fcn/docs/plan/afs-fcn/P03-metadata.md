---
title: "P03 metadata"
description: "Procedure and checklist for P03 of afs-fcn: metadata for non-markdown files (shebang, imports, magic bytes, printable strings)."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P02-funnel.md
  - P04-front-matter.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P03 metadata

Procedure and checklist for P03 of afs-fcn: metadata for non-markdown files (shebang, imports, magic bytes, printable strings).

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P02](P02-funnel.md) · [P04](P04-front-matter.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 3. Scripts load shebang line, imports, and function names. Binary files load magic bytes and printable strings.

## Dependencies

Feeds P02 structural parse. Does not require P04 (markdown front matter).

## Approved crates

- None mandated beyond program agreements for this layer.
- Single-position crate suggestions (infer, tree-sitter, etc.) are **not** adopted in this plan; choose only after an open point is closed.

## Extension points

- OD-07: secrets redaction; printable strings opt-in

## Procedure

1. Define a metadata boundary for non-markdown files (exact path open).
2. Extract shebang, imports, and function names for scripts as named by the concept.
3. Detect magic bytes for binaries.
4. Extract printable strings for binaries; do not add opt-in gating unless OD-07 is adopted.
5. Expose metadata to the funnel's structural bonus path.
6. If printable strings are implemented from scratch, flag a carve-out candidate under `src/scripts/` for confirmation rather than placing it with crates.

## Checklist — declared checks

- [ ] Script metadata includes shebang, imports, and function names
- [ ] Binary metadata includes magic bytes and printable strings
- [ ] Funnel can read structural fields for re-ranking
- [ ] No OD-07 redaction/opt-in unless adopted
- [ ] Any from-scratch helper is listed as a carve-out candidate, not silently mixed into crates
