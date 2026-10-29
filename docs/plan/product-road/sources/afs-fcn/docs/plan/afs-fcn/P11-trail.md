---
title: "P11 trail"
description: "Procedure and checklist for P11 of afs-fcn: the copyable navigation trail with a compact option for long chains."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P10-highlight.md
  - P12-cli.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P11 trail

Procedure and checklist for P11 of afs-fcn: the copyable navigation trail with a compact option for long chains.

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P10](P10-highlight.md) · [P12](P12-cli.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 11. Copy the trail from the markdown through connection count and context navigation; paste to an AI or agent. Compact option for long chains.

## Dependencies

P05–P08.

## Approved crates

- None mandated; GUI clipboard uses the host stack when copying from the app. CLI prints trail text (does not require clipboard).

## Extension points

- OD-02 versioned trail schema
- OD-07 secret redaction on copy
- OD-08 text markers in trail

## Procedure

1. Build an ordered trail from the active navigation path (markdown/context connections and counts as settled).
2. Offer a compact form that shortens long chains.
3. App copy is user-initiated only.
4. CLI can emit the same trail text shape when requested (exact flags open).
5. Do not add redaction or forced text markers unless OD-07/OD-08 are adopted.

## Checklist — declared checks

- [ ] Trail can be produced from the current navigation context
- [ ] Compact option shortens long chains
- [ ] App copy is explicit/user-initiated
- [ ] OD-02/07/08 extras absent unless adopted
