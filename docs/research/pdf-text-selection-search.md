---
title: "PDF text selection and search"
description: "Explore-only workboard row for PDF text selection and search on hayro."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../WORKBOARD.md
  - ./README.md
  - ../../kit/rules/ai-docs-workspace.md
last_updated: "2026-10-12"
---

# PDF text selection and search

Status: Explore-only, parked; not approved for build. Open: unicode-bidi dependency, touching outlines, 1px outline at 1.5x.

Moved off the workboard on 2026-10-12.

Workboard row, moved verbatim:

| ID | Note |
|----|------|
| B3 | PDF text selection and search (on hayro). PARKED / EXPLORING, NOT APPROVED FOR BUILD. Six steps, 9-13 days: worker text, cache, size caps (2-3d); I-beam, cross-page highlights (2-3d); copy, Select All, clicks and keys (1-2d); right-click links via safety pop-up (0.5d); find outward (~2d); screen reader (~1d). Nothing is queued until Shaine approves.<br>- unicode-bidi: a possible small add for right-to-left text (Arabic, Hebrew) so the stored character order matches the visual order for selection and highlighting. Shaine decides yes or no later; it is not required for the base build.<br>- UI/UX Bot's selection-box questions: (1) Is it okay for outlines on tightly spaced lines to touch? (2) Is a 1px outline okay at 150% display scale? Both use UI/UX Bot's defaults unless Shaine says otherwise. |
