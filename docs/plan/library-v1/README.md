---
title: "library-v1 — program annex"
description: User-chosen projects folder, in-app worktree library, local needs-work hints. Not a sandbox.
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
last_updated: "2026-08-27"
---

# library-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is the **Optional annex** while library-v1 is primary.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)

| Field | Value |
|-------|--------|
| **Program id** | `library-v1` |
| **Status** | `current` / workboard **primary** (no phase `active` until the user starts execution) |
| **Next phase** | P0 projects-folder grant — **not** started until the board marks it `active` |
| **L4 owners to update on ship** | P0: `SECURITY.md` · gschema. P1: none extra if APIs stay crate-private. P2/P3: `CHANGELOG.md` · `README.md` · PLAN-CONCEPT · `git-mgr(1)` if the home/library is documented |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Evaluation, collision fence, master OOO, verify, risks |
| [p0.md](./p0.md) | Complete P0 Progress Tracker (projects-folder grant). Not a start signal |
| [p1.md](./p1.md) | Complete P1 Progress Tracker (discover + path jail). Not a start signal |
| [p2.md](./p2.md) | Complete P2 Progress Tracker (explorer UI). Not a start signal |
| [p3.md](./p3.md) | Complete P3 Progress Tracker (local needs-work). Not a start signal |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not start P0–P3 until that phase is `active` on the board.  
3. Do not call the projects folder a sandbox, jail the OS, or map `.git` as a MIME type.  
4. Tests and fixtures a phase ships are contracts (qa-rules): same change set.  
5. On program complete: `git mv` this folder to `docs/plan/archive/library-v1/` and promote promises to L4.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Open annex; P0–P3 trackers; no phase `active` (2026-08-27) |
