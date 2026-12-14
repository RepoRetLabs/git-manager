---
title: "Git Manager - Active Workboard"
description: "Repository data: file and selection totals, and a filterable list of large text."
version: "1.751.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../kit/rules/workboard.md
  - ../kit/rules/testing.md
  - ../SECURITY.md
  - ../CLI-GUIDE.md
  - ../CHANGELOG.md
last_updated: "2026-12-08"
---

# Workboard

**Updated:** 2026-12-08

**Primary program:** `repository-data`

**Rules:** [workboard lifecycle](../kit/rules/workboard.md).

## Active program

**Goal:** Report file size, lines, and characters for one file, for three or more
selected files, and for the whole repository, and find files that have grown
large enough to split. The later phases turn that list into a fixed table and
let the Files tree follow it.

**L4 docs to update:** [CLI-GUIDE](../CLI-GUIDE.md) and [CHANGELOG](../CHANGELOG.md)
when a phase ships. [SECURITY](../SECURITY.md) stays as it is: no new socket.

**Optional annex:** none.

**Smoke / gates:** `cargo fmt --check`; kit clippy in [RULES.md](../kit/RULES.md);
focused `cargo test` for the phase. Fail-first follows
[testing.md](../kit/rules/testing.md). No package bump.

## Decisions

| Decision | Required implementation boundary |
|----------|----------------------------------|
| Two files stay a compare | Preview totals start at three files, one folder, or a mixed selection. One file still opens |
| One walk | Text figures extend `tally_selection`. The existing tally child runs it. The interface does not read file bodies |
| One result | Preview and Properties format one selection tally. Properties does not walk those paths again. The info control formats the repository tally |
| Sizes, then text | The child prints bytes first. Lines and characters fill in after the text pass. Repeat the same paths from the cache until the tree changes |
| Repository data | Nothing selected shows Repository data. Repository size includes `.git`. Tracked size is the index. Lines and characters count text files only |
| Binary files | They add to the size and stay out of the line and character totals |
| Find on the cached list | Repository search opens the cached rows and slides that list up. Typing waits 750 ms. Modified, a date range, and deep search narrow it. A load dialog appears after one second. Choosing a row opens that file. The phases below replace the packed row |
| Result columns | Filename, Characters, Lines, Longest, Size, and Date modified. The repository-relative path sits under the file name. The header stays put while the rows scroll. Tracked, text or binary, and a second longest-line figure stay off the row |
| Search controls | Sort sits under the name box. Longest’s i says “Characters on the longest line, excluding the line break.” Lines’ i says “Number of lines. An empty file counts as 0.” The mark is a text i, not the header info icon. A minimum size sits with those bounds. Zero or empty hides nothing |
| Text search | The field label and the empty sample both say Text search. While terms are set, Characters shows that file’s match count, the header tooltip says so, and files with no matches stay out. Clearing the field restores character totals |
| Copy table | Markdown names the full repository path once. Each file name is a link from the repository root. The table uses the same columns and the same Characters numbers as the list |
| Files sync | The trash button leaves the bar beside the Files filter. Delete stays on the file menu and the Delete key. A repository-search control there opens Repository search, dims the Files box without blocking typing, and both boxes share the name. The tree keeps its folders and shows only files that pass the full search. Turning the control off restores the name and glob filter |
| No editor settings | Indent and tab width stay out of this program |

## Phases

Status: `open` not started; `active` current; `blocked` waiting; `done` shipped;
`cancelled` dropped; `deferred` parked. Prefer one `active` row. An `open` row
whose Notes say the work is already in the tree is waiting for its commit.

| ID | Work | File | Draft | Status | Commit | Notes |
|----|------|------|-------|--------|--------|-------|
| census-measure | Count lines and characters in the existing tally walk | `src/worktree/workdir.rs` | — | open | — | Already in the tree, uncommitted. One visit returns bytes, lines, characters, and the longest line. The child prints sizes first |
| census-selection | Show those totals for three or more files and in Properties | `src/host/linux/common/ui/files_tree.rs` | — | open | — | Two groups under the title: size, then text. Two files stay side by side. In the tree, uncommitted |
| census-repo | Show Repository data when nothing is selected | `src/host/linux/common/ui/files_tree.rs` | — | open | — | Already in the tree, uncommitted. Repository size includes `.git`. Tracked size comes from the index. The info control left of Tools opens the same report |
| census-find | Filter and sort the cached file rows | `src/host/linux/common/ui/files_tree.rs` | — | open | — | Search waits 750 ms. Modified, a date range, and deep search narrow the cached rows. A load dialog appears after one second. In the tree, uncommitted |
| census-columns | Show the result list as a fixed table | `src/host/linux/common/ui/files_tree.rs` | — | open | — | Sticky header. Columns are Filename, Characters, Lines, Longest, Size, and Date modified. The path sits under the file name. In the tree, uncommitted |
| census-controls | Place sort, line hints, a size bound, and Text search | `src/host/linux/common/ui/files_tree.rs` | — | open | — | Sort sits under the name. Longest and Lines have an i tooltip. The size bound defaults off. The content field says Text search. In the tree, uncommitted |
| census-text | Show match counts in Characters | `src/worktree/workdir.rs` | — | open | — | While Text search has terms, Characters shows the match count and files with none stay out. In the tree, uncommitted |
| census-copy | Match the Markdown copy to that table | `src/worktree/workdir.rs` | — | open | — | The copy names the repository path once. Each file name links from the repository root. The table matches the list, including match counts. In the tree, uncommitted |
| census-sync | Let the Files tree follow Repository search | `src/app/window/files_changes.rs` | — | active | — | Repository search covers the open preview and closes back to it. The left side is titled Repository Search, with Copy at its top right. The Files name stays shared. In the tree, uncommitted |

## Progress log

- 2026-12-08 **census-sync** covers the open preview with Repository search. Closing it restores that preview. The name stays shared. No commit yet.
- 2026-12-08 **census-copy** names the repository path once. Each file name links from that root. The table matches the list, including match counts. No commit yet.
- 2026-12-08 **census-text** shows the match count in Characters while Text search has words. Files with none stay out. Clearing the field restores character totals. No commit yet.
- 2026-12-08 **census-controls** puts Sort under the name. Longest and Lines explain themselves. A size of zero hides nothing. The content field reads Text search. No commit yet.
- 2026-12-08 **census-columns** shows the search list as a table. The header stays put. The path sits under the file name. No commit yet.
- 2026-12-08 Registered **census-columns**, **census-controls**, **census-text**, **census-copy**, and **census-sync**, in that order. None is started. **census-find** stays current.
- 2026-12-08 **census-find** waits 750 ms after a key. Modified, a date range, and deep search narrow the list. A load dialog appears after one second. The file name leads each row. No commit yet.
- 2026-12-08 **census-find** puts Repository search at the bottom. It slides the cached list up. Repository data returns. Copy pastes that list as Markdown. Choosing a row opens that file. No commit yet.
- 2026-12-08 **census-find** opens Search files for the cached list. Defaults are a longest line over 120 and over 1,000 lines. Copy pastes the figures or that list as Markdown. Choosing a row opens that file. No commit yet.
- 2026-12-08 **census-find** lists cached files by name, size, lines, longest line, tracked, and text or binary. Defaults are a longest line over 120 and over 1,000 lines. Choosing a row opens that file. No commit yet.
- 2026-12-08 **census-repo** shows Repository data when nothing is selected. Repository size includes `.git`. Tracked size is the index. The info control left of Tools opens the same report. No commit yet.
- 2026-12-08 **census-selection** shows size and text as two groups under the title for a folder, a mixed selection, and three or more files. Properties shows the same text figures. Two files stay side by side. No commit yet.
- 2026-12-08 **census-measure** counts lines, characters, and the longest line in the existing tally. Ignored and binary files stay in the byte size only. The child prints sizes first. Focused test passed. No commit yet.
- 2026-12-08 Registered **repository-data**. The previous ordered phases and their log were removed from this board. Linked-clone behavior already in the tree stays; it is not this program. No code, package, or commit for this program.

## Deferred

| Concern | Disposition |
|---------|-------------|
| PDF settings popover | Explicitly deferred: intermittent `pdf_settings_gear_sets_zoom_and_leaves_versions_put` failure |
| Streaming clipboard | Earlier `s3_select_and_copy_during_load` transfer-format failure remains unexplained |

## Recently completed

| Program | Ended | Pointer |
|---------|-------|---------|
| Test-failure triage | 2026-11-22 | `d3ab9611` |

## Not on this board

Shipped stack: [PLAN-CONCEPT](./concept/PLAN-CONCEPT.md). Product behavior:
[CLI-GUIDE](../CLI-GUIDE.md). Trust: [SECURITY](../SECURITY.md). Release notes:
[CHANGELOG](../CHANGELOG.md). Historical plans: [archive](./plan/archive/).

## Document history

| Version | Notes |
|---------|-------|
| 1.751.0 | Census-sync is current. Repository search covers the open preview (2026-12-08) |
| 1.750.0 | Census-copy is current. The Markdown table links each file (2026-12-08) |
| 1.749.0 | Census-text is current. Characters shows the match count (2026-12-08) |
| 1.748.0 | Census-controls is current. Sort, line hints, a size bound, and Text search (2026-12-08) |
| 1.747.0 | Census-columns is current. The search list is a fixed table (2026-12-08) |
| 1.746.0 | Register the result table, Text search, Markdown copy, and Files sync. None is started (2026-12-08) |
| 1.745.0 | Search waits after a key. Date range and deep search narrow the list (2026-12-08) |
| 1.744.0 | Repository search sits at the bottom and slides the list up. Copy pastes that list (2026-12-08) |
| 1.743.0 | Search files opens the cached list. Copy pastes Markdown (2026-12-08) |
| 1.742.0 | Census-find is current. The repository report lists files over the line limits (2026-12-08) |
| 1.741.0 | Census-repo is current. Nothing selected shows Repository data (2026-12-08) |
| 1.740.0 | Census-selection shows size and text as two groups under the title (2026-12-08) |
| 1.739.0 | Census-selection is current. The tally walk stays in the tree, uncommitted (2026-12-08) |
| 1.738.0 | Start census-measure: text totals on the existing tally walk (2026-12-08) |
| 1.737.0 | Replace the source-managed clone phases with the repository-data program (2026-12-08) |
