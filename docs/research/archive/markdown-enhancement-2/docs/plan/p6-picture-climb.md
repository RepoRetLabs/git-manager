---
title: "p6 — Picture climb"
description: "Show an in-repository picture in the preview when the target climbs with .."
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

# p6 — Picture climb

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| A picture written as `![Screenshot](../../Screenshot.png)` does not appear in the Markdown preview | `picture-menu` did not change the preview. `md_image_picture` in `src/worktree/md_preview.rs` still asks `resolve_md_image`. That function joins the target onto the open file's directory, then `normalize_md_rel` returns nothing as soon as a `..` would climb above the repository. From `docs/note.md`, `../root.png` is allowed and `../../escape.png` is refused. The test that passed only checked that a deep file's climb still resolves. It never built a preview. The writer can still emit `../../Screenshot.png` through `repo_link` | Make the preview open an in-repository picture even when the written target climbs with `..`, and add a preview test for `../../Screenshot.png` from the file that actually contains that line. Do not treat `resolve_md_image(...).is_some()` on a deeper file as proof the preview paints |

After `p0` the function lives in `src/markdown/paths.rs`. A climb that still leaves the repository stays refused.

## Waits on

`p0`.

## Unlocks

`p10`. A print snapshot of the preview would otherwise omit this picture.
