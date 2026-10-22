---
title: "p9 — YAML slide"
description: "Slide the YAML frontmatter body open and closed without locking its height during the motion."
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

# p9 — YAML slide

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| Hide and show are instant | `apply_yaml_fold` calls `set_visible`. There is no revealer | Slide the body open and closed. The height lock must not run while the slide is in progress |

The slide is a function in `md_front_matter_view` (`src/worktree/md_preview.rs`). Do not add `reveal.rs` or `slide_yaml.rs`.

## Waits on

`p7`. Sliding a view that still locks a narrow height would animate the gap.
