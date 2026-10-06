---
title: "archive-export-v1 — program annex"
description: Owns Archive and Export planning for Phase 6. Open while the workboard Optional annex field points here.
version: "1.0.15"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ./prompts/A-export.md
  - ./prompts/B7.md
  - ../../research/git-manager-feature-enhancement-list.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../kit/rules/workboard.md
  - ../../project_build/git-mgr-dir.md
last_updated: "2026-10-06"
---

# archive-export-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Layout:** [git-mgr-dir.md](../../project_build/git-mgr-dir.md)  
**Backlog:** [Phase 6 — Archive / export](../../research/git-manager-feature-enhancement-list.md#phase-6--archive--export)

| Field | Value |
|-------|--------|
| **Program id** | `archive-export-v1` |
| **Status** | `active` |
| **Next phase** | B13 (docs close-out). Phase 6 is **not** finished — do **not** `git mv` yet |
| **Pending track** | B13 |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) · [CHANGELOG.md](../../../CHANGELOG.md) · [SECURITY.md](../../../SECURITY.md) · [git-mgr-dir.md](../../project_build/git-mgr-dir.md) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, locked decisions, master OOO, verify, risks |
| [a0.md](./a0.md) | A0 Progress Tracker — add the `zip` crate |
| [a1.md](./a1.md) | A1 Progress Tracker — `src/pack/` engine |
| [a2.md](./a2.md) | A2 Progress Tracker — size gate + exclude-git + closed-archive copy |
| [a3.md](./a3.md) | A3 Progress Tracker — Export menu, dialog, toasts |
| [a4.md](./a4.md) | A4 Progress Tracker — materialize worktree symlinks in the export zip |
| [a5.md](./a5.md) | A5 Progress Tracker — deny link targets under `.git/`, `.git-mgr/`, and ignore rules |
| [b0.md](./b0.md) | B0 Progress Tracker — archives folder + XDG identity cache |
| [b1.md](./b1.md) | B1 Progress Tracker — Center stack, footer, archives view, `win.archives` |
| [b2.md](./b2.md) | B2 Progress Tracker — Archive and Archive & Close |
| [b3.md](./b3.md) | B3 Progress Tracker — row actions (Restore, Export, Show in Files, Delete) |
| [b4.md](./b4.md) | B4 Progress Tracker — docs / L4 |
| [b6.md](./b6.md) | B6 Progress Tracker — archive UI polish and Archive & Close order |
| [b6-1.md](./b6-1.md) | B6.1 Progress Tracker — polish fix pass (`prompt delivered`) |
| [b7.md](./b7.md) | B7 Progress Tracker — manifest + freshness + state-driven labels (**done**) |
| [b8.md](./b8.md) | B8 Progress Tracker — commit-first close and Update Archive (**done**) |
| [b9.md](./b9.md) | B9 Progress Tracker — automatic archive updates (**done**) |
| [b10.md](./b10.md) | B10 Progress Tracker — Delete other-copy checks (**done**) |
| [b11.md](./b11.md) | B11 Progress Tracker — Restore when no active match (**done**) |
| [b12.md](./b12.md) | B12 Progress Tracker — Clone & Archive (**done**) |
| [prompts/](./prompts/README.md) | Coder prompts. [A-export.md](./prompts/A-export.md) Export A0–A3; [B7.md](./prompts/B7.md) B7 |

## Locked decisions

Git Manager targets **Windows, macOS, and Linux**. Do not create, emit, or depend on symlinks unless the approach is explicitly cross-platform.

Export follows a worktree symlink and stores the target's bytes under the link's zip path (a directory link copies that tree; duplicate bytes are fine). A canonical-path set stops a cycle. After `canonicalize`, skip and count the link when the target is outside the worktree, under `.git/**`, under `.git-mgr/**` (including `data/**`, already packed on its own path), or omitted by the same push-parity ignore and exclude rules as the rest of the worktree. The same checks apply to each entry inside a directory link. A tracked file that matches an ignore rule is still packed. Broken and unreadable links are skipped. The success toast says how many links were skipped. Stderr lists those worktree-relative paths only. The zip has no symlink entries. `.git/` objects stay as they are. Zip entry names use `/`.

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not start a product phase until it is `active` on the workboard.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. Order: **A0 → A5**, then **B0 → B6**, then **B6.1 → B13**. Export ships before Archive + Center. Phase 6 stays open until B13.  
5. Docs/planning only for this scaffolding change set. Leave unrelated uncommitted icon-README work untouched.  
6. On program complete: `git mv` this folder to `docs/plan/archive/archive-export-v1/` and promote promises to L4.

## Later slices (proposed B13)

Coding Bot’s transcript was unavailable to the planner. Until confirmed, treat these one-line goals as **proposed** (locked expanded archive model):

| Slice | Goal |
|-------|------|
| B13 | Docs / L4 / Phase 6 close-out; then `git mv` annex to `docs/plan/archive/` |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.15 | B12 shipped. Next is B13. Phase 6 stays open (2026-10-06) |
| 1.0.14 | B11 shipped. Next is B12. Phase 6 stays open (2026-10-06) |
| 1.0.13 | B10 shipped. Next is B11. Phase 6 stays open (2026-10-06) |
| 1.0.12 | B9 shipped. Next is B10. Phase 6 stays open (2026-10-06) |
| 1.0.11 | B8 shipped. Next is B9. Phase 6 stays open (2026-10-06) |
| 1.0.10 | B7 shipped. Next is B8. Phase 6 stays open (2026-10-06) |
| 1.0.9 | B6.1 + B7–B13 remain; Phase 6 not finished; undo premature archive-ready note (2026-10-05) |
| 1.0.8 | B6 shipped note (2026-10-05) |
