---
title: "Change icon — draft help (annex only)"
description: Draft user-facing how-to for repository icons. Not shipped; S2 embeds this text from a source file into the binary.
version: "1.0.0"
status: draft
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./OOO.md
  - ../../project_build/git-mgr-dir.md
last_updated: "2026-10-04"
---

# Repository icon

Git Manager can show a custom icon for a **cloned** repository in **Open Repository** (Ctrl+O) and in **GitHub Center** / catalog details.

## File

Place a single SVG at:

```text
.git-mgr/data/icon.svg
```

That path is under the open worktree root. The name is fixed. When the file is present and valid, it replaces the default Git Manager or GitHub mark in those places. It does **not** change the Local / Pull marks on a merge conflict.

## Rules

- SVG only.
- Keep the file small (about 64 KiB or less).
- No network or external image links inside the SVG.
- Invalid or oversize files are ignored; the themed icon stays.

## Optional later

**Choose SVG…** (when shipped) copies a file you pick into that same path. Until then, create or install `icon.svg` yourself (or ask an AI using the prompt below).

## AI prompt

Copy this block into an AI assistant that can edit the open repository:

````text
Create a simple, recognizable repository icon for this project as a single SVG file.

Write it to: .git-mgr/data/icon.svg

Requirements:
- One file, fixed path and name above (create .git-mgr/data/ if needed)
- Valid SVG, no external href/src or network fetches
- Prefer a square viewBox (for example 0 0 128 128)
- Keep the file under 64 KiB
- Clear at 16–64 px; no tiny text
- Do not change other project files unless needed to create the directories
````
