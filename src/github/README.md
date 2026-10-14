---
title: "src/github/"
description: Catalog of GitHub device-flow OAuth, libsecret, REST/GraphQL leaves, About cache, sync plans, create-repo, Create-and-push, catalog copy, and clone_url (test-only). Not window chrome.
version: "1.1.80"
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
last_updated: "2026-10-14"
---

# src/github/

GitHub protocol. No sockets except through injected `GitHubTransport`. Continuity: [continuity.md](../../docs/project_build/continuity.md). Callers still use `crate::github::*`.

**Related:** [files.md](../../kit/rules/files.md) · [continuity.md](../../docs/project_build/continuity.md) · [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Error, transport/token traits (`PATCH` JSON bearer), device/token types; re-exports leaves |
| `oauth.rs` | Device flow, `GitHubClient`, `Soup3Transport`, JSON helpers |
| `session.rs` | Refresh of an expired GitHub access token on an explicit action. |
| `secret.rs` | `LibsecretTokenStore` and `MemoryTokenStore` |
| `repo.rs` | List/merge user, installation, and GraphQL private repos; optional `pushed_at` Unix seconds |
| `about.rs` | Account About: `GET` / `PATCH /repos/…` description, Stars / Watching (`subscribers_count`) / Forks; Create Name exists (`GET` 200 vs 404) |
| `cache.rs` | Worktree cache of GitHub About and the signed-in catalog. Tokens stay out. |
| `pull.rs` | Open pull-request list/parse |
| `issue.rs` | Open issue list/parse (skips pull_request items) |
| `clone.rs` | Allowlisted clone URL, create-repo POST (`description` when non-empty, `auto_init: false`), origin URL |
| `clone_url.rs` | Clone line parser (HTTPS github.com only), anonymous public check, `anonymous_about`, `AnonymousSoup3Lookup` (no credentials), L171 error line. The cfg(test) gate names step 11 |
| `chrome.rs` | Account copy, publish-name marks, and Create Name GET allow (`UserConfirm`) |
| `panel.rs` | GTK-free panel view. Same facts paint both panels. Pull & Push when behind and ahead. Open Link dims a missing link. Archive follows archive state, not the label. Open to Commit when the tree is dirty and nothing is to sync |
| `tests.rs` | Protocol tests (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). New `.rs` leaves get a row in this table in the same change set.
