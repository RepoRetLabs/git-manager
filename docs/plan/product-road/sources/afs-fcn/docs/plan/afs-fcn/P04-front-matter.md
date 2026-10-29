---
title: "P04 front matter"
description: "Procedure and checklist for P04 of afs-fcn: YAML front matter behind its own boundary using saphyr or yaml-rust2."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P03-metadata.md
  - P05-result-cards.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P04 front matter

Procedure and checklist for P04 of afs-fcn: YAML front matter behind its own boundary using saphyr or yaml-rust2.

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P03](P03-metadata.md) · [P05](P05-result-cards.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 4. Markdown files load YAML front matter; stays fast across hundreds of docs. Own module or crate boundary. Allowed: `saphyr` or `yaml-rust2`. Forbidden: `serde_yaml`.

## Dependencies

Markdown inputs; consumed by P05 cards and by graph/hubs later.

## Approved crates

- `saphyr` **or** `yaml-rust2` (final pick open)
- Not allowed: `serde_yaml`

## Procedure

1. Create the front-matter boundary (module or crate; path open).
2. Pick either `saphyr` or `yaml-rust2` at implementation time; record the pick in the decisions log when chosen.
3. Parse YAML front matter only through this boundary.
4. Keep behavior suitable for hundreds of docs (no unnecessary full-repo blocking design).
5. Optionally apply size and alias-depth caps called out by review; exact numbers are an open point.
6. On parse failure, skip with a visible marker rather than crashing (review guidance); marker style subject to OD-08.

## Checklist — declared checks

- [ ] Front matter accessible only through its boundary
- [ ] Dependency is `saphyr` or `yaml-rust2`, never `serde_yaml`
- [ ] Markdown docs yield front matter for card rendering
- [ ] Failure path does not crash the scan
