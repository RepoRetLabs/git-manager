---
title: "docs/concept/"
description: Catalog of architecture concept notes (shipped stack vs parked branch-session design). Open when adding a concept sibling; not CLI-GUIDE or SECURITY.
version: "1.0.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../README.md
  - ../WORKBOARD.md
  - ../../kit/rules/files.md
  - ../../kit/rules/ai-docs-workspace.md
  - ../../kit/RULES.md
last_updated: "2026-09-13"
---

# docs/concept/

Architecture concept notes. Shipped layout lives in [PLAN-CONCEPT.md](./PLAN-CONCEPT.md). Parked ideas stay here until a workboard program exists. Do not compile this folder as the product.

**Related:** [docs index](../README.md) · [WORKBOARD.md](../WORKBOARD.md) · [files.md](../../kit/rules/files.md) · [ai-docs-workspace](../../kit/rules/ai-docs-workspace.md)

## Files

| File | Function |
|------|----------|
| [PLAN-CONCEPT.md](./PLAN-CONCEPT.md) | Shipped GTK 4 stack, window layout, Debian/Cargo deps |
| [branch-sessions.md](./branch-sessions.md) | Deferred worktree-as-branch-session design (not shipped) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). Promote a parked note to L4 in the same change set if it becomes a product promise. Register multi-phase work on [WORKBOARD.md](../WORKBOARD.md) before code.
