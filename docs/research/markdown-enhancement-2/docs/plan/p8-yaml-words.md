---
title: "p8 — Frontmatter words"
description: "Rename the YAML fold labels and the visible front matter copy to frontmatter."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ./p7-yaml-gaps.md
last_updated: "2026-10-21"
---

# p8 — Frontmatter words

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| The words are `YAML`, `Hide`, and "front matter" | The hidden label is `YAML`. The shown label is `Hide`. Tooltips, the accessibility name, and the Preferences switch say "front matter" | Hidden label is `YAML - Frontmatter`. Shown label is `Hide - Frontmatter`. Visible copy uses `frontmatter`, including the Preferences switch and its tooltip |

Visible copy means the button, its tooltip, its accessibility name, the Preferences switch, and the `CLI-GUIDE.md` sentence a person reads. Historical plan notes stay as they were written.

## Waits on

`p7`, so the labels land on the fold whose spacing is already correct.
