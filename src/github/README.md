---
title: "src/github/"
description: Catalog of GitHub device-flow OAuth, libsecret, REST/GraphQL noun leaves, repo About GET/PATCH and .git-mgr About cache, PublishNeed classify, GithubSyncNeed / github_sync_plan, create-repo JSON, Create-and-push helpers, and Ctrl+O catalog match copy. Open when changing protocol; not window chrome.
version: "1.1.69"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../docs/project_build/continuity.md
  - ../../docs/project_build/git-mgr-dir.md
  - ../../SECURITY.md
last_updated: "2026-10-07"
---

# src/github/

GitHub protocol. No sockets except through injected `GitHubTransport`. Continuity: [continuity.md](../../docs/project_build/continuity.md). Callers still use `crate::github::*`.

**Related:** [files.md](../../kit/rules/files.md) · [continuity.md](../../docs/project_build/continuity.md) · [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Error, transport/token traits (`PATCH` JSON bearer), device/token types; re-exports leaves |
| `oauth.rs` | Device flow, `GitHubClient`, `Soup3Transport`, JSON helpers |
| `session.rs` | Explicit-action refresh of an expired or rejected user access token (`prepare_github_session`, `renew_github_session`, `github_run_https_git`). One `grant_type=refresh_token` POST, then one retry. Open, timers, tab enter, and FileMonitor do not. Absolute deadlines `access_expires_at` / `refresh_expires_at` are stamped only when a grant arrives |
| `secret.rs` | `LibsecretTokenStore` and `MemoryTokenStore` |
| `repo.rs` | List/merge user, installation, and GraphQL private repos; optional `pushed_at` Unix seconds |
| `about.rs` | Account About: `GET` / `PATCH /repos/…` description, Stars / Watching (`subscribers_count`) / Forks; Create Name exists (`GET` 200 vs 404) |
| `cache.rs` | Worktree `.git-mgr/github/about.json` (public About only; never tokens), `.git-mgr/github/repos.json` (catalog list for the signed-in login; never tokens), and `.git-mgr/github/catalog-about.json` (catalog About by slug for that login; never tokens). `github_catalog_rows_same` ignores `pushed_at` so a catalog refresh can leave the list in place. Ctrl+O row cache is `src/library/cache.rs` |
| `pull.rs` | Open pull-request list/parse |
| `issue.rs` | Open issue list/parse (skips pull_request items) |
| `clone.rs` | Allowlisted clone URL, create-repo POST (`description` when non-empty, `auto_init: false`), origin URL |
| `chrome.rs` | Account copy, publish-name marks, and Create Name GET allow (`UserConfirm`) |
| `panel.rs` | GTK-free panel view (`repo_panel_view`). The same facts paint both panels. An unopened local repository with no remote shows Open and Create & Push |
| `tests.rs` | Protocol tests (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). New `.rs` leaves get a row in this table in the same change set.
