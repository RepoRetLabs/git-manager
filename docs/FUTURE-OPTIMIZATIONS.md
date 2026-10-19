---
title: "Future optimizations"
description: Backlog for large-file load work that is still open after the first-slice and stream-load fixes. Not a program and not kit law.
version: "1.0.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ./TIMING-SENSITIVE-TESTS.md
  - ./research/bugs.md
last_updated: "2026-10-19"
---

# Future optimizations backlog

OPT-1 is still a backlog. The 2026-10-16 data-loss note below was fixed in this tree: an early keystroke or save no longer writes only the first 64 KiB. Line numbers in this note are from 2026-10-16.

## OPT-1: Large-file load lag / staggered loading
Requested by Shaine, 2026-10-16.

Problem: clicking a large file (Markdown or any type) takes a very long time to load. There is no staggered/incremental load, so there's a lag between click and display that can hang the app and drop overall performance.

Goal: optimize large-file loading so the app doesn't get hung up. Direction: incremental/chunked load that paints the first chunk fast, then streams the rest off-main-thread above a size threshold. Applies to the Files editor/preview path and Markdown preview.

Status: the first slice and the background stream are in this tree. The seven leftovers below are still the backlog. Do not rebuild that first slice.

### Which prior attempt OPT-1 completes (Coding Bot confirmed 2026-10-16)
The direct attempt is the current tip, `844ca699` (2026-10-15, BUG-27): it paints the first 64 KiB via `workdir::load_file_head` and loads the full file on a background thread. OPT-1 completes BUG-27; do not re-implement from scratch.

Corrections to the earlier read:
- `29779439` (2026-09-23) was only a partial first step (no coloring above 256 KiB, 12-block idle preview slices); it never changed the read or the insert.
- `45820e93` and `d591778b` are unrelated (session-switch and Tools-open paths).

What BUG-27 left unfinished (OPT-1 scope):
1. The full text still goes into the buffer with one main-thread set_text (editor.rs:6056-6058); only the read moved off-main-thread (files_tree.rs:2696-2729).
2. Files of 64-256 KiB are colored all at once after the full load (editor.rs:6062).
3. A 2 MiB hard cap remains (workdir.rs:1743/1752).
4. The Markdown parse is synchronous on the full text (md_preview.rs:52), and big previews are built twice (editor.rs:6090).
5. No reader-thread cancellation (files_tree.rs:2697).
6. Other synchronous full reads remain (files_tree.rs:1103/1327/2966).
7. Every keystroke copies the whole buffer (editor.rs:6126).

### Data loss on the first slice

Fixed in this tree. An early keystroke or save no longer writes only the first 64 KiB.

Historical flag, 2026-10-16: typing before the full text arrived could skip the swap, and a save could write the short slice over the file. That path is closed. Do not treat the flag as open work.

### Related prior performance work (for reference)
- `45820e93` (2026-09-12) perf(window): defer History walk on session switch.
- `d591778b` (2026-09-11) perf(worktree): stop Tools-open stutter on Index and Editor.
- `fd339e98` (2026-10-09) feat(ui): faster ignore dimming and a zoom percentage.
- `29779439` (2026-09-23) fix(files): keep the window responsive while a file opens (partial first step, superseded by BUG-27).
- Planned-but-archived: History-tab commit-list performance - docs/plan/archive/history-list-v1/OOO.md.
- Exploration notes: large-row optimizations in docs/research/data-utility.md; native video playback in docs/research/git-manager-feature-enhancement-list.md.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Indexed. The truncation-save note is fixed. The rest of OPT-1 stays open (2026-10-19) |
