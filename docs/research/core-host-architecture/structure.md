---
title: "Structure: naming, density, and indexes"
description: "Kebab noun paths, verbs as functions, density as a report, and README-driven audits for src/ segment catalogs. Cites files.md and code-density.md; does not fork them."
version: "1.1.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ./README.md
  - ./map.md
  - ./layers.md
  - ../../../kit/rules/files.md
  - ../../../kit/rules/code-density.md
  - ../../../kit/rules/architecture.md
last_updated: "2026-10-24"
---

# Structure: naming, density, and indexes

Kebab noun paths, verbs as functions, density as a report, and README-driven audits for `src/` segment catalogs. Cites [files.md](../../../kit/rules/files.md) and [code-density.md](../../../kit/rules/code-density.md); does not fork them.

**Related:** [index](./README.md) · [map](./map.md) · [layers](./layers.md) · [files](../../../kit/rules/files.md) · [code-density](../../../kit/rules/code-density.md) · [architecture](../../../kit/rules/architecture.md)

## Naming

| Part | Form | Example |
|------|------|---------|
| Segment / area folder | Kebab **noun**, 1–3 words | `markdown/`, `link-helper/` |
| Rust leaf (`.rs`) | **snake_case noun** (valid module ident) | `link_review.rs`, `front_matter.rs` |
| Programmatic API | **Verb** (or short verb phrase) **inside** the leaf | `fn apply_mark(...)`, `fn flip_task(...)` |

No brackets in paths (`markdown-core`, not `markdown-[core]`). Do not name Rust leaves with hyphens (`link-review.rs` is not a Rust module identifier). No verbish product leaves (`apply_stash.rs` as “do the thing”). Procedure **scripts** under a procedure segment (e.g. `src/build/certify.py`) may keep verb filenames per [files.md](../../../kit/rules/files.md).

**One job per leaf.** The first `//!` line states that job. Two jobs in one file corrupt module identity, density meaning, and core/host placement. Split on job divergence. Do not split on line count alone ([code-density.md](../../../kit/rules/code-density.md)).

## Path depth

Default product shape (cite [files.md](../../../kit/rules/files.md)):

```text
src/<segment>/<noun>.rs
```

**Host exception** (this architecture map):

```text
src/host/<os-family>/<common|distro>/[<area>/]<noun>.rs
```

Example: `src/host/linux/common/markdown/link-review.rs`.

OS family, `common` / distro, and optional area are qualifiers. The leaf stays a kebab noun. Verbs stay functions inside the leaf.

## Density

Budgets and “one job” live only in [code-density.md](../../../kit/rules/code-density.md): product 800 soft / 1,500 hard (non-test); test files 1,500 / 2,500. **Report only** — not Domain A/B. A later automated audit may list or fail on its own policy; it must still **cite** that owner, not copy a second budget table into READMEs or this pack.

## Directory indexes and audit

Each navigable `src/<segment>/` keeps a [directory-index](../../../kit/rules/files.md#directory-index) `README.md` (file → function). That table is the **graph** an audit walks next:

1. Open the segment `README.md`.
2. Every intentional leaf in the folder appears in the Files table.
3. Every Files row resolves to a real path.
4. Missing or extra entries fail the audit and name what is wrong.

Catalog filename stays **`README.md`** (forge discovery + current kit / repo-kit directory-index). The lead may say “Index of …”. Do not rename catalogs to `INDEX.md` in this map.

`docs/` indexes stay on their own workspace rules ([ai-docs-workspace](../../../kit/rules/ai-docs-workspace.md)); they are outside this `src/` audit habit unless a later program says otherwise.

## Soft reminder on `src/` segment READMEs

Agents miss silent cites. Each **`src/<segment>/README.md`** carries a **one- or two-sentence** reminder that points at the owners — not a pasted rulebook:

Example wording for `src/markdown/README.md` (from `src/<segment>/` use `../../kit/rules/…` and `../../docs/research/core-host-architecture/README.md`; add `../` under deeper host trees):

> Path shape and noun leaves: [files.md](../../kit/rules/files.md). Line budgets are a diagnostic report: [code-density.md](../../kit/rules/code-density.md). Platform placement (core / host / payload): [core-host-architecture](../../docs/research/core-host-architecture/README.md) until promoted to kit law.

Omit the architecture sentence only after kit `architecture.md` / `files.md` absorb this map and the segment already cites those owners. Do **not** require this blurb on every `docs/**/README.md`.

Note: links inside this research file use `../../../kit/…` because this note lives under `docs/research/…`. Segment READMEs use the shallower `../../kit/…` form above.

Template work for the exact blurb comes later. This note defines the habit.

## Compose with platform layers

| Axis | Owner |
|------|--------|
| Core vs host vs payload | [layers.md](./layers.md), [map.md](./map.md) |
| How a leaf is named and cut | This file → cites files + code-density |
| What ships / certify | [channels.md](./channels.md) |

## Document history

| Version | Notes |
|---------|--------|
| 1.1.0 | Rust leaves are snake_case nouns; hyphens are for folders, not `.rs` module idents (2026-10-24) |
| 1.0.0 | Naming, host path exception, density cite, README audit graph, src/ reminder habit (2026-10-24) |
