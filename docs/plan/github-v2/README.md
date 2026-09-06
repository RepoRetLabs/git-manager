---
title: "github-v2 — program annex"
description: Owns the github-v2 annex index (GitHub sidebar mode above Changes). Open only while the workboard Optional annex field points here.
version: "1.0.2"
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
last_updated: "2026-09-05"
---

# github-v2

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
Depth is `docs/plan/github-v2/`; after archive, apply the substitution table in the [workboard archive checklist](../../../kit/rules/workboard.md#archive-annex-checklist).  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Predecessor:** [github-v1](../archive/github-v1/) (sign-in foundation; archived)

| Field | Value |
|-------|--------|
| **Program id** | `github-v2` |
| **Status** | `active` (S0–S2 shipped; S3 next) |
| **Next phase** | S3 — must match the board `open` / `active` / `blocked` row (same change set) |
| **L4 owners to update on ship** | S2: `CHANGELOG.md` · `README.md` · PLAN-CONCEPT §5 · `data/git-mgr.1`. S3: those plus `SECURITY.md` (GitHub mode is not a socket) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Feature map, locked GitHub-above-Changes shell, QA contracts, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (GitHub mode helpers) |
| [s2.md](./s2.md) | S2 Progress Tracker (GitHub GTK page) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` (or next `open`) row.  
4. This program is the **GitHub workspace** (sidebar mode + right content). Clone, create-repo, in-app PRs/issues, and OAuth-as-git-HTTPS are later programs named in the OOO.  
5. Git **Pull** and ahead-behind are Git, not this pane.  
6. Tests and fixtures a phase ships are contracts (qa-rules): same change set.  
7. Never commit a GitHub **client secret**. Do not open `github.com` in tests.  
8. Do not start a phase until it is `active` on the board. S2 chrome is shipped; S3 is the GitHub home.
