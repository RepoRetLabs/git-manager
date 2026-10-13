---
title: "Data utility for delimited files"
description: "Explore-only workboard row for a delimited-file grid, scripted aggregation, and large-row reading."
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

# Data utility for delimited files

Status: explore only. Moved off the workboard on 2026-10-12.

Workboard row, moved verbatim:

| ID | Note |
|----|------|
| data-utility | Explore only, not a phase. After the bug-fix phase, video support, and the security hardening. A data utility tool for CSV, TSV, TXT and other delimited files. * marks conditional exploration: an open-ended starting point that needs future exploration.<br>- Grid*: editable cells, added data, resizable columns, sorting and filtering; no Excel-style formulas.<br>- Markdown preview: a csv code block renders as the same grid, with fence-line or nearby parameters limiting the columns, rows or row ranges shown.*<br>- Script-driven aggregation*: run a script against selected rows or columns (e.g. add A by B) and write the output to a new row. Needs its own security review before it's built, like SQL queries.*<br>- Declared-intent scripting*: users state what they want without typing scripts. Open item: the syntax and execution model are deferred for later exploration and not yet specified.<br>- Clean-data batch operations*: concatenate, remove characters (e.g. letters), reformat.<br>- Compressed data*: open compressed CSV and data files (e.g. .csv.gz, .csv.zst, zipped CSV) and decompress on view, so large files take less disk space; may need defining as a Git Manager feature. Candidates: flate2 (gzip, pure-Rust backend), ruzstd (pure-Rust zstd decoder); Parquet is a later, heavier option.<br>- Large-row optimizations*: past a device-impact threshold (open parameter, undecided; 1,000 and 100,000 rows were floated), the grid navigates 60-100 million rows without major slowdown: a virtual list model that builds only the visible rows on demand, a sparse byte-offset row index over a memory-mapped file, and background sorting and filtering. Compressed files need a seek index or a temporary decompressed copy.<br>- Approach: pure Rust, no other runtimes; the csv crate (RFC 4180, tabs, custom delimiters) for parsing and GTK 4 ColumnView for the grid; no new grid library. Prior art: Obsidian's CSV Table and CSV Modern Codeblock plugins. |
