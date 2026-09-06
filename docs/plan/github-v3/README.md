---
title: "github-v3 — program annex"
description: Owns the github-v3 annex index (GitHub workspace product features). Open only while the workboard Optional annex field points here.
version: "1.0.5"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ../../../kit/rules/workboard.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../SECURITY.md
  - ./OOO.md
  - ./s1.md
  - ./s2.md
  - ./s3.md
  - ./s4.md
  - ./s5.md
last_updated: "2026-09-05"
---

# github-v3

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
Depth is `docs/plan/github-v3/`; after archive, apply the substitution table in the [workboard archive checklist](../../../kit/rules/workboard.md#archive-annex-checklist).  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Predecessor:** [github-v2](../archive/github-v2/) (workspace shell + home; archived)

| Field | Value |
|-------|--------|
| **Program id** | `github-v3` |
| **Status** | `active` (S0–S5 shipped; S6 next) |
| **Next phase** | S6 — must match the board `open` / `active` / `blocked` row (same change set) |
| **L4 owners to update on ship** | S5: CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Remaining GitHub feature map, QA contracts, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (browser Open / Compare / PR) |
| [s2.md](./s2.md) | S2 Progress Tracker (list + clone) |
| [s3.md](./s3.md) | S3 Progress Tracker (create repo) |
| [s4.md](./s4.md) | S4 Progress Tracker (in-app PRs) |
| [s5.md](./s5.md) | S5 Progress Tracker (in-app issues) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` (or next `open`) row.  
4. Features land in the **GitHub workspace** (sidebar + right pane). Git Pull / ahead-behind stay a Git program.  
5. Tests and fixtures a phase ships are contracts (qa-rules): same change set.  
6. Never commit a GitHub **client secret**. Do not open `github.com` in tests.  
7. Extra App permissions require an explicit re-authorize (Sign out + Sign in). Do not start S6 code until S6 is `active`.
