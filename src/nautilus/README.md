---
title: "git-manager-nautilus"
description: Optional GNOME Files (Nautilus) “Open in Git Manager” extension.
version: "1.0.0"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../packaging/debian/README.md
  - ../../docs/WORKBOARD.md
  - ../../kit/RULES.md
last_updated: "2026-08-26"
---

# git-manager-nautilus

Optional GNOME Files extension. **Not** in the core `git-manager` `.deb`. The core package **Suggests** this package and does **not** Depends `nautilus`.

Installs `git_manager_nautilus.py` under `/usr/share/nautilus-python/extensions/`. Runtime Depends: `python3-nautilus`, `git-manager`.

The menu appears on a **worktree** folder (it contains `.git`), a `.git` directory, or a gitdir file. It launches `git-mgr`; the app resolves the worktree. It does **not** execute gitdir contents. It does **not** register `MimeType=inode/directory` or ship `mimeapps.list`.

## Manual Files probe (not Domain A/B)

1. Build both packages: `./packaging/debian/build-deb.sh`
2. As root: `dpkg -i packaging/git-manager_*.deb packaging/git-manager-nautilus_*.deb`
3. Restart Files: `nautilus -q` then open Files again
4. Right-click a Git **worktree** folder → **Open in Git Manager**
5. History should open that worktree (not the hidden `.git` directory as the document)
6. Double-click a normal folder: Files (Nautilus) remains the folder handler

Style/SAST for this Python: [kit/RULES.md](../../kit/RULES.md) inventory (`pylint`, `bandit`).
