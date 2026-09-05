---
title: "github-v1 — program annex"
description: Open github-v1 annex index (GitHub App device-flow sign-in). Linked from the workboard Optional annex field.
version: "1.0.0"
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
last_updated: "2026-09-05"
---

# github-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — S2 rewrites Accounts / Secrets / Network in the same change set as the first token write.

| Field | Value |
|-------|--------|
| **Program id** | `github-v1` |
| **Status** | `active` (S0 shipped; S1 next) |
| **Next phase** | S1 — device-flow protocol + `GET /user` against injectable HTTP |
| **L4 owners to update on ship** | S2: `SECURITY.md` · packaging Depends. S3: `CHANGELOG.md` · `README.md` · PLAN-CONCEPT · `data/git-mgr.1` · gschema |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | OAuth analysis, locked design, QA contracts T1–T14, master OOO |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. This program is **sign-in only**. Pull requests, clone-from-GitHub, and feeding the token to git HTTPS are a later program.  
5. Never commit a GitHub **client secret**. Client ID is public. Tokens live in libsecret, not GSettings.  
6. Tests and fixtures a phase ships are contracts (qa-rules): same change set.  
7. Do not spawn `gh`. Do not add WebKit. Do not vendor TLS or libgit2.
