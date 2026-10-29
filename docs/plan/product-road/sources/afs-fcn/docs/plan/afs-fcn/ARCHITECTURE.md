---
title: "AFS & FCN architecture notes"
description: "Architecture notes for AFS & FCN: src/scripts carve-outs, crate boundaries, and config ownership for caps and weights."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - DECISIONS.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# AFS & FCN architecture notes

Architecture notes for AFS & FCN: src/scripts carve-outs, crate boundaries, and config ownership for caps and weights.

## Binding condition: `src/scripts/` carve-outs

Anything hand-coded from scratch gets its own carve-out, isolated as part of the src build under `src/scripts/`, each in its own uniquely named subfolder named for the technique. It is **not** placed with the crates, so the code stays reusable. This covers the hand-written tree layout and the search technique (the search has its own compile path).

### Adopted carve-outs

| Folder | Technique | Contents | Consumption |
|--------|-----------|----------|-------------|
| `src/scripts/advanced-file-search/` | Advanced file search (keyword search, prefix matching, ranking tiers, frequency, funnel scoring as implemented from scratch) | Hand-coded search and funnel scoring logic named by concept layers 1–2; its **own compile path** (separate compile unit from ordinary crates) | Wired from the main GitManager build and from the CLI as a path module or path dependency. The engine API the GTK host and CLI call lives behind this unit; hosts do not reimplement ranking. |
| `src/scripts/fluid-context-navigation/` | Fluid context navigation tree-branch / tidy-tree layout | Hand-written left-to-right tree layout used by the visual layer (layer 8); no layout crate | Wired from the main build (graph visual) as a path module or path dependency. The CLI does not require the layout unit for markdown output; only the host visual layer does. |

### Search compile path

The search carve-out is compiled on its own path (a dedicated compile unit under `src/scripts/advanced-file-search/`), then linked into:

1. **Main build** — the GTK app depends on the search unit for in-app query, funnel, and ranking.
2. **CLI** — the command-line binary depends on the same search unit so both share one engine.

Exact Cargo wiring (path dependency vs `[lib]` path module vs workspace member named under `scripts`) is an **open point**; the binding condition requires isolation under `src/scripts/` and reuse by both consumers, not a specific Cargo.toml shape.

### Carve-out candidates (not adopted — need confirmation)

Flagged from the concept and review where from-scratch work was mentioned, but **not** approved as carve-outs yet:

| Candidate folder | Why flagged | Status |
|------------------|-------------|--------|
| `src/scripts/printable-strings/` (name tentative) | Review notes a short hand-rolled printable-strings scan for binaries | Needs confirmation |
| `src/scripts/` entry for a hand-split `---` front-matter fence (name tentative) | Review allows splitting the fence by hand before `saphyr` / `yaml-rust2` | Needs confirmation; may stay inside the front-matter boundary instead |
| Personalized PageRank power-iteration helper | Only relevant if OD-05 is adopted | Needs confirmation; not in scope unless OD-05 lands |

## Crate and module boundaries

### Front-matter boundary

YAML front matter stays behind its **own** module or crate boundary. Allowed parsers: `saphyr` or `yaml-rust2` (final pick open). `serde_yaml` is not allowed. Callers request front matter through this boundary only.

Exact package name and path under `src/` (outside `scripts/`) are an **open point**.

### Watcher trait

File watching for mid-scan changes uses `notify` **or** GIO, behind a **swappable trait**. Core search stays free of a hard dependency on one watcher implementation. Shipping the watcher belongs with edge-case hardening (layer 13 / P13).

Exact trait name and module path are an **open point**.

### Other agreed library boundaries

From review agreements (not the three resolution items, but shared direction):

| Concern | Boundary direction |
|---------|-------------------|
| Tree walk | `ignore` (gitignore-aware walk) |
| Markdown links and card parse | `pulldown-cmark` |
| Graph model | `petgraph` |
| Git scope | `gix` |
| Optional lasting index | `tantivy` only if needed later |

Noun-style folders such as `search/`, `doc-graph/`, and `result-card/` were suggested in review for ordinary (non-carve-out) source. Whether GitManager adopts those exact names is an **open point**. Hand-coded techniques still must not live beside ordinary crates; they stay under `src/scripts/`.

### Dual consumers

```
src/scripts/advanced-file-search/  ──►  engine API  ──►  GTK host
                                         │
                                         └──►  CLI (markdown consumer)

src/scripts/fluid-context-navigation/ ──►  GTK visual layer only
```

The GTK host and the CLI both depend on the engine; they do not depend on each other.

## Config for caps and weights

Settled values from the concept:

- Visible search results capped at **12** (adjustable later).
- Visible branches per node capped at **12** (adjustable later).
- Structural-match weights and multipliers are tunable (trial and error on real repos).
- Documentation hubs pass link weight to referenced files.

Review agreement: keep caps and weights in **one config owner**, not hard-coded or repeated across layers.

**Open points** (concept and review do not settle these):

- File path and format of that config owner (review mentioned serde + toml as a structure option; not an approved position in the resolution log).
- Key names for the two caps and each weight.
- Whether runtime UI exposes tuning in v1 or config-file only.

Until those are decided, phase drafts refer to “the shared config owner” and must not scatter literal duplicate caps in multiple modules without reading that owner.

## What this document does not invent

- Mapping onto existing GitManager file paths beyond the `src/scripts/` rule.
- Adopting BM25, filename tiers, outline view, or other OD-* items.
- Choosing `saphyr` over `yaml-rust2` or `notify` over GIO.
