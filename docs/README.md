---
title: "docs/ — AI resource workspace"
description: Index of the Git Manager AI docs workspace (concept including parked branch-sessions, resources, wrapper, workboard, research, plan archaeology). Not kit law and not L4 product contracts.
version: "1.0.96"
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
  - ./research/README.md
last_updated: "2026-10-24"
---

# docs/ — AI resource workspace

**Policy:** [kit/rules/ai-docs-workspace.md](../kit/rules/ai-docs-workspace.md)

**Related:** [ai-docs-workspace](../kit/rules/ai-docs-workspace.md) · [WORKBOARD.md](./WORKBOARD.md) · [kit/RULES.md](../kit/RULES.md) · [SECURITY.md](../SECURITY.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md)

This tree is working memory for AI and humans. It is **not** kit standards and **not** the canonical home for public product contracts.

| Module | Path | Enabled? | Purpose |
|--------|------|----------|---------|
| Concept | `docs/concept/` | yes | Shipped stack ([PLAN-CONCEPT](./concept/PLAN-CONCEPT.md)); parked [branch-sessions](./concept/branch-sessions.md) |
| Resources | `docs/resources/` | yes | Curated Debian policy maps |
| GNOME wrapper | `docs/gnome-app-wrapper/` | yes | Retired pointer; not a second app |
| Research | `docs/research/` | yes | [core-host-architecture](./research/core-host-architecture/README.md) · [windows-port](./research/windows-port.md) · [commit-message-draft](./research/commit-message-draft.md) · [feature-enhancement-list](./research/git-manager-feature-enhancement-list.md) (not L4; not a program) |
| Workboard | `docs/WORKBOARD.md` | yes | Live multi-phase execution |
| Plan | `docs/plan/` | yes | Open annex: [core-host-v1](./plan/core-host-v1/README.md). Archaeology: [plan/archive](./plan/archive/) |
| Project build | `docs/project_build/` | yes | [src-map](./project_build/src-map.md) · [continuity](./project_build/continuity.md) · [`.git-mgr` layout](./project_build/git-mgr-dir.md) · [test practice](./project_build/testing.md) |
| Timing-sensitive tests | `docs/TIMING-SENSITIVE-TESTS.md` | yes | Named GUI tests to check first when a failure looks like a race |
| Failure history | `docs/FAILURE-HISTORY.md` | yes | Repeat-failure notes. DBG16 stays open |
| Future optimizations | `docs/FUTURE-OPTIMIZATIONS.md` | yes | OPT-1 large-file backlog. Not a program |

## How to update

1. Scaffold **only modules needed** for the current work.
2. Keep this index accurate when modules change.
3. Prefer thin notes + links to L4 (`kit/RULES.md`, `SECURITY.md`).
4. When a finding becomes a product promise, **promote** to the authority-map owner.
5. Do not compile [gnome-app-wrapper/](./gnome-app-wrapper/README.md) or anything else under `docs/` as this product. Living code is `src/`.

## Related

| Doc | Path |
|-----|------|
| Workspace policy | `kit/rules/ai-docs-workspace.md` |
| Maintenance hub | `kit/RULES.md` |
| Trust boundary | `SECURITY.md` |
| Certification | `certification/README.md` |
| Architecture concept | `docs/concept/` — [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) (shipped); [branch-sessions.md](./concept/branch-sessions.md) (deferred) |
| GNOME wrapper | `docs/gnome-app-wrapper/README.md` |
| Debian maps | `docs/resources/` |
| Workboard | `docs/WORKBOARD.md` |
| Project build | `docs/project_build/` — src map, continuity overlay, `.git-mgr` layout, test practice |
| Plan archaeology | `docs/plan/archive/` — includes [quality-v1](./plan/archive/quality-v1/) · [org-v1](./plan/archive/org-v1/) |
| Research | `docs/research/` — [core-host-architecture](./research/core-host-architecture/README.md) · [windows-port.md](./research/windows-port.md) · [commit-message-draft.md](./research/commit-message-draft.md) · [feature-enhancement-list](./research/git-manager-feature-enhancement-list.md) |
| Failure history | [FAILURE-HISTORY.md](./FAILURE-HISTORY.md) |
| Future optimizations | [FUTURE-OPTIMIZATIONS.md](./FUTURE-OPTIMIZATIONS.md) |
