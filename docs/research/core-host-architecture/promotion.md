---
title: "Promotion into docs/library and kit"
description: "How this research map becomes a durable docs/library architecture framework and kit overlays without becoming a second RULES tree."
version: "1.0.1"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ./README.md
  - ./layers.md
  - ./structure.md
  - ../../../kit/rules/architecture.md
  - ../../../kit/rules/files.md
  - ../../../kit/rules/code-density.md
last_updated: "2026-10-24"
---

# Promotion into docs/library and kit

How this research map becomes a durable `docs/library` architecture framework and kit overlays without becoming a second RULES tree.

**Related:** [index](./README.md) · [layers](./layers.md) · [structure](./structure.md) · [architecture](../../../kit/rules/architecture.md) · [files](../../../kit/rules/files.md) · [code-density](../../../kit/rules/code-density.md)

## Roles

| Home | Role |
|------|------|
| `docs/research/core-host-architecture/` | **Now.** Working map; iterate here |
| `docs/library/` (future in this repo) | Durable **reference shelf** for coding/app architecture (compose like upstream [repo-kit library/platforms](https://github.com/shainemeister/repo-kit/tree/main/docs/library/platforms)) |
| `kit/rules/architecture.md` + `files.md` | **Law** when the map is adopted: Must / Must not and path shape |
| `kit/RULES.md` hub | Thin pointer + inventory; no pasted map body |
| L4 (`SECURITY`, `CLI-GUIDE`, catalogs) | Product promises and verbs |

Upstream repo-kit keeps platform **policy packs** under `docs/library/platforms` (OS × language). This product’s **core / host / payload** map is the application-layout complement: where *this* codebase’s modules live relative to those packs.

## Suggested future library shape

When promoting (separate change set; create `docs/library` only when ready):

```text
docs/library/
  README.md                         # index of reference sets
  architecture/                     # high-level app framework
    README.md
    core-host-payload.md            # stabilized map from this pack
    hosts.md
    channels.md
  platforms/                        # optional: adopt/curate OS×language packs
    …
```

Compose: open **architecture/** for module placement; open **platforms/** for Debian/GNOME/Rust policy maps. Do not merge them into one rulebook.

## Kit overlay when law is ready

Update in the **same change set** as behavior or layout adoption:

1. [architecture.md](../../../kit/rules/architecture.md) **This repository** table: core / host / payload; native UI per OS; shipped channel `deb13`.
2. [files.md](../../../kit/rules/files.md): kebab nouns (1–3 words); host path exception; verbs = functions inside leaves; keep directory-index `README.md`.
3. [code-density.md](../../../kit/rules/code-density.md): remains the only budget owner (report); audit tools cite it.
4. Hub [RULES.md](../../../kit/RULES.md): replace “GTK is the one interface on every future OS” with a cite to architecture (native hosts; GTK = Linux host).
5. Roll out the soft one-/two-sentence files + density (+ architecture until promoted) reminder on **`src/*/README.md` only** ([structure.md](./structure.md)).
6. Retire or narrow contradictions in [PLAN-CONCEPT](../../concept/PLAN-CONCEPT.md) only when the product promise changes.

Until then this research pack is the agreement; shipped stack docs stay authoritative for what runs on Debian today.

## Must not on promotion

- Paste the full map into `AGENTS.md` or the RULES hub.
- Create empty `src/host/windows` trees “for completeness.”
- Treat `docs/library` as L4 product contracts.
- Fork a second architecture statement or a second density table outside the chosen owner.
- Require the structure blurb on every `docs/**/README.md`.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | Structure/density/README-audit promotion steps (2026-10-24) |
| 1.0.0 | Initial promotion path (2026-10-24) |
