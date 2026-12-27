---
title: "Mark days in the visible month"
description: "Working text for the clone calendar and the accent dot on days that have a commit."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ./p3-choose.md
  - path: ../../../../ARCHITECTURE.md
last_updated: "2026-12-26"
---

# Mark days in the visible month

Working text for the clone calendar and the accent dot on days that have a commit.

## Do

Depends on `p3`. Add a clock button on the clone URL row in [clone_panel.rs](../../../../src/app/window/clone_panel.rs), on the same line as the URL entry. It enables when the URL is a public GitHub repository.

The clock opens a month calendar on the current month. Ask GitHub which days in that month have a commit on the default branch. Paint the same 8px accent dot the Files row uses (`files-row-change-dot` in [theme-selector.css](../../../../data/theme-selector.css)) on those days. A day with no commit has no dot.

Moving to another month cancels the in-flight request and fetches that month only. Page a busy month off the UI thread until every day in it is known, and paint dots as each page arrives. An empty month is a calendar with no dots. A failed request is the error. A successful month is not an error.

Store nothing under `.git-mgr/github/` for this view unless a later edit adds a disposable cache. The preference stays in the private clone record. Selecting a day is `p6`. This phase does not start a clone.

## Done when

- The clock sits on the URL row and opens the current month.
- Only days in that month that have a commit show the accent dot.
- Changing month loads that month and drops the previous request.
- The clone does not start from the calendar.
- The checks named on the workboard pass for this edit.
