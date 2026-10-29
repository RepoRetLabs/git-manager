---
title: "docs/plan/product-road/"
description: "Parked version annexes for the long Git Manager road. Not the live board and not an open program."
version: "1.0.0"
status: draft
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ./WORKBOARD.md
  - ../../WORKBOARD.md
  - ../../../kit/rules/workboard.md
last_updated: "2026-10-29"
---

# docs/plan/product-road/

Parked annexes for the road after Git Manager 0.6.0. The live board is [docs/WORKBOARD.md](../../WORKBOARD.md). It points here. It does not hold phase lists or bug sessions.

One version is a folder. Its [workboard](./WORKBOARD.md) is the only place that version's phases and bug-fix sessions are written. None of these folders is the active program until the live board says so.

**Related:** [version list](./WORKBOARD.md) · [live board](../../WORKBOARD.md) · [workboard rule](../../../kit/rules/workboard.md)

## Order

Rust peers come first so Git, GitHub HTTP, and secrets can move to Rust crates while GTK, GtkSourceView, and VTE stay the Linux host. File bytes stay inside the app's own checks. The OS is used for the secret store, the SSH agent, and the chrome.

| Version | Folder |
|---------|--------|
| 0.7.0 | [rust-secrets-v1](./rust-secrets-v1/WORKBOARD.md) |
| 0.8.0 | [rust-http-v1](./rust-http-v1/WORKBOARD.md) |
| 0.9.0 | [rust-git-read-v1](./rust-git-read-v1/WORKBOARD.md) |
| 0.10.0 | [rust-git-write-v1](./rust-git-write-v1/WORKBOARD.md) |
| 0.11.0 | [doc-auditor-v1](./doc-auditor-v1/WORKBOARD.md) |
| 0.12.0 | [files-search-v1](./files-search-v1/WORKBOARD.md) |
| 0.13.0 | [search-controls-v1](./search-controls-v1/WORKBOARD.md) |
| 0.14.0 | [path-classes-v1](./path-classes-v1/WORKBOARD.md) |
| 0.15.0 | [fcn-v1](./fcn-v1/WORKBOARD.md) |
| 0.16.0 | [archive-browse-v1](./archive-browse-v1/WORKBOARD.md) |
| 0.17.0 | [sqlbook-v1](./sqlbook-v1/WORKBOARD.md) |

## Files

| File | Function |
|------|----------|
| [WORKBOARD.md](./WORKBOARD.md) | Version list. Points at each child workboard |
| [sources/](./sources/README.md) | Shared packs: Rust peers, kit-cli, afs-fcn, and the 2026-10-28 road note |
| [rust-secrets-v1/](./rust-secrets-v1/README.md) | 0.7.0 secrets annex |
| [rust-http-v1/](./rust-http-v1/README.md) | 0.8.0 GitHub HTTP annex |
| [rust-git-read-v1/](./rust-git-read-v1/README.md) | 0.9.0 Git read annex |
| [rust-git-write-v1/](./rust-git-write-v1/README.md) | 0.10.0 Git write and network annex |
| [doc-auditor-v1/](./doc-auditor-v1/README.md) | 0.11.0 document auditor annex |
| [files-search-v1/](./files-search-v1/README.md) | 0.12.0 Files search annex |
| [search-controls-v1/](./search-controls-v1/README.md) | 0.13.0 search controls annex |
| [path-classes-v1/](./path-classes-v1/README.md) | 0.14.0 path-class annex |
| [fcn-v1/](./fcn-v1/README.md) | 0.15.0 fluid context navigation annex |
| [archive-browse-v1/](./archive-browse-v1/README.md) | 0.16.0 zip and 7z preview annex |
| [sqlbook-v1/](./sqlbook-v1/README.md) | 0.17.0 local .sqlbook annex |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Park the version annexes under docs/plan. None is the active program (2026-10-29) |
