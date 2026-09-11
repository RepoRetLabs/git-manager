---
title: "docs/ — AI resource workspace"
description: Index of the Git Manager AI docs workspace (concept, resources, wrapper, workboard, open org-v1 annex, plan archaeology). Not kit law and not L4 product contracts.
version: "1.0.38"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../kit/rules/ai-docs-workspace.md
  - ./WORKBOARD.md
  - ../kit/RULES.md
  - ../SECURITY.md
  - ./concept/PLAN-CONCEPT.md
last_updated: "2026-09-11"
---

# docs/ — AI resource workspace

**Policy:** [kit/rules/ai-docs-workspace.md](../kit/rules/ai-docs-workspace.md)

**Related:** [ai-docs-workspace](../kit/rules/ai-docs-workspace.md) · [WORKBOARD.md](./WORKBOARD.md) · [kit/RULES.md](../kit/RULES.md) · [SECURITY.md](../SECURITY.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md)

This tree is working memory for AI and humans. It is **not** kit standards and **not** the canonical home for public product contracts.

| Module | Path | Enabled? | Purpose |
|--------|------|----------|---------|
| Concept | `docs/concept/` | yes | Shipped stack/layout (architecture concept) |
| Resources | `docs/resources/` | yes | Curated Debian policy maps |
| GNOME wrapper | `docs/gnome-app-wrapper/` | yes | Native GTK 4 + libadwaita starter tree (copy-out; not live product) |
| Research | `docs/research/` | no | Scaffold when research work starts |
| Workboard | `docs/WORKBOARD.md` | yes | Live multi-phase execution |
| Plan | `docs/plan/` | yes | Open: [org-v1](./plan/org-v1/). Archaeology: [plan/archive](./plan/archive/) |
| Project build | `docs/project_build/` | yes | [src-map](./project_build/src-map.md) · [continuity](./project_build/continuity.md) |

## How to update

1. Scaffold **only modules needed** for the current work.
2. Keep this index accurate when modules change.
3. Prefer thin notes + links to L4 (`kit/RULES.md`, `SECURITY.md`).
4. When a finding becomes a product promise, **promote** to the authority-map owner.
5. Copy [gnome-app-wrapper/tree/](./gnome-app-wrapper/tree/) to the **product root** when instantiating; do not compile this `docs/` tree as the Git Manager binary.

## Related

| Doc | Path |
|-----|------|
| Workspace policy | `kit/rules/ai-docs-workspace.md` |
| Maintenance hub | `kit/RULES.md` |
| Trust boundary | `SECURITY.md` |
| Certification | `certification/README.md` |
| Architecture concept | `docs/concept/PLAN-CONCEPT.md` |
| GNOME wrapper | `docs/gnome-app-wrapper/README.md` |
| Debian maps | `docs/resources/` |
| Workboard | `docs/WORKBOARD.md` |
| Open annex | `docs/plan/org-v1/` — `src/` home, noun segments, evaluation remediations |
| Project build | `docs/project_build/` — src map and continuity overlay |
| Plan archaeology | `docs/plan/archive/` |
