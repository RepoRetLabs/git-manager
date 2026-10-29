---
title: "AFS & FCN workboard"
description: "Program workboard for Advanced File Search & Fluid Context Navigation (afs-fcn) in GitManager."
version: "0.1.0"
status: draft
doc_type: other
related:
  - docs/plan/afs-fcn/README.md
  - docs/plan/afs-fcn/ARCHITECTURE.md
  - docs/plan/afs-fcn/DECISIONS.md
last_updated: "2026-10-28"
---

# AFS & FCN workboard

Program workboard for Advanced File Search & Fluid Context Navigation (afs-fcn) in GitManager.

**Updated:** 2026-10-28
**Primary program:** afs-fcn
**Optional annex:** [docs/plan/afs-fcn/](docs/plan/afs-fcn/README.md)

| Status | Meaning |
|--------|---------|
| `open` | Not started |
| `active` | Current phase (prefer exactly one) |
| `blocked` | Waiting on a decision |
| `done` | Finished |
| `cancelled` | Dropped |
| `deferred` | Parked |

## Active program

| Field | Value |
|-------|--------|
| **Goal** | Implement Advanced File Search & Fluid Context Navigation for the GitManager Rust/GTK desktop app, following the settled concept and its 13-layer order. |
| **Base** | Concept package and combined review under `inputs/`. Docs-only plan package; no code in this package. |
| **Smoke / gates** | Plan docs validate (front matter, one H1, lead check, relative links, name grep). Implementation gates are named per phase draft. |

### Decisions

| Rule | Owner |
|------|--------|
| Front matter crate: `saphyr` or `yaml-rust2` (final pick open); `serde_yaml` is deprecated and not allowed; front matter stays behind its own module or crate boundary | review; owner approved 2026-10-28, 7:10 PM PT |
| Graph layout: hand-written tree layout; no layout crate; the 12-branch cap keeps it small | review; owner approved 2026-10-28, 7:10 PM PT |
| File watching: `notify` or GIO, behind a swappable trait | review; owner approved 2026-10-28, 7:10 PM PT |
| Hand-coded from-scratch techniques live under `src/scripts/<technique>/`, not with the crates, so the code stays reusable; main build and CLI consume them as path modules or path dependencies | owner approved binding architecture condition |
| Plan on the settled concept and 13-layer order; adopt none of the 11 open decisions except as extension points | owner |

### Phases

| ID | Work | File | Draft | Status | Notes |
|----|------|------|-------|--------|-------|
| P01 | Core keyword search: keywords, prefix matching, ranking tiers, match frequency | `src/scripts/advanced-file-search/` | [P01-keyword-search](docs/plan/afs-fcn/P01-keyword-search.md) | `open` | Layer 1 |
| P02 | Coarse-to-fine funnel: quick pass, parse phase, two-score re-ranking, 12-result cap | `src/scripts/advanced-file-search/` | [P02-funnel](docs/plan/afs-fcn/P02-funnel.md) | `open` | Layer 2; OD-06 is an extension point only |
| P03 | Metadata for non-markdown files: shebang, imports, magic bytes, printable strings | search-meta boundary (path open) | [P03-metadata](docs/plan/afs-fcn/P03-metadata.md) | `open` | Layer 3 |
| P04 | YAML front matter behind its own boundary (`saphyr` or `yaml-rust2`) | front-matter boundary (path open) | [P04-front-matter](docs/plan/afs-fcn/P04-front-matter.md) | `open` | Layer 4 |
| P05 | Markdown result cards: size, line count, match counts, relevant code blocks | search-render / cards (path open) | [P05-result-cards](docs/plan/afs-fcn/P05-result-cards.md) | `open` | Layer 5; OD-02 is an extension point only |
| P06 | Graph construction: nodes, labeled connections, loop detection, broken-link nubs, heavy-ref caps | doc-graph (path open) | [P06-graph](docs/plan/afs-fcn/P06-graph.md) | `open` | Layer 6 |
| P07 | Graph walk: high-frequency start, connections, PageRank blend, documentation hubs, connection counts | doc-graph (path open) | [P07-walk](docs/plan/afs-fcn/P07-walk.md) | `open` | Layer 7; OD-05 is an extension point only |
| P08 | Visual layer: root-to-leaf layout, nubs, hover, animation, A–Z branches sized by count, 12-branch expand | `src/scripts/fluid-context-navigation/` | [P08-visual](docs/plan/afs-fcn/P08-visual.md) | `open` | Layer 8; OD-09, OD-10 extension points |
| P09 | Context retention: pinned search header, second preview pane | GTK host (path open) | [P09-context](docs/plan/afs-fcn/P09-context.md) | `open` | Layer 9 |
| P10 | Color highlighting of matched keywords | GTK host + CLI render (path open) | [P10-highlight](docs/plan/afs-fcn/P10-highlight.md) | `open` | Layer 10 |
| P11 | Copyable trail with compact option for long chains | search-render / trail (path open) | [P11-trail](docs/plan/afs-fcn/P11-trail.md) | `open` | Layer 11; OD-07, OD-08 extension points |
| P12 | Command-line interface for AI agents (thin consumer of the shared engine) | CLI binary (path open) | [P12-cli](docs/plan/afs-fcn/P12-cli.md) | `open` | Layer 12 |
| P13 | Edge cases: streaming, minified lines, out-of-repo symlinks, mid-scan changes (watcher trait) | edge hooks + watcher trait (path open) | [P13-edge-cases](docs/plan/afs-fcn/P13-edge-cases.md) | `open` | Layer 13 |

The File cell is the product file or boundary. The Draft cell is the phase document. Notes do not repeat either path.

### Open decisions

The eleven items under Decisions for the owner in the combined review are **not** adopted. Each is listed in [DECISIONS.md](docs/plan/afs-fcn/DECISIONS.md) as OD-01 through OD-11. Phases must not depend on them except as named extension points.

| ID | Decision (short) | Affects |
|----|------------------|---------|
| OD-01 | Two-program split (afs-search / fcn-nav) | All phase grouping; board structure |
| OD-02 | Lock card and trail format in step 5 | P05, P11, P12 |
| OD-03 | BM25 instead of raw match counts | P01, P02 |
| OD-04 | Filename/path as top ranking tier | P01 |
| OD-05 | Merged personalized PageRank for hubs and walk | P07 |
| OD-06 | Re-rank top 50–100 then cap to 12 | P02 |
| OD-07 | Secret redaction; binary strings opt-in | P03, P05, P11 |
| OD-08 | Text markers (BROKEN, LOOP) instead of emoji only | P05, P06, P11, P12 |
| OD-09 | Outline view plus keyboard navigation | P08, P09 |
| OD-10 | First 12 by value then A–Z; expanded batches as A–Z groups | P08 |
| OD-11 | Minimum prefix length 2–3; shorter as exact | P01 |

### Progress log (newest first, max ~15 lines)

- 2026-10-28, ~7:10 PM PT — Owner approved the three crate resolutions and the `src/scripts/` carve-out condition. Docs-only plan package drafted. Phases P01–P13 `open`. Eleven open decisions recorded; none adopted.

## Deferred

| ID | Note |
|----|------|
| — | — |

## Not on this board

| Concern | Where |
|---------|--------|
| Settled concept | [inputs/afs-fcn-concept-package.zip](inputs/afs-fcn-concept-package.zip) |
| Combined review | [inputs/afs-fcn-review.zip](inputs/afs-fcn-review.zip) |
| Architecture carve-outs | [docs/plan/afs-fcn/ARCHITECTURE.md](docs/plan/afs-fcn/ARCHITECTURE.md) |
| Decisions log | [docs/plan/afs-fcn/DECISIONS.md](docs/plan/afs-fcn/DECISIONS.md) |
