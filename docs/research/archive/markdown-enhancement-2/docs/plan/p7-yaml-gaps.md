---
title: "p7 — YAML gaps"
description: "Remove the gap under a hidden frontmatter button and the gap above the closing rule when the block is shown."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ./p0-parser-nouns.md
last_updated: "2026-10-21"
---

# p7 — YAML gaps

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| A large gap sits between the hidden YAML button and `# Header` | Hiding sets the body box invisible. The frontmatter host stays the first child of `.repo-md`, so the heading is not `:first-child`. It still takes `margin-top: 1.35em` at 2em, plus `0.9em` on `.repo-md > *`. With the body gone, that space is the whole gap under the button | When the body is hidden, the following heading uses the first-child top margin, which is 0. The button keeps its own `0.15em` |
| Showing the block again leaves a large gap before the closing `---` and the heading | The YAML text view still locks `height_request` from `md_yaml_sync_height`. A just-shown view is measured at a narrow width. The guard only refuses a measure above one and a half times the text plus 16 px, so a tall measure under that line is stored. The same width is then remembered and not measured again | Size the text view to the text height at the width it is actually shown. Do not keep a height from a narrower pass. The closing rule sits under that text |

The fold stays in `md_front_matter_view`. The parser split, after `p0`, is `front_matter.rs`. This phase does not rename the button.

## Waits on

`p0`.

## Unlocks

`p8`, `p9`, and `p10`.
