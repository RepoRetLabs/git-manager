---
title: "docs/research/"
description: Index of Git Manager research notes (Windows port friction, and a Rust commit-message draft from staged paths). Open when adding an investigation; not L4 and not the workboard.
version: "1.0.10"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../README.md
  - ../../kit/rules/ai-docs-workspace.md
  - ../WORKBOARD.md
  - ../concept/PLAN-CONCEPT.md
last_updated: "2026-10-06"
---

# docs/research/

Investigations, spikes, and findings. **Not** kit law and **not** product contracts. Promote durable promises to L4 (`SECURITY.md`, `CLI-GUIDE.md`, `kit/RULES.md`).

**Policy:** [ai-docs-workspace](../../kit/rules/ai-docs-workspace.md)

**Related:** [docs/](../README.md) · [WORKBOARD](../WORKBOARD.md) · [PLAN-CONCEPT](../concept/PLAN-CONCEPT.md)

## Conventions

- One concern per file.
- Cite L4; do not reprint SECURITY or CLI-GUIDE.
- No secrets. External URLs need a purpose.
- Do not compile this folder as the product.

## Files

| File | Function |
|------|----------|
| [windows-port.md](./windows-port.md) | Windows payload-OS friction, GTK vs native, and Tools ConPTY/PowerShell vs VTE (not a program) |
| [commit-message-draft.md](./commit-message-draft.md) | Rust-only subject and comment draft shown as the gray composer placeholders, plus the implementation order. An untouched field is the commit text. A staged rename uses `rename` (not a program) |
| [bugs.md](./bugs.md) | Living defect backlog; revisit after Phases 6–7 (Phase 8) |
| [git-manager-feature-enhancement-list.md](./git-manager-feature-enhancement-list.md) | Phased feature backlog; Phase 6 complete → [archive-export-v1](../plan/archive/archive-export-v1/) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.10 | Phase 6 annex archived (2026-10-06) |
| 1.0.9 | Index feature-enhancement-list; Phase 6 → archive-export-v1 (2026-10-05) |
| 1.0.8 | Index bugs.md living backlog (2026-10-05) |
| 1.0.7 | commit-message-draft: suggestion size matches typed text, and reset clears an edit (2026-10-03) |
| 1.0.6 | commit-message-draft: an edit icon copies a suggestion into that field (2026-10-03) |
| 1.0.5 | commit-message-draft step 3: a staged rename uses `rename` (2026-10-03) |
| 1.0.4 | commit-message-draft records the implementation order (2026-10-03) |
| 1.0.3 | commit-message-draft is the gray placeholder, and an empty field is committed (2026-10-03) |
| 1.0.2 | Index commit-message-draft (2026-10-03) |
| 1.0.1 | windows-port function cell: ConPTY/PowerShell vs VTE (2026-09-20) |
| 1.0.0 | Scaffold; Windows port note (2026-09-18) |
