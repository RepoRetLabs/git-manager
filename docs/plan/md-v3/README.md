---
title: "md-v3 — program annex"
description: Owns the open md-v3 annex (native GTK Split scroll-sync). Live only while the workboard Optional annex field points here.
version: "1.0.3"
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
last_updated: "2026-09-11"
---

# md-v3

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
Depth is `docs/plan/md-v3/`; after archive, apply the substitution table in the [workboard archive checklist](../../../kit/rules/workboard.md#archive-annex-checklist).  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`).  
**Predecessor:** [md-v2](../archive/md-v2/) (native Preview typography).  
**Trust:** [SECURITY.md](../../../SECURITY.md) — GTK widgets, not WebKit.

| Field | Value |
|-------|--------|
| **Program id** | `md-v3` |
| **Status** | `active` |
| **Next phase** | **S4** — Magnet apply, 200ms caret, last-line snap |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) · [CHANGELOG.md](../../../CHANGELOG.md) · [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) · `data/git-mgr.1` · `data/io.github.gitmanager.GitManager.gschema.xml` · [kit/RULES.md](../../../kit/RULES.md) authority map · [src-map](../../project_build/src-map.md) · `src/worktree/README.md` |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, native map from the sibling formula, QA T1–T53, master OOO |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. No WebKit, `fence.js`, mermaid, or HTML webview. Re-implement the sibling **formula** in Rust against GTK widgets.  
5. On program complete: `git mv` this folder to `docs/plan/archive/md-v3/` and promote promises to L4.
