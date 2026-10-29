---
title: "AFS & FCN decisions log"
description: "Decisions log for AFS & FCN: approved positions, resolution log, and the eleven open decisions."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# AFS & FCN decisions log

Decisions log for AFS & FCN: approved positions, resolution log, and the eleven open decisions.

## Approved positions

Adopted exactly as stated. Human approval: 2026-10-28, 7:10 PM PT (America/Los_Angeles).

### AP-1 — Front matter crate

Front matter crate: `saphyr` or `yaml-rust2` (the final pick between the two is not decided; keep both as allowed). `serde_yaml` is deprecated and **not** allowed. Front matter stays behind its own boundary (its own module or crate boundary).

### AP-2 — Graph layout

Graph layout: a hand-written tree layout, no layout crate. The 12-branch cap keeps it small.

### AP-3 — File watching

File watching: `notify` or GIO, behind a swappable trait.

### AP-4 — `src/scripts/` carve-outs

Anything hand-coded from scratch gets its own carve-out under `src/scripts/<technique>/`, not with the crates, so the code stays reusable. Covers the hand-written tree layout and the search technique (own compile path). Folder names, contents, and consumption: [ARCHITECTURE.md](ARCHITECTURE.md).

## Resolution log

All three reviewers concurred on concept direction, with no objections. The three crate disagreements were resolved as AP-1, AP-2, and AP-3 by the coordinator's resolution. The owner approved each resolution. Human approval: 2026-10-28, 7:10 PM PT (America/Los_Angeles).

| Topic | Disagreement (from review) | Resolution |
|-------|----------------------------|------------|
| YAML front matter crate | One position suggested gray_matter or serde_yaml; another said serde_yaml is deprecated and recommended saphyr or yaml-rust2, with a hand split of the `---` block and caps on size and alias depth | AP-1: saphyr or yaml-rust2; serde_yaml not allowed; keep front matter behind its own boundary |
| Graph layout | One position named young layout crates; another preferred a hand-written tidy-tree layout with the 12-branch cap | AP-2: hand-written layout; no layout crate |
| File watching | One position suggested notify or gio::FileMonitor; another suggested notify behind a trait | AP-3: notify or GIO, behind a swappable trait |

## Open decisions (not adopted)

These are the eleven items under Decisions for the owner in the combined review (`00-SYNTHESIS.md`). **None** are adopted. Phases plan the settled concept and 13-layer order. Each item is an extension point only.

### OD-01 — Phasing

**Wording:** Should the build be split into two programs, run one at a time? afs-search would cover steps 1–5, and fcn-nav would cover steps 6, 7 and 11 (moving the copyable trail earlier). Steps 8–10 and 12–13 would become later programs. This changes the 13-layer order.

**Impact if adopted:** Replaces the single `afs-fcn` board with multiple programs; regroups P01–P13; moves trail earlier; defers visual, context, highlight, CLI, and edge phases. **If not:** keep one program and the 13-layer order (current plan).

**Phases / files touched:** all phase drafts; [WORKBOARD.md](../../../WORKBOARD.md); [README.md](README.md).

### OD-02 — Lock the output format in step 5

**Wording:** Should the card and trail format be locked down in step 5 instead of waiting for step 12?

**Impact if adopted:** P05 gains a versioned card/trail contract; P11 and P12 become thin consumers of that contract. **If not:** format solidifies by P12 as in the layer order; risk of drift noted by review.

**Phases / files touched:** P05, P11, P12; any future schema doc under `docs/plan/afs-fcn/`.

### OD-03 — Ranking base

**Wording:** Should ranking use BM25 instead of raw match counts? It limits how much repeated matches and very long files gain. This changes the frequency base in the resolved formula.

**Impact if adopted:** P01/P02 scoring uses BM25 as the frequency base; weights docs change. **If not:** keep raw match frequency as settled in the concept.

**Phases / files touched:** P01, P02; `src/scripts/advanced-file-search/`; shared config owner for weights.

### OD-04 — Filename tier

**Wording:** Should matches in the filename or path be added as a new top ranking tier?

**Impact if adopted:** P01 gains a tier above exact word for path/filename hits. **If not:** tiers stay as concept (exact / inside content / anywhere).

**Phases / files touched:** P01; search carve-out.

### OD-05 — Hubs and walk

**Wording:** Should documentation hubs, the graph walk and the PageRank blend be merged into one personalized PageRank, seeded by match scores and limited to 1–2 hops?

**Impact if adopted:** P07 becomes one algorithm; hub pass-through is not a separate mechanism. **If not:** keep separate hub weight pass, walk, and simplified PageRank blend as settled.

**Phases / files touched:** P07; doc-graph boundary; possible new carve-out candidate.

### OD-06 — Re-rank depth

**Wording:** Should the parse phase re-rank the top 50–100 quick-pass results and then cap to 12, instead of parsing only the top 12? The 12-result cap stays the same.

**Impact if adopted:** P02 parse set grows; cap still 12 visible. **If not:** parse the top-ranked set as implied by the concept funnel (cap 12).

**Phases / files touched:** P02; shared config (candidate-set size key if added).

### OD-07 — Secrets

**Wording:** Should secrets be redacted from cards and copied trails, with printable strings from binaries made opt-in? This is new.

**Impact if adopted:** P03, P05, P11 gain redaction and opt-in flags. **If not:** no redaction program requirement in this plan.

**Phases / files touched:** P03, P05, P11; CLI/app copy paths.

### OD-08 — Markers

**Wording:** Should markers be text (BROKEN, LOOP) instead of emoji only, so agents and screen readers can read them? This narrows the "simple link or emoji marker" rule.

**Impact if adopted:** P05/P06/P11/P12 marker vocabulary becomes text tokens. **If not:** plain link or emoji remains enough per concept.

**Phases / files touched:** P05, P06, P11, P12.

### OD-09 — Accessibility

**Wording:** Should the graph get an outline view that shares its selection, plus keyboard navigation, for accessibility and narrow windows? This is new.

**Impact if adopted:** P08/P09 add outline + keyboard. **If not:** visual layer stays as concept (custom graph view).

**Phases / files touched:** P08, P09; GTK host.

### OD-10 — Branch order versus expansion

**Wording:** Should the first 12 branches be picked by value and then shown A–Z, with each expanded batch added as its own A–Z group? This refines the settled rule without changing it.

**Impact if adopted:** P08 selection-then-sort behavior; expand batches are grouped. **If not:** branches alphabetical; expand loads next batch in order of value (concept wording).

**Phases / files touched:** P08; `src/scripts/fluid-context-navigation/`.

### OD-11 — Short keywords

**Wording:** Should prefix matching require at least 2–3 characters, with shorter keywords treated as exact?

**Impact if adopted:** P01 prefix rule gains a minimum length. **If not:** every keyword prefix-matches as settled.

**Phases / files touched:** P01; search carve-out; possible config key.

## Settled concept points (not reopened)

Recorded so open decisions are not confused with already-resolved concept questions:

- Re-rank formula: frequency score plus weighted structural hits, with a multiplier on structural matches; hubs pass link weight.
- Caps: 12 results and 12 branches, adjustable later.
- Branches alphabetical; nodes sized by connection count.
- Expanding past a cap loads the next batch in order of value.
