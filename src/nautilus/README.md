---
title: "src/nautilus/"
description: Catalog of the optional GNOME Files extension (Open in Git Manager). Open when changing the Python menu; not MimeType=inode/directory.
version: "1.1.2"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../packaging/linux/debian/deb13/README.md
  - ../../kit/RULES.md
  - ../../SECURITY.md
last_updated: "2026-10-24"
---

# src/nautilus/

Optional GNOME Files extension. **Not** in the core `git-manager` `.deb`. The core package **Suggests** this package and does **not** Depends `nautilus`.

**Related:** [files.md](../../kit/rules/files.md) · [Debian packaging](../../packaging/linux/debian/deb13/README.md) · [RULES](../../kit/RULES.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `git_manager_nautilus.py` | Right-click worktree / `.git` / gitdir → launch `git-mgr` (path resolve only) |

Installs under `/usr/share/nautilus-python/extensions/`. Runtime Depends: `python3-nautilus`, `git-manager`. The menu does **not** execute gitdir contents. It does **not** register `MimeType=inode/directory` or ship `mimeapps.list`.

## Manual Files probe (not Domain A/B)

1. Build both packages: `./packaging/linux/debian/deb13/build-deb.sh`
2. As root: `dpkg -i packaging/git-manager_*.deb packaging/git-manager-nautilus_*.deb`
3. Restart Files: `nautilus -q` then open Files again
4. Right-click a Git **worktree** folder → **Open in Git Manager**
5. History should open that worktree (not the hidden `.git` directory as the document)
6. Double-click a normal folder: Files (Nautilus) remains the folder handler

Style/SAST: [kit/RULES.md](../../kit/RULES.md) inventory (`pylint`, `bandit`).

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
