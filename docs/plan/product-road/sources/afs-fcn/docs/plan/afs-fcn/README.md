---
title: "AFS & FCN implementation plan"
description: "Implementation plan for Advanced File Search & Fluid Context Navigation, phased by the settled 13-layer order."
version: "0.1.0"
status: draft
doc_type: other
related:
  - ARCHITECTURE.md
  - DECISIONS.md
  - ../../../WORKBOARD.md
  - P01-keyword-search.md
  - P13-edge-cases.md
last_updated: "2026-10-28"
---

# AFS & FCN implementation plan

Implementation plan for Advanced File Search & Fluid Context Navigation, phased by the settled 13-layer order.

**Live phase status:** [WORKBOARD.md](../../../WORKBOARD.md). This folder holds working text only; statuses live on the board.

**Program id:** `afs-fcn`
**Product:** GitManager (Rust/GTK desktop app)
**Inputs:** [concept package](../../../inputs/afs-fcn-concept-package.zip), [combined review](../../../inputs/afs-fcn-review.zip)

## Phase mapping

One phase per concept layer. Layers are the numbered steps under Implementation order in the concept collection. No grouping: the concept lists thirteen distinct steps and does not mark any pair as a single unit.

| Phase | Layer | Concept step |
|-------|-------|--------------|
| [P01](P01-keyword-search.md) | 1 | Core keyword search (keywords, prefix matching, ranking tiers, match frequency) |
| [P02](P02-funnel.md) | 2 | Coarse-to-fine funnel (quick pass, parse phase, two-score re-ranking, 12-result cap) |
| [P03](P03-metadata.md) | 3 | Metadata for non-markdown files |
| [P04](P04-front-matter.md) | 4 | YAML front matter |
| [P05](P05-result-cards.md) | 5 | Markdown result cards |
| [P06](P06-graph.md) | 6 | Graph construction |
| [P07](P07-walk.md) | 7 | Graph walk |
| [P08](P08-visual.md) | 8 | Visual layer |
| [P09](P09-context.md) | 9 | Context retention |
| [P10](P10-highlight.md) | 10 | Color highlighting of matched keywords |
| [P11](P11-trail.md) | 11 | Copyable trail |
| [P12](P12-cli.md) | 12 | Command-line interface for AI agents |
| [P13](P13-edge-cases.md) | 13 | Edge cases |

OD-01 (two-program split) would regroup these; it is **not** adopted. See [DECISIONS.md](DECISIONS.md).

## Index

| Path | Function |
|------|----------|
| [ARCHITECTURE.md](ARCHITECTURE.md) | Carve-outs under `src/scripts/`, crate boundaries, config ownership |
| [DECISIONS.md](DECISIONS.md) | Approved positions, resolution log, eleven open decisions |
| [P01-keyword-search.md](P01-keyword-search.md) | Phase draft for layer 1 |
| [P02-funnel.md](P02-funnel.md) | Phase draft for layer 2 |
| [P03-metadata.md](P03-metadata.md) | Phase draft for layer 3 |
| [P04-front-matter.md](P04-front-matter.md) | Phase draft for layer 4 |
| [P05-result-cards.md](P05-result-cards.md) | Phase draft for layer 5 |
| [P06-graph.md](P06-graph.md) | Phase draft for layer 6 |
| [P07-walk.md](P07-walk.md) | Phase draft for layer 7 |
| [P08-visual.md](P08-visual.md) | Phase draft for layer 8 |
| [P09-context.md](P09-context.md) | Phase draft for layer 9 |
| [P10-highlight.md](P10-highlight.md) | Phase draft for layer 10 |
| [P11-trail.md](P11-trail.md) | Phase draft for layer 11 |
| [P12-cli.md](P12-cli.md) | Phase draft for layer 12 |
| [P13-edge-cases.md](P13-edge-cases.md) | Phase draft for layer 13 |

## Shared rules for every phase

### Scope rule

Draft only what the concept and the approved positions name. Anything uncertain is an open point, not invented scope. The eleven open decisions are extension points only; phases do not depend on them.

### Approved crate list (program-wide)

Taken from review agreements and the three approved resolutions. Phases cite the subset they use.

| Area | Allowed | Not allowed / notes |
|------|---------|---------------------|
| Tree walk | `ignore` | — |
| Markdown parse / links / cards | `pulldown-cmark` | — |
| Graph model / walk helpers | `petgraph` | — |
| Git scope | `gix` | — |
| YAML front matter | `saphyr` **or** `yaml-rust2` (final pick open) | `serde_yaml` deprecated — **not allowed** |
| Graph layout | Hand-written tidy-tree under `src/scripts/fluid-context-navigation/` | No layout crate |
| File watching | `notify` **or** GIO, behind a swappable trait | — |
| Persistent index | `tantivy` only if a lasting index proves necessary later | Skip unless latency requires it |
| Caps and weights config | One shared config owner (review agreement); serialization shape is an open point | Do not hard-code caps in multiple layers |

Other crates named only in a single review position are **not** adopted by this plan. They may be reconsidered when an open decision that needs them is resolved.

### Dual interface

The app interface and the command line share one search engine. The CLI returns parsed markdown for agents. The CLI is a thin consumer; the engine does not depend on the GTK host.

### Caps (settled)

Visible search results and visible branches per node are both capped at 12, adjustable later. Weights for structural matches and hubs are tunable.

### Binding architecture condition

Anything hand-coded from scratch is isolated under `src/scripts/<technique>/`. Details: [ARCHITECTURE.md](ARCHITECTURE.md).

## Phase summaries

Each phase below lists scope, dependencies, acceptance criteria, and the approved crates it may use. Procedure steps and checklists live in the phase drafts.

### P01 — Core keyword search (layer 1)

- **Scope:** Space-separated keywords; each keyword automatically matches anything that starts with it. Ranking tiers: exact word highest, match inside content next, keywords anywhere lowest. Cascading adjacency (adjacent / gap / not near). Match frequency raises rank. Lives in the advanced-file-search carve-out with its own compile path.
- **Dependencies:** None (first phase).
- **Acceptance:** Given a repo and a multi-keyword query, results obey the tier and adjacency rules and prefer higher match frequency within a tier. Prefix matching applies per keyword. Deterministic tie-break is an open point if the concept does not name one.
- **Approved crates:** none required from the program-wide list for the hand-coded search core; walk may use `ignore` when scanning files. Search technique code stays under `src/scripts/advanced-file-search/`.
- **Extension points:** OD-03 (BM25), OD-04 (filename tier), OD-11 (minimum prefix length).

### P02 — Coarse-to-fine funnel (layer 2)

- **Scope:** Quick pass finds matching files and match counts. Parse phase reads top-ranked results in detail. Two-score re-ranking: frequency score plus weighted structural bonus (function name, parameter, import) with a multiplier. Results capped at 12.
- **Dependencies:** P01.
- **Acceptance:** At most 12 visible results. Re-rank uses frequency base plus structural bonus as settled. Caps read from the shared config owner, not hard-coded duplicates.
- **Approved crates:** same search carve-out; `ignore` for walk as needed.
- **Extension points:** OD-06 (re-rank depth 50–100 then cap).

### P03 — Non-markdown metadata (layer 3)

- **Scope:** Scripts load shebang, imports, and function names. Binary files load magic bytes and printable strings.
- **Dependencies:** P01 (and feeds P02 structural parse).
- **Acceptance:** Non-markdown files contribute the named metadata kinds. How symbols are extracted beyond the concept wording is an open point.
- **Approved crates:** none mandated beyond program agreements; magic-byte and symbol crates from a single review position are not adopted here.
- **Extension points:** OD-07 (binary strings opt-in / secrets).
- **Carve-out candidate (needs confirmation):** hand-rolled printable-strings helper — see [ARCHITECTURE.md](ARCHITECTURE.md).

### P04 — YAML front matter (layer 4)

- **Scope:** Markdown files load YAML front matter; stays fast across hundreds of docs. Front matter behind its own module or crate boundary. Parser is `saphyr` or `yaml-rust2` (final pick open).
- **Dependencies:** none strictly beyond markdown inputs; pairs with P05 cards.
- **Acceptance:** Front matter parses through the dedicated boundary only. No `serde_yaml`. Size/alias safeguards named by review may be applied; exact caps are an open point if not settled in the concept.
- **Approved crates:** `saphyr` or `yaml-rust2`.

### P05 — Markdown result cards (layer 5)

- **Scope:** Results as markdown cards. Each card shows front matter, file size, line count, which keywords matched and how often, and code blocks with relevant functions and parameters. Text only: standard Markdown, no custom icons, no embedded base64 images; a plain link or emoji is enough as a marker.
- **Dependencies:** P01–P04.
- **Acceptance:** Cards contain the named fields. Output is standard Markdown. Order stability across runs is a review agreement to prefer; schema versioning is an extension via OD-02.
- **Approved crates:** `pulldown-cmark` as needed for markdown handling.
- **Extension points:** OD-02 (lock format early), OD-07, OD-08.

### P06 — Graph construction (layer 6)

- **Scope:** Files are nodes; markdown references are labeled one-way connections. Detect reference loops, mark broken links with a nub, cap files with very many references. No crawler; references are already in the files.
- **Dependencies:** P04/P05 for markdown link sources; search results feed later walk.
- **Acceptance:** Graph encodes nodes and labeled edges; loops detected; broken links marked; heavy-reference cap applied. Cap value source is the shared config owner (open: exact key names).
- **Approved crates:** `petgraph`, `pulldown-cmark` for links.

### P07 — Graph walk (layer 7)

- **Scope:** Walk starts from files with the most matches and follows connections outward. Blends a simplified PageRank and counts each file's connections. Documentation hubs: a markdown file that explains a searched phrase passes link weight to files it references (including two hops).
- **Dependencies:** P06, P01/P02 match scores.
- **Acceptance:** Walk order starts from high-match files; hub weight passes as settled; connection counts available for the visual layer.
- **Approved crates:** `petgraph`.
- **Extension points:** OD-05 (merge into one personalized PageRank).

### P08 — Visual layer (layer 8)

- **Scope:** Root left to leaves right. File of interest as a node; connection count as a line with a nub. Hover shows details; interactive and animated. Branches alphabetical; node sized by connection count. At most 12 branches per node; expand loads the next batch in order of value. Hand-written tree layout in `src/scripts/fluid-context-navigation/`. Animate only when the user acts (review agreement on redraws).
- **Dependencies:** P06, P07.
- **Acceptance:** Layout is left-to-right; 12-branch cap with expand-on-demand; alphabetical branch order; sizing by connection count; no third-party layout crate.
- **Approved crates:** none for layout (hand-written). GTK drawing stack is assumed by the host app; specific widget choice is an open point.
- **Extension points:** OD-09 (outline view), OD-10 (branch-order refinement).

### P09 — Context retention (layer 9)

- **Scope:** Search header stays pinned; a second preview pane is available.
- **Dependencies:** P05, P08 (surfaces that show results and graph).
- **Acceptance:** Header remains visible during navigation; a second preview pane can show a selected file.
- **Approved crates:** host GTK stack only as already in the app.

### P10 — Keyword highlighting (layer 10)

- **Scope:** Matched keywords highlighted in color in the app. Review agreement: use bold in CLI markdown and color tags only in the app, with a cue that is not color alone.
- **Dependencies:** P05, P12 (CLI path), app text views.
- **Acceptance:** Matches are visibly highlighted in the app; CLI markdown uses a non-color emphasis consistent with the text-only rule.
- **Approved crates:** none beyond host UI.

### P11 — Copyable trail (layer 11)

- **Scope:** Copy the trail from the markdown through connection count and context navigation; paste to an AI or agent. Option for a compact version of long chains.
- **Dependencies:** P06–P08, P05.
- **Acceptance:** A trail can be copied; compact option shortens long chains. Exact trail schema is an open point pending OD-02.
- **Approved crates:** none mandated.
- **Extension points:** OD-02, OD-07, OD-08.

### P12 — Command-line interface (layer 12)

- **Scope:** CLI shares the one search engine; returns parsed markdown for AI agents. Thin consumer of the engine; does not own ranking or graph logic.
- **Dependencies:** Engine phases P01–P07 and render pieces P05/P11 as available; may ship markdown before full GUI polish.
- **Acceptance:** Same engine results render as markdown on the CLI. App and CLI do not depend on each other.
- **Approved crates:** program engine crates only; CLI argument-parser choice is an open point (not in the agreed core list).
- **Extension points:** OD-02 (early format lock).

### P13 — Edge cases (layer 13)

- **Scope:** Very large files fall back to streaming. Handle minified files with megabyte-long lines. Symlinks that point outside the repo. Files that change while a scan is running. Watcher: `notify` or GIO behind a swappable trait. Review agreements: do not follow out-of-repo symlinks (show skipped); cut minified excerpts by column window; mark mid-scan changes stale and offer re-scan; avoid mmap that crashes if a file shrinks.
- **Dependencies:** Search and scan paths from P01–P03; watcher trait used where mid-scan invalidation is needed.
- **Acceptance:** Named edge cases have defined behavior. Watcher is behind a trait and can use `notify` or GIO.
- **Approved crates:** `notify` or GIO (trait-swappable).

## Open points (plan-level)

- Exact on-disk paths for non-carve-out crate/module boundaries (search-meta, front-matter, doc-graph, search-render, CLI binary layout).
- Final pick between `saphyr` and `yaml-rust2`.
- Serialization format and file path for the shared caps/weights config owner.
- Whether printable-strings and any other from-scratch helpers become additional `src/scripts/` carve-outs (candidates only).
- All eleven OD-* items in [DECISIONS.md](DECISIONS.md).
