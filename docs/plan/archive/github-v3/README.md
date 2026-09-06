---
title: "github-v3 — program annex"
description: Archived github-v3 annex (GitHub workspace product features). Read CHANGELOG, README, PLAN-CONCEPT, and SECURITY for shipped copy.
version: "1.0.7"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ./OOO.md
  - ../../../concept/PLAN-CONCEPT.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/workboard.md
last_updated: "2026-09-05"
---

# github-v3

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; github-v3 is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**Predecessor:** [github-v2](../github-v2/) (workspace shell + home; archived)

| Field | Value |
|-------|--------|
| **Program id** | `github-v3` |
| **Status** | complete / archived (S0–S6 shipped) |
| **Next phase** | none |
| **L4 owners to update on ship** | S1: CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)`. S2+: SECURITY when network/secrets change. S6: SECURITY Accounts / Network / Secrets rewrite |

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
| [s6.md](./s6.md) | S6 Progress Tracker (OAuth as git HTTPS) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. This program filled the **GitHub workspace** (sidebar + right pane). Git Pull / ahead-behind stay a Git program.  
3. Never commit a GitHub **client secret**. Do not open `github.com` in tests.  
4. Extra App permissions require an explicit re-authorize (Sign out + Sign in).  
5. S0–S6 are shipped. This annex is archived.
