---
title: "Office preview"
description: "Explore-only workboard row for read-only Excel, Word, and conditional RTF previews."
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

# Office preview

Status: explore only. Moved off the workboard on 2026-10-12.

Workboard row, moved verbatim:

| ID | Note |
|----|------|
| office-preview | Explore only, low priority, may be dropped. After the bug-fix phase, video support, and the security hardening. Read-only Office previews. Excel and Word are lower priority or possibly dropped. RTF is plausible but conditional. Excel (.xlsx, .xls) via calamine into the GTK ColumnView grid, small to medium, shares the grid with data-utility. Word .docx via a pure-Rust reader such as docx-rs, as a flowing reader view in a GTK text view: medium for basic fidelity, very large for Word-exact layout. RTF via a small parser such as rtf-parser, small to medium. Embedded images and complex tables are harder. Full-fidelity rendering through LibreOffice is ruled out. No outside runtimes. |
