---
title: "src/github/"
description: Catalog of GitHub device-flow OAuth, libsecret, REST/GraphQL noun leaves, repo About GET/PATCH and .git-mgr About cache, PublishNeed classify, GithubSyncNeed / github_sync_plan, create-repo JSON, Create-and-push helpers, and Ctrl+O catalog match copy. Open when changing protocol; not window chrome.
version: "1.1.67"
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
| `chrome.rs` | Account copy (primary-menu GitHub catalog label; **Repository Center** window title `GITHUB_CENTER`; GitHub-tab **Repository Management** `REPOSITORY_MANAGEMENT`; invalid-session toast `GITHUB_SESSION_INVALID_TOAST` (a saved token that cannot be renewed `github_saved_session_is_unrecoverable`, or a presented token GitHub still rejects after one refresh; `github_git_error_is_bad_credentials` does not treat `4010` as `401`; a dropped connection is `github_git_error_is_connection_lost`; **Confirm Push** is `GITHUB_CATALOG_CONFIRM_PUSH`; idle copy is **All commits Pushed**; choice labels are **Local** `CONFLICT_USE_LOCAL` and **Pull** `CONFLICT_USE_PULL`; **Use Both** shows `both_order_icon` (`CONFLICT_ORDER_NEWEST_ICON` / `CONFLICT_ORDER_OLDEST_ICON`) beside **Newest** `CONFLICT_BOTH_NEWEST` and **Oldest** `CONFLICT_BOTH_OLDEST`); **Fix sign-in error** `GITHUB_FIX_SIGN_IN`; Sign in / Sign out; signed out, **Sign in with GitHub** replaces the primary (`repo_panel_view`); GitHub Account off hides that button; `github_clean_account_visible` stays open whenever nothing is left to commit), `github_noreply_identity`, picker match, Ctrl+O catalog button visibility, catalog initial slug (keep / opened worktree / first); local row when the open worktree is not listed (`github_catalog_show_local_row`, **On this computer** / **Local Repository** / **Create & Push**); clean GitHub tab keeps Repository Management open (`github_clean_account_visible`); shared About frame height (`GITHUB_ABOUT_FRAME_PX`), On device / Cloud stored row copy, suffix icon names (`object-select-symbolic` / `folder-download-symbolic`), catalog **Pull / Push** shows for every cloned repository (`github_catalog_pull_push_visible`); list rows light up only when unpublished ahead is greater than zero (`github_catalog_row_push_highlight`); click still uses `github_sync_plan`; catalog primary labels (Checking for updates / Open / Pull; Pull complete; Refresh / Refreshing; view-refresh-symbolic; Pull left conflicts / Resolve conflicts (body names Local Commit Data and Pull Commit Data; **Hunk selection** is `CONFLICT_HUNK_SELECTION`; **Use Local**, **Use Both**, and **Use Pull** are `CONFLICT_USE_LOCAL`, `CONFLICT_USE_BOTH`, and `CONFLICT_USE_PULL`; Result pane combines one marker block at a time); Cannot pull / Stage for commit when dirty (dialog is two thirds of the previous width); `merge_open_followup` sends a dirty open merge with no conflicted files to **Cannot pull**, and a clean one continues **Pull** (`Continue`) instead of an empty **Resolve conflicts** or a commit dialog), clone confirm body (destination only), `PublishNeed` / after-create / name-taken status, Create Name `selection-mode-symbolic` / `action-unavailable-symbolic` marks (taken/invalid copy is icon tooltip), `GithubSyncNeed` / `github_sync_plan` (CreateAndPush / Conflicts / PullDirty / Pull / Push / Idle; account primary paints from this plan; check allow UserAction\|FirstEnter on first cover open, GitHub Center Refresh, and the Repository Management refresh icon; that check may fetch without merging when the tip is not local so Pull N Commits is exact; Pull allow UserConfirm; Stage for commit continue), About network allow (slide-down or catalog select), catalog `ls-remote` allow (one check when a cloned repository is viewed); Pull N Commits / Push N Commits on the details button and the account primary, Create Name GET allow, Refresh missing-remote check (`github_refresh_missing_repo_is_allowed`, `github_refresh_deleted_candidates`; 404 on Refresh or first catalog open), browser URIs, Sign out |
| `panel.rs` | GTK-free repository panel (`repo_panel_view`). Input is repository facts only. Output is the primary button, Open, Clone, Clone & Archive, Sign in, footer, progress, About pencil, and fetch spinner. The same facts produce the same view for Repository Management and Repository Center. Repository Center paints that view from `center_panel.rs` |
| `tests.rs` | Protocol tests (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). New `.rs` leaves get a row in this table in the same change set.
