---
title: "Generate the .git-mgr README"
description: "Working text for the generated .git-mgr README and for when the app stops rewriting it."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../../ARCHITECTURE.md
  - path: ../../../../kit/MARKDOWN-STANDARD.md
  - path: ../../../project_build/git-mgr-dir.md
last_updated: "2026-12-25"
---

# Generate the .git-mgr README

Working text for the generated `.git-mgr/README.md` and for when the app stops rewriting it.

## Do

Write `.git-mgr/README.md` when it is missing. The file uses the kit frontmatter and a folder-to-function table. `doc_type` is `index`, so `related` is omitted. The table names every folder the app controls, including the folders Files does not open, and it says which paths are generated, which the user may fill, and which stay private.

Rewrite the file only while its bytes still equal the generator's current text. A file that differs is a custom document. Leave it in place. Do not replace `data/README.md`. That file stays the icon how-to.

The generated README is the app's description of `.git-mgr`. It is not a second copy of [git-mgr-dir.md](../../../project_build/git-mgr-dir.md).

## Done when

- A repository with no `.git-mgr/README.md` receives the generated file.
- A byte-for-byte match is refreshed when the generator text changes.
- A file that differs by one byte is left unchanged.
- The checks named on the workboard pass for this edit.
