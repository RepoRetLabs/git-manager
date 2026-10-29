---
title: "Kit auditor, search, and FCN road"
description: "Reference map that joins the kit-cli auditor and the afs-fcn search concept onto Git Manager versions after 0.6.0. Open before drafting the combined roadmap; not a live program."
version: "1.3.0"
status: draft
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../../research/README.md
  - kit-cli/WORKBOARD.md
  - afs-fcn/WORKBOARD.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/files.md
  - ../../../../kit/rules/code-density.md
last_updated: "2026-10-28"
---

# Kit auditor, search, and FCN road

Reference map for a later roadmap. Git Manager 0.6.0 is the baseline. The auditor, Files search, and fluid context navigation ship as later minors of this app. This note is not on [docs/WORKBOARD.md](../../../WORKBOARD.md) and is not approved for build.

**Related:** [research index](../../../research/README.md) · [kit-cli board](kit-cli/WORKBOARD.md) · [afs-fcn board](afs-fcn/WORKBOARD.md) · [live board](../../../WORKBOARD.md) · [files](../../../../kit/rules/files.md) · [code density](../../../../kit/rules/code-density.md)

## How to use this note

Each version below has files to open, product code that already exists, and an override where a research draft disagrees with this road. A roadmap section copies five lines from a version: the version, the files to open, the `src/` leaves it extends, the override, and the gate. Register that section on the live board only when that version is about to be built.

`docs/research/README.md` did not index either package when this note was written. Both packages stay research. Their own workboards do not replace the live board.

## Law every version cites

| Concern | Document | Use it for |
|---|---|---|
| Where a new file may live | [kit/rules/files.md](../../../../kit/rules/files.md) (1.2.0) | `src/<segment>/<noun>.rs`. Segment and leaf are nouns. Verbs are functions. A new directory gets `README.md` in the same change. The only deeper tree is `src/host/<os-family>/…`. |
| How long a leaf may grow | [kit/rules/code-density.md](../../../../kit/rules/code-density.md) | A product module lists at 800 and at 1,500 non-test lines. A test file lists at 1,500 and 2,500. One job per module, named in the first `//!` line. [src/build/density.py](../../../../src/build/density.py) exits 0. A long file is listed. It is not split only for length. |
| Same change set | [kit/rules/contracts.md](../../../../kit/rules/contracts.md) | Behavior, the directory index, and the product contract move together. |
| Link form | [kit/MARKDOWN-STANDARD.md](../../../../kit/MARKDOWN-STANDARD.md) section Cross-linking form | A relative link starts from the file that contains it. |
| What “green” means | [kit/RULES.md](../../../../kit/RULES.md), [AGENTS.md](../../../../AGENTS.md) | `cargo fmt --check`, kit clippy, `cargo test --all-targets`, `cargo audit --no-fetch`. Density is the listing beside those gates. [src/build/certify.py](../../../../src/build/certify.py) is the product certify path. |
| Live program board | [docs/WORKBOARD.md](../../../WORKBOARD.md) | The only board that can make a phase active. |
| As-built tree | [docs/project_build/src-map.md](../../../project_build/src-map.md), [src/README.md](../../../../src/README.md) | Current segments. |

[files.md](../../../../kit/rules/files.md) forbids product source under `scripts/`. The afs-fcn architecture draft asks for `src/scripts/<technique>/`. This road follows `files.md`.

## Product files the versions reuse

| Surface | Where | Already does |
|---|---|---|
| Files name filter | [src/worktree/workdir.rs](../../../../src/worktree/workdir.rs), [CLI-GUIDE.md](../../../../CLI-GUIDE.md) Ctrl+Shift+F | Filters visible names, including globs. Escape leaves the field. |
| Files search box | [src/app/window/session.rs](../../../../src/app/window/session.rs), [src/app/chrome.rs](../../../../src/app/chrome.rs) | The box advanced search attaches to. |
| Repository name search | [src/library/name_search.rs](../../../../src/library/name_search.rs), [src/app/window/center_search.rs](../../../../src/app/window/center_search.rs) | All terms, names only. A different box. |
| Front-matter fence | [src/markdown/front_matter.rs](../../../../src/markdown/front_matter.rs) | Splits a closed `---` block. No YAML crate. |
| Markdown parse | [src/markdown/syntax.rs](../../../../src/markdown/syntax.rs) | `pulldown-cmark` is already linked. |
| Link resolve and jail | [src/markdown/paths.rs](../../../../src/markdown/paths.rs), [src/markdown/links.rs](../../../../src/markdown/links.rs) | Worktree jail. Plain click stays in this half. Ctrl+Click of an in-repository file opens the other half. Resolution needs a from-file. |
| Preview of Markdown | [src/preview/previewers/markdown.rs](../../../../src/preview/previewers/markdown.rs), [src/host/linux/common/markdown/](../../../../src/host/linux/common/markdown/README.md) | Where a memory page has to appear. |
| Worktree watch | GTK file monitor on the open repository | A second watcher is not required for the first auditor or the first search. |

## Research packages

| Package | Start here | What it is |
|---|---|---|
| kit-cli | [WORKBOARD.md](kit-cli/WORKBOARD.md), then [HANDOFF.md](kit-cli/docs/plan/kit-cli-v0.1/HANDOFF.md) | Approved behavior for a separate binary `repo-kit` aimed at `/home/stubb/code/kit-cli`. P01–P10 are `open`. D01–D09 are `deferred`. Phase index: [kit-cli-v0.1](kit-cli/docs/plan/kit-cli-v0.1/README.md). |
| afs-fcn | [WORKBOARD.md](afs-fcn/WORKBOARD.md), then [plan index](afs-fcn/docs/plan/afs-fcn/README.md) | Thirteen-layer concept written without this tree. P01–P13 are `open`. OD-01–OD-11 are not adopted. Decisions: [DECISIONS.md](afs-fcn/docs/plan/afs-fcn/DECISIONS.md). Inputs: [inputs/](afs-fcn/inputs). |

Behavior is read from those files, then shipped inside `git-mgr` on the 0.7.0 and later line. The kit-cli command list and “specs before code” stay. Its target directory and the binary name `repo-kit` do not.

## 0.6.0 baseline

[CHANGELOG.md](../../../../CHANGELOG.md) `[0.6.0] - 2026-10-28` and `Cargo.toml` `0.6.0`. This version already has side-by-side Markdown, link clicks, and the Files filter. The road does not reopen it. Fixes to 0.6.0 stay patches. New behavior starts at 0.7.0.

## 0.7.0 Document auditor

First shippable slice. Search waits until this gate is green.

| Read | Owns |
|---|---|
| [HANDOFF.md](kit-cli/docs/plan/kit-cli-v0.1/HANDOFF.md) positions 5 and 7 | One validator. Strict front matter. Body checks: one H1, lead equals the first sentence of `description`, relative links resolve, an index README is a file-to-function table. Exit codes 0, 1, 2, 3. The trailer includes `next_command`. A stable id is rule + path + anchor, never a line number. |
| [P01-specify.md](kit-cli/docs/plan/kit-cli-v0.1/P01-specify.md) | Specs before code: front-matter schema, normalization, and a versioned command contract. |
| [P03-normalize.md](kit-cli/docs/plan/kit-cli-v0.1/P03-normalize.md) | UTF-8, LF, one trailing newline, no trailing whitespace. Strict parser: byte 0, no BOM, one document, no duplicate keys, no YAML 1.1 coercion. |
| [P06-validate.md](kit-cli/docs/plan/kit-cli-v0.1/P06-validate.md) | `mdcheck` and the report. Read-only over tracked files. |

Leave for later minors, still sourced here: [P04-configure.md](kit-cli/docs/plan/kit-cli-v0.1/P04-configure.md) and [P05-render.md](kit-cli/docs/plan/kit-cli-v0.1/P05-render.md) (lock, `status`, three-way `regen`, `eject`), [P08-format.md](kit-cli/docs/plan/kit-cli-v0.1/P08-format.md) (`fmt` does not reorder keys), [P07-adopt.md](kit-cli/docs/plan/kit-cli-v0.1/P07-adopt.md) (create-only adopt, plan hash, journal undo), [P09-test.md](kit-cli/docs/plan/kit-cli-v0.1/P09-test.md), [P10-report.md](kit-cli/docs/plan/kit-cli-v0.1/P10-report.md). The handoff says the CLI never runs `git commit`.

Gate: the declared Rust gates, the density listing, a broken relative link fails, two runs of the same tree agree, and the command writes no tracked file.

Placement: a noun leaf under an existing segment, or a new noun segment when the inventory has evidence. Checks fit beside [src/markdown/](../../../../src/markdown/README.md). The command surface fits beside [src/main.rs](../../../../src/main.rs). [P02-scaffold.md](kit-cli/docs/plan/kit-cli-v0.1/P02-scaffold.md) is a separate-repo scaffold (`clap`, `minijinja`, `blake3`, and the rest). A new crate lands only when this app’s `Cargo.toml` allow list is updated in the same change.

## 0.8.0 Files search page

Starts after 0.7.0 accepts a relative link.

| Read | Owns | Override |
|---|---|---|
| [P01-keyword-search.md](afs-fcn/docs/plan/afs-fcn/P01-keyword-search.md) | Space-separated keywords, frequency, a hand-coded ranker. | First ship is literal and case-insensitive, ranked by citation count. Prefix, tiers, and adjacency wait for 0.9.0. The carve-out path in that draft is replaced by `files.md`. |
| [P02-funnel.md](afs-fcn/docs/plan/afs-fcn/P02-funnel.md) | Quick pass, then a detailed pass, cap 12. | Cap 12 stays. Structural re-rank waits. |
| [P05-result-cards.md](afs-fcn/docs/plan/afs-fcn/P05-result-cards.md) | One Markdown card: front matter, size, line count, keyword counts, an excerpt. Standard Markdown. The renderer has no GTK types. | The card link is root-relative (`kit/RULES.md`) from a stand-in file at the worktree root, so [links.rs](../../../../src/markdown/links.rs) and the 0.7.0 rule can both resolve it. The full disk path is text. Markers are words. |
| [P04-front-matter.md](afs-fcn/docs/plan/afs-fcn/P04-front-matter.md), [DECISIONS.md](afs-fcn/docs/plan/afs-fcn/DECISIONS.md) AP-1 | `saphyr` or `yaml-rust2`. `serde_yaml` is forbidden. | Read keys through [front_matter.rs](../../../../src/markdown/front_matter.rs) and the 0.7.0 strict reader. A second YAML crate waits. |
| [P12-cli.md](afs-fcn/docs/plan/afs-fcn/P12-cli.md) | One engine, Markdown out, thin command consumer. | The source line is a `git-mgr` command with the menu flags and the terms. `git-mgr` has no `search` verb in 0.6.0. |
| [P09-context.md](afs-fcn/docs/plan/afs-fcn/P09-context.md) | A pinned header and a second preview. | The Files box stays the entry. Ctrl+Click uses the other half that already exists. A new header waits for FCN. |

Typing still filters names. The menu opens when the box has text and stays open.

Menu record for 0.8.0, fixed labels so the page and the source line can copy them: **Match** Any term, **Form** As typed, **Files** Markdown, **Card** Counts, **Show** 12. Keywords are the box text.

Page parts, in order: identity (those labels plus considered, matched, and shown), results (one card, citation total, relative path as the tie-break), card fields, source command.

Gate: the 0.7.0 link check on every card href, menu labels and the source line use the same words, no file under the worktree, no network, plus the declared Rust gates and the density listing.

## 0.9.0 Search controls

The same page. The menu can change the run.

| Control | Document | This version adds |
|---|---|---|
| Match: All terms | [P01-keyword-search.md](afs-fcn/docs/plan/afs-fcn/P01-keyword-search.md) | All terms beside Any term. |
| Form: Starts with | [P01-keyword-search.md](afs-fcn/docs/plan/afs-fcn/P01-keyword-search.md), [DECISIONS.md](afs-fcn/docs/plan/afs-fcn/DECISIONS.md) OD-11 | Prefix match. OD-11 (minimum 2–3 characters) is still open and belongs in this version’s notes before the control ships. |
| Card: Quotes | [P05-result-cards.md](afs-fcn/docs/plan/afs-fcn/P05-result-cards.md) | One excerpt and the file’s own front matter. |
| Live edit | This note | The open menu is the identity record. Editing it re-runs the search. |

Still out of 0.9.0, and still open in [DECISIONS.md](afs-fcn/docs/plan/afs-fcn/DECISIONS.md): OD-03 BM25, OD-04 a filename tier (repository name search already ranks names), OD-06 re-rank 50–100 then cap.

## 0.10.0 FCN

Starts when 0.8.0 paths are stable.

| Read | Owns | Override |
|---|---|---|
| [P06-graph.md](afs-fcn/docs/plan/afs-fcn/P06-graph.md) | Nodes, labeled one-way links, loops, broken-link marks, a heavy-reference cap. No crawler. | Edges are the same relative paths the auditor accepts. Text marks (`BROKEN`, `LOOP`). Emoji stays off the Markdown page. |
| [P07-walk.md](afs-fcn/docs/plan/afs-fcn/P07-walk.md) | Walk from high-match files, hub weight, connection counts. | OD-05 (one personalized PageRank) stays unadopted. |
| [P08-visual.md](afs-fcn/docs/plan/afs-fcn/P08-visual.md), AP-2 | Hand-written left-to-right tree, 12 branches, alphabetical, sized by connection count. No layout crate. | Layout code is a noun leaf under `src/`, not `src/scripts/fluid-context-navigation/`. |
| [P09-context.md](afs-fcn/docs/plan/afs-fcn/P09-context.md) | Pinned search header, second preview. | A button on any file is this version’s entry beside the Files box. The second half already exists. |
| [P10-highlight.md](afs-fcn/docs/plan/afs-fcn/P10-highlight.md) | Color in the app, bold in the command Markdown, a cue that is not color alone. | Highlights use the same keyword spelling as the menu chips. |
| [P11-trail.md](afs-fcn/docs/plan/afs-fcn/P11-trail.md) | Copyable trail and a compact form. | The copied block is the relative path plus the 0.8.0 source command. |

OD-09 (outline plus keyboard) and OD-10 (first 12 by value, then A–Z) stay open in [DECISIONS.md](afs-fcn/docs/plan/afs-fcn/DECISIONS.md). Keyboard for the Files menu belongs with 0.8.0. A graph outline belongs here if OD-09 is adopted first.

Gate: a graph edge that fails the 0.7.0 link rule fails this version. Icons are for the FCN view. They are not pasted into the Markdown card. Declared Rust gates and the density listing still apply.

## Later minors already written

| Topic | Document | Why it waits |
|---|---|---|
| Lock, `status`, regen, eject | [P04-configure.md](kit-cli/docs/plan/kit-cli-v0.1/P04-configure.md), [P05-render.md](kit-cli/docs/plan/kit-cli-v0.1/P05-render.md) | Ownership of kit files. The search page does not need a lock. |
| `fmt` | [P08-format.md](kit-cli/docs/plan/kit-cli-v0.1/P08-format.md) | Agent-invoked whitespace only. |
| Adopt, answer, undo | [P07-adopt.md](kit-cli/docs/plan/kit-cli-v0.1/P07-adopt.md), handoff position 8 | Create-only. Plan approval is a hash accepted in chat. |
| Auditor freeze and report | [P09-test.md](kit-cli/docs/plan/kit-cli-v0.1/P09-test.md), [P10-report.md](kit-cli/docs/plan/kit-cli-v0.1/P10-report.md) | Full kit-cli matrix after those commands exist inside `git-mgr`. |
| Non-Markdown metadata and binary strings | [P03-metadata.md](afs-fcn/docs/plan/afs-fcn/P03-metadata.md), OD-07 | Printable strings in a card or a trail need a redaction decision first. Binaries stay out until that decision is adopted. |
| Streaming, minified lines, symlinks, mid-scan | [P13-edge-cases.md](afs-fcn/docs/plan/afs-fcn/P13-edge-cases.md), AP-3 | The watcher choice is `notify` or GIO behind a trait. This app already watches with the GTK file monitor. |
| Lasting index | [ARCHITECTURE.md](afs-fcn/docs/plan/afs-fcn/ARCHITECTURE.md) on `tantivy` | Only if a measured search is too slow. |
| `gix`, `petgraph` | [plan index](afs-fcn/docs/plan/afs-fcn/README.md) approved-crate table | Graph helpers for 0.10.0 or later. This app’s Git library stays libgit2. |
| kit-cli deferred | [kit-cli board](kit-cli/WORKBOARD.md) D01–D09 | REGION, moves and deletes, link rewriting, `--remap`, upgrade, smart detection, CLI commits, partial apply, `accept`. |
| Open search decisions | [DECISIONS.md](afs-fcn/docs/plan/afs-fcn/DECISIONS.md) OD-01–OD-11 | None are adopted. OD-01 (two programs) is already answered by the 0.7 / 0.8 / 0.10 split. |

## Notes reviewed on 2026-10-28

One pass over the research folder. Notes that are not on this map now live under [archive/](../../../research/archive/README.md).

| Note | Place on the road |
|---|---|
| [jupyter-notebooks.md](../../../research/archive/jupyter-notebooks.md) | Axed. An external Jupyter server is not a feature. |
| [advance-search-format-concept.md](../search-controls-v1/advance-search-format-concept.md) | Input of the afs-fcn concept, not a separate program. Keywords, an `rs` file criterion, and two tier headings. No front matter. Read it with [P01](afs-fcn/docs/plan/afs-fcn/P01-keyword-search.md) when 0.9.0 names tiers. |
| [core-host-architecture/](../../../research/core-host-architecture/README.md) | Foundation already in this repo. [core-host-v1](../../core-host-v1/README.md) is closed. Placement law is [kit/rules/architecture.md](../../../../kit/rules/architecture.md). kit-cli uses these core, host, and payload attributes at its third level, after the 0.7.0 auditor and the 0.8.0 search page. |
| [repo-kit-rules-enhancement.md](../../../research/archive/repo-kit-rules-enhancement.md) | Axed as a basis. The forked-path proposal is not an input to this road. Placement stays [files.md](../../../../kit/rules/files.md). |
| [git-manager-feature-enhancement-list.md](../../../research/archive/git-manager-feature-enhancement-list.md) | Old backlog, now archived. Phases 1–3 and 6 are marked complete in the file. Phases 4, 5, 7, and 8 have no status line. Treated as finished for planning. |
| [security-audit-2026-10-28.md](../../../research/archive/security-audit-2026-10-28.md) | Axed. S1–S3 shipped in 0.6.0. Trust stays in [SECURITY.md](../../../../SECURITY.md). |
| [rust-library-peers.md](rust-library-peers.md) | Still to do, and a candidate to schedule ahead of later kit-cli levels. It names `gix` as the Git library to evaluate. This road keeps libgit2 through 0.10.0. A peer swap is its own version, with a SECURITY row for that artifact. |
| [markdown-syntax-parametric-research.md](../files-search-v1/markdown-syntax-parametric-research.md) | Source for the Markdown preview rework. Review it against the shipped preview before 0.10.0 highlighting. It does not by itself add a version. |
| [sqlbook-plan/](../sqlbook-v1/README.md) | A data tool to build. Own program (`.sqlbook`, local engine, Tools pane). Not a slice of 0.7.0–0.10.0. |
| [archive-browsing.md](../archive-browse-v1/archive-browsing.md) | Wanted zip and 7z browsing in the preview. Navigation reads the archive. It does not extract onto the OS. An entry inflated for preview uses the worktree jail and the Hold check in the [2026-10-28 security read](../../../research/archive/security-audit-2026-10-28.md). RAR stays out. Repository export and restore already write zips under the projects folder. That is a different feature. Own version, not a slice of 0.7.0–0.10.0. Drag, copy into Files, in-place edit, and a pure-Rust 7z crate stay open in that note. |

## Document history

| Version | Notes |
|---------|--------|
| 1.3.0 | Notes that are not on this map moved under archive/ (2026-10-28) |
| 1.2.0 | Archive browsing is a wanted preview feature with a jail and Hold check (2026-10-28) |
| 1.1.0 | Record the 2026-10-28 pass over nine research notes (2026-10-28) |
| 1.0.0 | First reference map joining kit-cli and afs-fcn onto Git Manager 0.6.0 and later (2026-10-28) |
