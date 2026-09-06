---
title: "github-v1 — program annex"
description: Open github-v1 annex index (GitHub App device-flow sign-in, S3 chrome in progress). Linked from the workboard Optional annex field.
version: "1.0.3"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ./s2.md
  - ./s3.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../SECURITY.md
  - ../../../kit/rules/workboard.md
last_updated: "2026-09-05"
---

# github-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — optional GitHub account; tokens in libsecret; GSettings login string; Fetch/Push unchanged.

| Field | Value |
|-------|--------|
| **Program id** | `github-v1` |
| **Status** | `active` (S3 shipped) |
| **Next phase** | none — program complete after archive |
| **L4 owners to update on ship** | S2: `SECURITY.md` · packaging Depends. S3: `CHANGELOG.md` · `README.md` · PLAN-CONCEPT · `data/git-mgr.1` · gschema |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | OAuth analysis, locked design, QA contracts T1–T14, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (device-flow protocol + `GET /user`) |
| [s2.md](./s2.md) | S2 Progress Tracker (libsecret + soup3 + SECURITY rewrite) |
| [s3.md](./s3.md) | S3 Progress Tracker (primary-menu Sign in / Sign out + live `GET /user`) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. This program is **sign-in only**. Pull requests, clone-from-GitHub, and feeding the token to git HTTPS are a later program.  
5. Never commit a GitHub **client secret**. Client ID is public. Tokens live in libsecret, not GSettings.  
6. Tests and fixtures a phase ships are contracts (qa-rules): same change set.  
7. Do not spawn `gh`. Do not add WebKit. Do not vendor TLS or libgit2.
