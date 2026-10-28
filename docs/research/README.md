---
title: "docs/research/"
description: Index of Git Manager research notes, including explore rows moved off the workboard. Open when adding an investigation; not L4 and not the workboard.
version: "1.0.35"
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
last_updated: "2026-10-28"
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
| [core-host-architecture/](./core-host-architecture/README.md) | Core / host / payload map plus kebab nouns, density cites, and README-driven src/ audit habits |
| [windows-port.md](./windows-port.md) | Windows payload-OS friction, GTK vs native, and Tools ConPTY/PowerShell vs VTE (not a program) |
| [commit-message-draft.md](./commit-message-draft.md) | Rust-only subject and comment draft shown as the gray composer placeholders, plus the implementation order. An untouched field is the commit text. A staged rename uses `rename` (not a program) |
| [bugs.md](./bugs.md) | Living defect backlog; revisit after Phases 6–7 (Phase 8) |
| [git-manager-feature-enhancement-list.md](./git-manager-feature-enhancement-list.md) | Phased feature backlog; Phase 6 complete → [archive-export-v1](../plan/archive/archive-export-v1/) |
| [archive-browsing.md](./archive-browsing.md) | Explore-only zip and 7z preview note moved off the live board |
| [data-utility.md](./data-utility.md) | Explore-only delimited-file grid note moved off the live board |
| [jupyter-notebooks.md](./jupyter-notebooks.md) | Explore-only external Jupyter server note moved off the live board |
| [multi-user.md](./multi-user.md) | Explore-only shared-workspace note moved off the live board |
| [office-preview.md](./office-preview.md) | Explore-only Office and RTF preview note moved off the live board |
| [pdf-text-selection-search.md](./pdf-text-selection-search.md) | Explore-only PDF text selection and search note moved off the live board |
| [sql-syntax.md](./sql-syntax.md) | Explore-only SQL highlighting note moved off the live board |
| [markdown-syntax-parametric-research.md](./markdown-syntax-parametric-research.md) | Dated light-theme px, weight, and hex values for the GitHub writing catalog |
| [archive/](./archive/README.md) | Finished research. Icon map, markdown mission, and the `p0`–`p16` order |
| [sqlbook-plan/](./sqlbook-plan/README.md) | Phased pure-Rust `.sqlbook` notebook for delimited files in the tools pane |
| [rust-library-peers.md](./rust-library-peers.md) | Explore-only map of Rust crates that could stand in for the distro C libraries, including why syntect leaves GtkSourceView in place |
| [wide-tools-column.md](./wide-tools-column.md) | Three-column width budget so Tools keeps every document split on screen, plus a default-off auto-open preference. Shipped. The step list is closed |
| [2026-10-17-bug-mapping.md](./2026-10-17-bug-mapping.md) | Superseded handoff for the excludes seal and Safe Saving. Both are in the working tree |
| [repo-kit-rules-enhancement.md](./repo-kit-rules-enhancement.md) | Proposed repo-kit rules enhancements (`files.md`, `testing.md`, `code-quality.md`, `contracts.md`) from the `clone` audit |
| [kit-testing-rules-prompt.md](./kit-testing-rules-prompt.md) | Handoff for testing gates; promoted to `kit/rules/testing.md` and `docs/project_build/testing.md` |
| [identify-dirty-svg-research.md](./identify-dirty-svg-research.md) | `xmlns:serif` picks the seven Serif exports in the Adwaita icon tree |
| [security-audit-2026-10-28.md](./security-audit-2026-10-28.md) | Read of the jail, OS open, archive restore, and preview. Three fixes. Not a penetration test |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).

---

## Document history

| Version | Notes |
|---------|--------|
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
