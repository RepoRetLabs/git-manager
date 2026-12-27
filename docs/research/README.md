---
title: "docs/research/"
description: Index of Git Manager research notes, including explore rows moved off the workboard. Open when adding an investigation; not L4 and not the workboard.
version: "1.0.49"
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
last_updated: "2026-12-25"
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
| [branch-total-popover/](./branch-total-popover/README.md) | Picture of the title-bar total panel, newest file first, with Copy at the top right |
| [core-host-architecture/](./core-host-architecture/README.md) | Core, host, and payload map already used as repo structure |
| [github-create-push-conflict.md](./github-create-push-conflict.md) | GitHub-versus-local merges, and a notice before create when the owner and repository name both change |
| [window-height-on-open.md](./window-height-on-open.md) | Why the main window grows a few pixels after a repository opens |
| [repository-search-presentation.md](./repository-search-presentation.md) | Earlier sheet recommendation. Superseded by repository-search-enhancement.md |
| [repository-search-enhancement.md](./repository-search-enhancement.md) | Implementor reference: Files parameter cover, fixed preview split, locked values |
| [repository-search-performance.md](./repository-search-performance.md) | Source-level performance findings and optimization recommendations for Repository search |
| [stability-assessment-a.md](./stability-assessment-a.md) | Source assessment of repository-switch lag, two-file edit loss, and title-bar notices. stability-v1 is archived |
| [stability-assessment-b.md](./stability-assessment-b.md) | Broader defect list for the same three reports. Not the execution contract |
| [archive/](./archive/README.md) | Notes and packs that are not on the product road |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.49 | The merge-conflict note also covers a notice before create when the owner and repository name both change (2026-12-25) |
| 1.0.48 | Index the GitHub and local merge-conflict note (2026-12-25) |
| 1.0.47 | The Debian architecture draft was authorized and copied to the root. The research copy is removed (2026-12-21) |
| 1.0.46 | Index the Debian root-architecture draft (2026-12-21) |
| 1.0.45 | stability-v1 is archived. Assessment A stays evidence, not an open program (2026-12-15) |
| 1.0.44 | Index stability-assessment-b as a defect list. Assessment A remains the execution evidence (2026-12-15) |
| 1.0.43 | Index the stability assessment of repository-switch lag, two-file edit loss, and title-bar notices (2026-12-15) |
| 1.0.42 | Index the Repository search performance assessment (2026-12-12) |
| 1.0.41 | Index the repository-search enhancement implementor reference (2026-12-11) |
| 1.0.40 | Index the repository-search presentation recommendation (2026-12-11) |
| 1.0.39 | Index the window-height-on-open findings (2026-12-11) |
| 1.0.38 | The title-bar sketch sorts files by latest edit and adds Copy (2026-12-07) |
| 1.0.37 | Index the title-bar worktree-total sketch (2026-12-07) |
| 1.0.36 | Road sources moved to docs/plan/product-road. Other notes are under archive/ (2026-10-29) |
| 1.0.35 | Index the 2026-10-28 security read (2026-10-28) |
| 1.0.34 | `icon-transformation-update/`, `markdown-enhancement/`, and `markdown-enhancement-2/` are archived (2026-10-28) |
| 1.0.33 | `markdown-enhancement-2/` runs through `p16`. The live board owns status (2026-10-28) |
| 1.0.32 | `markdown-enhancement-2/` runs through `p15`. The live board owns status (2026-10-28) |
| 1.0.31 | `markdown-enhancement-2/` runs through `p14`. The live board owns status (2026-10-27) |
| 1.0.30 | Index `identify-dirty-svg-research.md` (2026-10-25) |
| 1.0.29 | `core-host-architecture/` adds structure.md (naming, density cite, README audit) (2026-10-24) |
| 1.0.28 | `core-host-architecture/` maps core, host OS families, and payload channels (2026-10-24) |
| 1.0.26 | `markdown-enhancement-2/` reopens p2 and p3. The helper is not accepted (2026-10-21) |
| 1.0.25 | `markdown-enhancement-2/` is the implementation order for the observation log (2026-10-21) |
| 1.0.24 | Follow-ons are `markdown-enhance-v2` on the live workboard (2026-10-20) |
| 1.0.23 | `markdown-enhancement/` holds the open follow-on list (2026-10-20) |
| 1.0.22 | `markdown-enhancement/` also holds the symbolic-icon map (2026-10-20) |
| 1.0.21 | `markdown-enhancement/` is the mission. Live map is `markdown-enhance-v1` (2026-10-20) |
| 1.0.20 | Index `markdown-enhancement/` and the existing `sqlbook-plan/` folder (2026-10-20) |
| 1.0.19 | Index `markdown-syntax-parametric-research.md` (2026-10-20) |
| 1.0.18 | Index `rust-library-peers.md` (2026-10-19) |
| 1.0.17 | Index the superseded 2026-10-17 bug mapping. Wide Tools is shipped (2026-10-19) |
| 1.0.16 | Index `kit-testing-rules-prompt.md` after promotion (2026-10-16) |
| 1.0.15 | Index `wide-tools-column.md` (2026-10-15) |
| 1.0.14 | Index `repo-kit-rules-enhancement.md`; `clone-from-github.md` moved to the `clone-v1` archive pack (2026-10-14) |
| 1.0.13 | pdf-settings-gear moved to the preview-registry-v1 archive pack (2026-10-14) |
| 1.0.12 | Index pdf-text-selection-search. The PDF settings row says moved (2026-10-12) |
| 1.0.11 | Index explore rows and the PDF settings gear moved off the workboard (2026-10-12) |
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
