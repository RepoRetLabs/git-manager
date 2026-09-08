---
title: "docs/ — AI resource workspace"
description: Index of the Git Manager AI docs workspace (concept, resources, wrapper, workboard, plan archaeology). Not kit law and not L4 product contracts.
version: "1.0.35"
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
last_updated: "2026-09-08"
---

# docs/ — AI resource workspace

**Policy:** [kit/rules/ai-docs-workspace.md](../kit/rules/ai-docs-workspace.md)

**Related:** [ai-docs-workspace](../kit/rules/ai-docs-workspace.md) · [WORKBOARD.md](./WORKBOARD.md) · [kit/RULES.md](../kit/RULES.md) · [SECURITY.md](../SECURITY.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md)

This tree is working memory for AI and humans. It is **not** kit standards and **not** the canonical home for public product contracts.

| Module | Path | Enabled? | Purpose |
|--------|------|----------|---------|
| Concept | `docs/concept/` | yes | Planned product architecture |
| Resources | `docs/resources/` | yes | Curated Debian policy maps |
| GNOME wrapper | `docs/gnome-app-wrapper/` | yes | Native GTK 4 + libadwaita starter tree (copy-out; not live product) |
| Research | `docs/research/` | no | Scaffold when research work starts |
| Workboard | `docs/WORKBOARD.md` | yes | Live multi-phase execution |
| Plan | `docs/plan/` | yes | Open: [nav-v1](./plan/nav-v1/). Archaeology: [md-v2](./plan/archive/md-v2/), [md-v1](./plan/archive/md-v1/), [repo-v6](./plan/archive/repo-v6/), [repo-v5](./plan/archive/repo-v5/), [pane-v2](./plan/archive/pane-v2/), [repo-v4](./plan/archive/repo-v4/), [repo-v3](./plan/archive/repo-v3/), [repo-v2](./plan/archive/repo-v2/), [repo-v1](./plan/archive/repo-v1/), [library-v4](./plan/archive/library-v4/), [library-v3](./plan/archive/library-v3/), [push-v1](./plan/archive/push-v1/), [github-v3](./plan/archive/github-v3/), [github-v2](./plan/archive/github-v2/), [github-v1](./plan/archive/github-v1/), [library-v2](./plan/archive/library-v2/), [pane-v1](./plan/archive/pane-v1/), [work-v2](./plan/archive/work-v2/), [kit-upgrade-2.13](./plan/archive/kit-upgrade-2.13/), [work-v1](./plan/archive/work-v1/), [home-v1](./plan/archive/home-v1/), [library-v1](./plan/archive/library-v1/), [foundations-v1](./plan/foundations-v1/), [modes-v2](./plan/archive/modes-v2/). |
| Project build | `docs/project_build/` | no | Scaffold when implementation notes accumulate |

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
| nav-v1 OOO | `docs/plan/nav-v1/OOO.md` — open; Files \| GitHub \| History tabs; GitHub section parked |
| md-v2 OOO | `docs/plan/archive/md-v2/OOO.md` — archived; Preview typography, GFM tables, fence chrome |
| md-v1 OOO | `docs/plan/archive/md-v1/OOO.md` — archived; native markdown Preview/Source |
| repo-v6 OOO | `docs/plan/archive/repo-v6/OOO.md` — archived; prefix glob, Expand All / Collapse All |
| repo-v5 OOO | `docs/plan/archive/repo-v5/OOO.md` — archived; Repository tree file filter |
| pane-v2 OOO | `docs/plan/archive/pane-v2/OOO.md` — archived; Tools overlay spring, editor input, no drop shadow |
| repo-v4 OOO | `docs/plan/archive/repo-v4/OOO.md` — archived; tree menu host, Rename, accels, Tools content slide |
| repo-v3 OOO | `docs/plan/archive/repo-v3/OOO.md` — archived; Repository chrome (History slot, action row, context menu) |
| repo-v2 OOO | `docs/plan/archive/repo-v2/OOO.md` — archived; Repository tree accent, click, jailed file editor |
| repo-v1 OOO | `docs/plan/archive/repo-v1/OOO.md` — archived; Repository \| Commits hybrid sidebar |
| library-v4 OOO | `docs/plan/archive/library-v4/OOO.md` — archived; Ctrl+O GitHub expander |
| library-v3 OOO | `docs/plan/archive/library-v3/OOO.md` — archived; Ctrl+O GitHub match |
| push-v1 OOO | `docs/plan/archive/push-v1/OOO.md` — archived; safe Push |
| github-v3 OOO | `docs/plan/archive/github-v3/OOO.md` — archived; GitHub workspace features |
| github-v2 OOO | `docs/plan/archive/github-v2/OOO.md` — archived; GitHub sidebar mode above Changes |
| github-v1 OOO | `docs/plan/archive/github-v1/OOO.md` — archived; GitHub App device-flow sign-in |
| library-v2 OOO | `docs/plan/archive/library-v2/OOO.md` — archived; Ctrl+O folders + Initiate Git |
| pane-v1 OOO | `docs/plan/archive/pane-v1/OOO.md` — archived; right tools pane |
| work-v2 OOO | `docs/plan/archive/work-v2/OOO.md` — archived; unified Changes/History sidebar |
| kit-upgrade-2.13 OOO | `docs/plan/archive/kit-upgrade-2.13/OOO.md` — archived; repo-kit 2.8.2 → 2.13.0 |
| work-v1 OOO | `docs/plan/archive/work-v1/OOO.md` — archived; W0–W3 shipped |
| Foundations v1 OOO | `docs/plan/foundations-v1/OOO.md` |
| Line change only hunk OOO (shipped) | `docs/plan/foundations-v1/preview-hunk-separators.md` — archaeology; do not execute |
| Modes v2 OOO | `docs/plan/archive/modes-v2/OOO.md` — archived; M0–M3 and F1 shipped |
| M1 tracker | `docs/plan/archive/modes-v2/m1.md` — Changes Progress Tracker; M1 shipped `3c69137` |
| M2 tracker | `docs/plan/archive/modes-v2/m2.md` — Conflicts Progress Tracker; M2 shipped `55ed57d` |
| M3 tracker | `docs/plan/archive/modes-v2/m3.md` — fetch/push + live local refresh; M3 shipped `3741190` |
| F1 tracker | `docs/plan/archive/modes-v2/f1.md` — worktree discovery; F1 shipped `166751b` |
| home-v1 OOO | `docs/plan/archive/home-v1/OOO.md` — archived; H1–H3 shipped |
| library-v1 OOO | `docs/plan/archive/library-v1/OOO.md` — archived; P0–P3 shipped |
| P0 tracker | `docs/plan/archive/library-v1/p0.md` — projects-folder grant; shipped `b2b0c18` |
