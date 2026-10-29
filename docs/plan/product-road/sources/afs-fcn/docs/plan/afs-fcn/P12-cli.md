---
title: "P12 cli"
description: "Procedure and checklist for P12 of afs-fcn: the command-line interface as a thin consumer of the shared search engine."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P11-trail.md
  - P13-edge-cases.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P12 cli

Procedure and checklist for P12 of afs-fcn: the command-line interface as a thin consumer of the shared search engine.

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P11](P11-trail.md) · [P13](P13-edge-cases.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 12. Dual interface: app and CLI share one search engine. CLI returns parsed markdown for AI agents. CLI is a thin consumer.

## Dependencies

Engine from `src/scripts/advanced-file-search/` and render pieces from P05/P11. Does not depend on the GTK host. Does not require the fluid-context-navigation layout unit.

## Approved crates

- Engine crates/units only as already approved
- CLI argument-parser choice is an open point (not in the agreed core list)

## Extension points

- OD-02 early format lock / versioned schema
- OD-08 text markers in CLI output

## Procedure

1. Wire the CLI binary to the search carve-out (path dependency or path module) — same engine as the app.
2. Render results with the markdown card (and trail) renderers; no GTK types.
3. Keep output standard Markdown, text only.
4. Do not own ranking or graph construction in the CLI crate.
5. Document invocation surface (flags, exit behavior) when chosen; specifics beyond the concept are open points.

## Checklist — declared checks

- [ ] CLI depends on the shared search unit, not on the GTK host
- [ ] CLI does not depend on `src/scripts/fluid-context-navigation/` for markdown output
- [ ] Output is parsed/standard markdown suitable for agents
- [ ] Ranking/graph logic not duplicated in the CLI
