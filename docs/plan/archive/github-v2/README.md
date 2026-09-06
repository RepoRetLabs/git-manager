---
title: "github-v2 — program annex"
description: Archived github-v2 annex (GitHub sidebar mode above Changes). Read CHANGELOG, README, PLAN-CONCEPT, and SECURITY for shipped copy.
version: "1.0.4"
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

# github-v2

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; github-v2 is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**Predecessor:** [github-v1](../github-v1/) (sign-in foundation; archived)

| Field | Value |
|-------|--------|
| **Program id** | `github-v2` |
| **Status** | complete / archived (S0–S3 shipped) |
| **Next phase** | none |
| **L4 owners to update on ship** | S2: `CHANGELOG.md` · `README.md` · PLAN-CONCEPT §5 · `data/git-mgr.1`. S3: those plus `SECURITY.md` (GitHub mode is not a socket) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Feature map, locked GitHub-above-Changes shell, QA contracts, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (GitHub mode helpers) |
| [s2.md](./s2.md) | S2 Progress Tracker (GitHub GTK page) |
| [s3.md](./s3.md) | S3 Progress Tracker (GitHub home) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. This program is the **GitHub workspace** (sidebar mode + right content). Clone, create-repo, in-app PRs/issues, and OAuth-as-git-HTTPS are later programs named in the OOO.  
3. Git **Pull** and ahead-behind are Git, not this pane.  
4. Never commit a GitHub **client secret**. Do not open `github.com` in tests.  
5. S0–S3 are shipped. This annex is archived.
