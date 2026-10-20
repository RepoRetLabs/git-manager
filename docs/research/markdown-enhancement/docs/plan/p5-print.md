---
title: "p5 — Print"
description: "Walk the markdown intermediate form into the operating-system print dialog, with Ctrl+P reserved for that dialog."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ./README.md
last_updated: "2026-10-20"
---

# p5 — Print

Walk the markdown intermediate form into the operating-system print dialog, with **Ctrl+P** reserved for that dialog.

**Goal.** A Markdown file can be printed, or sent to PDF by that dialog, from the same Rust form the preview uses. No PDF crate and no browser engine.

## Scope

- **Ctrl+P** opens the GTK print dialog for the Markdown file on screen.
- The job walks the intermediate form from p1: headings, marks, lists, tables, task lists, footnotes, alerts, and ordinary fences.
- An isolated fence (`mermaid`, `geojson`, `topojson`, `stl`, `math`) prints as labeled source, the same way it previews.
- Images that the preview already loads through the worktree jail may print. A target outside that jail is skipped.
- The walk runs off the keystroke path. Opening the dialog does not reparse on each typed character.
- The dialog is the operating-system one. PDF is a destination the dialog already offers. This phase does not embed a PDF writer.
- Record **Ctrl+P** in `CLI-GUIDE.md` and `CHANGELOG.md` when the chord starts working.

## Out of scope

- Printing a selection only.
- Headers, footers, and a table of contents generated for the page.
- Drawing diagrams so they print as pictures.
- Print from GitHub or History diffs.

## Acceptance

- **Ctrl+P** opens the native dialog for the open Markdown file.
- A printed page shows a heading, a table, a task list, and an alert as structured text.
- A `mermaid` fence on that page is the source plus the mermaid label.
- Cancelling the dialog leaves the buffer unchanged.
- The keystroke path for italic, lists, and typing does not build a print job.

## Notes

Preview paint and print share the intermediate form and diverge at the sink: widgets on screen, page items for the dialog. A second parser for print would drift from the preview.
