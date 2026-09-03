---
title: "home-v1 — program annex"
description: HeaderBar path button and header-attached repository panel. Not Restore Session.
version: "1.0.2"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../SECURITY.md
  - ../../../kit/rules/workboard.md
last_updated: "2026-09-02"
---

# home-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)

| Field | Value |
|-------|--------|
| **Program id** | `home-v1` |
| **Status** | `active` (H3 `done`; program complete after archive) |
| **Next phase** | none — home-v1 phases H1–H3 shipped |
| **L4 owners to update on ship** | `CHANGELOG.md` · `README.md` · `docs/concept/PLAN-CONCEPT.md` · `data/git-mgr.1` · gschema `recent-repositories` description if it still says “empty home lists” |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, non-goals, master OOO, verify, risks |
| [h1.md](./h1.md) | H1 Progress Tracker (path button + panel) |
| [h1b.md](./h1b.md) | H1b Progress Tracker (list order; Choose Folder at bottom) |
| [h1c.md](./h1c.md) | H1c Progress Tracker (overlay dropdown) |
| [h2.md](./h2.md) | H2 Progress Tracker (hide repo chrome until open) |
| [h3.md](./h3.md) | H3 Progress Tracker (Close repository) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. H1–H3 are shipped. Archive this annex when the program is closed on the board.  
3. Do not auto-open the last repository. Do not call the projects folder a sandbox.  
4. Open / CLI / Files remain extra grants.  
5. On program complete: `git mv` this folder to `docs/plan/archive/home-v1/` and promote promises to L4.
