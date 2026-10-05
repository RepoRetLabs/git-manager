---
title: "Repository icon"
description: How to install a cloned repository icon at .git-mgr/data/icon.svg. Embedded in the app and shown as preview only.
version: "1.0.2"
status: current
audience:
  - users
  - developers
doc_type: other
related:
  - ./README.md
  - ../../../docs/project_build/git-mgr-dir.md
last_updated: "2026-10-05"
---

# Repository icon

Git Manager can show a custom icon for a **cloned** repository in **Open Repository** (Ctrl+O), in **GitHub Center** / catalog details, and on **Repository Management**.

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

## Choose SVG…

Click the logo, or choose **Choose SVG…** from the **⋯** menu beside it. That copies an SVG you pick into that path only. It does not change any other file. **Reveal in Files** on that menu opens the file in the Files list.

You can also open `.git-mgr` in Files, then `data`, and edit `icon.svg` there. Files does not create, rename, or delete the `.git-mgr` or `data` folders, and it does not list `github`, `worklist`, or `library.json`.

You can still create `icon.svg` yourself, or ask an AI using the prompt below.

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
