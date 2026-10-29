---
title: "P01 keyword search"
description: "Procedure and checklist for P01 of afs-fcn: core keyword search under the advanced-file-search carve-out."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P02-funnel.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P01 keyword search

Procedure and checklist for P01 of afs-fcn: core keyword search under the advanced-file-search carve-out.

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P02](P02-funnel.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 1. Space-separated keywords; each keyword automatically matches anything that starts with it. Ranking tiers: exact word highest; match inside content next; keywords anywhere lowest. Cascading adjacency: adjacent keywords tier one; gap tier two; not near tier three. Match frequency raises rank.

Implementation lives in `src/scripts/advanced-file-search/` with its own compile path. Main build and CLI consume it as a path module or path dependency.

## Dependencies

None. First phase in the 13-layer order.

## Approved crates

- Walk may use `ignore`.
- No layout, front-matter, or watcher crates in this phase.
- Search scoring is hand-coded in the carve-out (not a third-party ranker).

## Extension points (do not adopt)

- OD-03 BM25 base
- OD-04 filename/path tier
- OD-11 minimum prefix length

## Procedure

1. Create `src/scripts/advanced-file-search/` as an isolated compile unit; wire a path dependency or path module from the main build skeleton (and stub the CLI consumer if the CLI binary already exists; otherwise document the future wire-up).
2. Implement tokenization of the query into space-separated keywords.
3. Implement prefix matching per keyword as settled.
4. Implement ranking tiers (exact word, inside content, anywhere) and cascading adjacency.
5. Accumulate match frequency and use it within the ranking rules.
6. Expose a library API the funnel (P02) can call for quick-pass counts.
7. Read caps/weights only from the shared config owner when a key exists; do not invent BM25 or filename tiers.
8. Record open points (tie-break, Unicode word boundaries) without resolving OD-* items.

## Checklist — declared checks

- [ ] `src/scripts/advanced-file-search/` exists and is not placed among ordinary crates
- [ ] Main build can reference the search unit (path module or path dependency)
- [ ] Multi-keyword query applies prefix matching per keyword
- [ ] Tier order matches the concept (exact > inside content > anywhere)
- [ ] Adjacency tiers match the concept (adjacent / gap / not near)
- [ ] Higher match frequency ranks higher within the settled rules
- [ ] No `serde_yaml`, no layout crate, no adopted OD-03/04/11 behavior
- [ ] Phase notes list open points instead of inventing scope
