---
title: "Security"
description: "Security and safety rules for Git Manager: privilege, network, secrets, the worktree jail, and untrusted files."
version: "1.0.3"
status: current
doc_type: other
related:
  - path: ARCHITECTURE.md
  - path: kit/RULES.md
  - path: src/worktree/README.md
  - path: src/preview/README.md
  - path: src/github/README.md
last_updated: "2026-12-27"
---

# Security

Security and safety rules for Git Manager: privilege, network, secrets, the worktree jail, and untrusted files.

The architecture map is [ARCHITECTURE.md](ARCHITECTURE.md). This file owns the trust rules. It does not own the crate map or the verification commands.

Package version 0.7.7.

## Rules

| Rule | Requirement |
|------|-------------|
| **Worktree** | A file path stays inside the open repository. `..`, an absolute path, and a symlink that leaves the repository are refused. `.git` is refused. `.git-mgr` is limited to `README.md` and its `data/`, `keep/`, and `resource/` trees. |
| **Network** | GitHub HTTP runs only for an explicit sign-in, fetch, push, or clone. Opening a repository does not use the network. |
| **Secrets** | A GitHub token stays in libsecret. It is not written into the repository, an archive, or a log. |
| **Untrusted content** | Markdown, images, and PDF render in GTK with `image`, resvg, and hayro. The preview is not WebKit. |
| **Libraries** | Preview uses `image`, resvg, and hayro. |
| **Terminal** | A shell starts only when the user opens a Tools terminal. Opening a repository does not start one. |

The package does not link Poppler.
