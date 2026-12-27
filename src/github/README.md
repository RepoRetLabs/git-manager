---
title: "src/github/"
description: Catalog of GitHub device-flow OAuth, REST/GraphQL leaves, About cache, sync plan and graph facts, repository path facts, create-repo, catalog copy, and clone URL checks. Linux adapters are not this folder.
version: "1.1.92"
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
last_updated: "2026-12-26"
---

# src/github/

GitHub protocol. No sockets except through injected `GitHubTransport`. libsecret, libsoup, and GSettings adapters are the [Linux host](../host/linux/common/github/README.md). Continuity: [continuity.md](../../docs/project_build/continuity.md). Protocol callers use `crate::github::*`.

**Related:** [files.md](../../kit/rules/files.md) · [continuity.md](../../docs/project_build/continuity.md) · [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Error, transport/token traits (`PATCH` JSON bearer), device/token types; re-exports leaves |
| `oauth.rs` | Device flow (`scope=repo`), `GitHubClient`, and the form and JSON parsers |
| `session.rs` | Refresh of an expired GitHub access token on an explicit action. |
| `secret.rs` | `MemoryTokenStore` and the token JSON codec |
| `repo.rs` | List/merge user and GraphQL private repos; optional `pushed_at` Unix seconds; `can_push` from `permissions.push` or viewer permission WRITE, MAINTAIN, or ADMIN |
| `repo_path.rs` | Worktree path to a GitHub owner and name. No widgets and no token store |
| `sync_graph.rs` | One sync graph, section and composer visibility, and discard and stash copy. No widgets |
| `sync_plan.rs` | After a landed pull, push or stop. Success toast names the repository. No GTK |
| `about.rs` | Account About: `GET` / `PATCH /repos/…` description, Stars / Watching (`subscribers_count`) / Forks, and live `can_push` from that body; Create Name exists (`GET` 200 vs 404). The About cache does not store `can_push` |
| `cache.rs` | Worktree cache of GitHub About and the signed-in catalog. Tokens stay out. |
| `pull.rs` | Open pull-request list/parse |
| `issue.rs` | Open issue list/parse (skips pull_request items) |
| `clone.rs` | Allowlisted clone URL, create-repo POST (`description` when non-empty, `auto_init: false`), origin URL |
| `clone_url.rs` | Clone line parser, anonymous about, and the public check. No credentials |
| `month.rs` | Anonymous commit days for one month on the default branch. A snapshot page also keeps the commit id and subject. The calendar keeps that view. Nothing is written under `.git-mgr/github/` |
| `day.rs` | Anonymous commits for one chosen day on the default branch. The subject, the message, and the commit id stay in the open calendar. Nothing is written under `.git-mgr/github/` |
| `chrome.rs` | Account copy, publish-name marks, Create Name GET allow (`UserConfirm`), and Repository Center owner grouping (signed-in login first) |
| `panel.rs` | GTK-free panel view. Same facts paint both panels. Pull & Push when behind and ahead. Open Link dims a missing link. Archive follows archive state, not the label. Open to Commit when the tree is dirty and nothing is to sync |
| `tests.rs` | Protocol tests (`MemoryTokenStore`, `MockTransport`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). New `.rs` leaves get a row in this table in the same change set.

## Document history

| Version | Notes |
|---------|--------|
| 1.1.92 | A snapshot month page keeps the commit id and subject, so a date does not ask for that day again (2026-12-26) |
| 1.1.91 | Choosing a day asks for that day's commits on the default branch. The calendar keeps the message (2026-12-26) |
| 1.1.90 | The clone calendar asks which days in one month have a commit. That view is not cached (2026-12-26) |
| 1.1.89 | Sign-in is the built-in OAuth App client ID. Repository listing does not call GitHub App installations (2026-12-21) |
| 1.1.88 | Repository Center owner grouping: signed-in login first, then other owners by name (2026-12-06) |
| 1.1.87 | Device-code sign-in requests the OAuth App `repo` scope (2026-12-06) |
| 1.1.86 | Live About parse records push permission; the About cache does not (2026-12-06) |
| 1.1.85 | Repository list rows record whether the signed-in account can push (2026-12-06) |
| 1.1.84 | Sync plan, sync graph, and repository path facts. No widgets (2026-10-24) |
| 1.1.83 | libsecret, libsoup, and GSettings adapters moved to the Linux host (2026-10-24) |
