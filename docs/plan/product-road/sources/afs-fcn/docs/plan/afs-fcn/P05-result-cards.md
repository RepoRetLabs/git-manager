---
title: "P05 result cards"
description: "Procedure and checklist for P05 of afs-fcn: markdown result cards with size, line count, matches, and code blocks."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P04-front-matter.md
  - P06-graph.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P05 result cards

Procedure and checklist for P05 of afs-fcn: markdown result cards with size, line count, matches, and code blocks.

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P04](P04-front-matter.md) · [P06](P06-graph.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 5. Results as markdown cards showing front matter, file size, line count, keywords matched and how often, and code blocks with relevant functions and parameters. Text only: standard Markdown; no custom icons; no embedded base64 images; plain link or emoji enough as a marker.

## Dependencies

P01–P04.

## Approved crates

- `pulldown-cmark` as needed

## Extension points

- OD-02 lock card/trail format in this step
- OD-07 secrets redaction
- OD-08 text markers

## Procedure

1. Define a card renderer that emits standard Markdown with the named fields.
2. Include front matter, size, line count, match list/frequency, and relevant code blocks.
3. Keep markers within the concept rule (link or emoji) unless OD-08 is adopted.
4. Prefer stable field order across runs (review agreement); full versioned schema waits on OD-02.
5. Ensure the same renderer can feed the CLI later (P12) without GTK types in the engine.

## Checklist — declared checks

- [ ] Cards include front matter, size, line count, match info, and code blocks
- [ ] Output is standard Markdown without custom icons or base64 images
- [ ] Renderer has no GTK dependency
- [ ] OD-02/07/08 behaviors absent unless adopted
