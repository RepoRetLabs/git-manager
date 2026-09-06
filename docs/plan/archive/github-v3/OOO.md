---
title: "github-v3 — order of operations"
description: Owns the remaining GitHub workspace feature map, QA contracts, and phased order of operations after sign-in and the GitHub pane.
version: "1.0.6"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/workboard.md
  - ../../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-05"
---

# github-v3 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — Sign in explicit; tokens in libsecret; Fetch/Push may use OAuth on HTTPS github.com; GitHub mode enter is not a socket.  
**Predecessor:** [github-v2](../github-v2/OOO.md) (workspace + home; archived).

github-v1 proved identity. github-v2 proved the **pane**. This program fills that pane with GitHub product actions, **permission-ordered**. Later phases stay unnamed in code until they are `active`.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Shipped vs remaining](#2-shipped-vs-remaining)
3. [Feature map](#3-feature-map)
4. [Constraint map](#4-constraint-map)
5. [QA contracts](#5-qa-contracts)
6. [Master order of operations](#6-master-order-of-operations)
7. [Verification](#7-verification)
8. [Docs and CHANGELOG on ship](#8-docs-and-changelog-on-ship)
9. [Risks and rollback](#9-risks-and-rollback)
10. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Remaining GitHub product actions live in the **GitHub workspace** (sidebar + right pane), not a HeaderBar cluster and not `gh`. |
| G2 | First ship **browser compare / open** from local remotes + the current local branch (`UriLauncher`, github.com allowlist). No extra App permission. |
| G3 | Later API features (clone, create, in-app PRs/issues) each name a **permission bump** and an explicit **re-authorize**. |
| G4 | Fixtures a phase ships are **contracts** (qa-rules): same change set. Live github.com is manual, not Domain A/B. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Git **Pull**, ahead-behind, abort merge, rebase | Git, not GitHub API. Separate Git program |
| Embedding `gh`, WebKit, `client_secret`, PKCE/loopback | github-v1 |
| Silent GitHub HTTP on open, timer, FileMonitor, Ctrl+O, or **entering GitHub mode** | SECURITY |
| Replacing GitHub’s full PR/issue product in v1 | In-app list/detail is enough |
| Force-push, merge-via-API without confirm | Trust |
| `MimeType=inode/directory` | Denied |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
UriLauncher only for allowlisted https://github.com/… URLs (T4).
S1 does not call GitHubTransport.
API phases use soup3 + the libsecret token; tests use the injectable transport.
Extra App permissions: user updates the App, then Sign out + Sign in. No silent scope expand.
Tokens stay in libsecret. Fetch/Push stay auth-git2 until S6 (SECURITY same change set).
Tests never open github.com. Tests never write the developer keyring unless skipped.
```

---

## 2. Shipped vs remaining

| Surface | Status |
|---------|--------|
| Sign in / Sign out (device flow, `GET /user`) | **github-v1** shipped |
| GitHub mode above Changes; owns the right pane | **github-v2** S2 shipped |
| Home: signed-out CTA; signed-in login + local `github.com` remote | **github-v2** S3 shipped |
| Open this repo / compare / new PR in the **browser** | **S1** shipped |
| Clone from GitHub into the projects folder | **S2** shipped |
| Create a GitHub repository | **S3** shipped |
| In-app pull requests | **S4** shipped |
| In-app issues | **S5** shipped |
| OAuth token as git HTTPS (Fetch/Push) | **S6** shipped |
| Git Pull / ahead-behind | **Not this program** |

App today: **Account Metadata read-only**. S1 needs nothing more. S2+ do.

---

## 3. Feature map

```text
github-v1  Sign in                         [archived]
github-v2  Pane + home                     [archived]
        │
        ▼
github-v3  Workspace features (this program)
        │
        ├─ S1  Open / compare / new PR in browser   [shipped]
        ├─ S2  List + clone GitHub repos            [shipped]
        ├─ S3  Create GitHub repository             [shipped]
        ├─ S4  In-app pull requests                 [shipped]
        ├─ S5  In-app issues                        [shipped]
        └─ S6  OAuth as git HTTPS                   [shipped]
```

| Phase | In the GitHub workspace | Needs | Must not |
|-------|-------------------------|-------|----------|
| **S1** | Rows/buttons: Open on GitHub; Compare `{branch}` with `{base}`; Open pull request. Right pane can show the same actions. `UriLauncher` only. | Local `GithubRepoRef` (v2); current local branch; base = primary local branch (usually `main`/`master`). No HTTP. | In-app review; invent a default branch via API |
| **S2** | Sidebar: the user’s GitHub repos. Clone into the **projects folder** grant (`git2` clone, explicit confirm). | App permission bump + Sign out/in; soup3 `GET /user/repos`; projects grant | Silent clone; clone outside the grant |
| **S3** | Create repo on github.com; optional `origin` on the open tree or a new folder. | Permission bump + confirm | Force; template hooks |
| **S4** | Sidebar PR list for **this** `owner/repo`; right pane title/body (read). Open in browser still available. | Pull requests read; `GET /repos/…/pulls` | Merge API; silent poll |
| **S5** | Same shell for issues. | Issues read | Replacing github.com |
| **S6** | Fetch/Push may use the OAuth token for **HTTPS** github.com remotes. SSH agent unchanged. | SECURITY rewrite **same change set** as first use | Silent network; replacing SSH |

**Re-authorize rule (S2+):** the maintainer adds the permission on the GitHub App (Device Flow stays on). The user **Sign out** then **Sign in** so the new user-to-server token intersects the new permissions. Do not keep using the old token.

**Compare URL (S1, locked):**

```text
https://github.com/{owner}/{repo}
https://github.com/{owner}/{repo}/compare/{base}...{head}
https://github.com/{owner}/{repo}/compare/{base}...{head}?expand=1
```

`head` is the current local branch (refuse detached/unborn). `base` is `primary_branch` (main, then master, then first listed) — local only.

---

## 4. Constraint map

| Fact | Implication |
|------|-------------|
| GitHub home already paints login + `GithubRepoRef` | S1 adds actions when a remote parses; hide compare/PR if no remote or detached HEAD |
| `UriLauncher` already used for device-flow allowlist | Same host allowlist pattern; path must be this `owner/repo` |
| App is Metadata-only | S1 ships without a permission change |
| `list_remotes` / `primary_branch` are local | S1 must not `GET /repos` for default_branch |
| Projects folder is a user grant | S2 clone jail |
| Fetch/Push are `auth-git2` | S6 is the first token-as-git-HTTPS; SECURITY same set |
| `cargo test` is not Domain A/B | Still required when a phase ships fixtures |

**Surfaces**

| Surface | Paths |
|---------|--------|
| URL helpers | `crates/app/src/github.rs` |
| Chrome | `crates/app/src/window.rs` GitHub home |
| Clone / create | `git.rs` + github.rs (S2/S3) |
| Trust | `SECURITY.md` (S2 network list; S6 secrets) |
| L4 | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` |
| Execution | workboard · this annex |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | This annex; workboard; plan/docs indexes; RULES map; PLAN-CONCEPT §8; README Operator prompts | Product Rust; CHANGELOG user-facing compare; SECURITY rewrite; extra App permissions |
| **S1** | `github.rs` URL builders + allowlist; GitHub home actions; `UriLauncher`; tests T1–T7; L4 | GitHubTransport; `GET /repos`; clone/create/PR API; token to git; WebKit |
| **S2** | `github.rs` `GET /user/repos` parse + clone-URL allowlist; `library.rs` dest jail; `git.rs` clone via `auth-git2` (no OAuth token); GitHub sidebar list + Refresh + confirm; tests T8–T10; L4 + SECURITY | Token as git HTTPS; silent list/clone on open/timer/mode enter; clone outside the grant; live github.com in tests; create-repo; in-app PRs |
| **S3** | `github.rs` create body/parse/error + POST JSON bearer; `git.rs` add origin (no overwrite); GitHub Create dialog; tests T11–T12; L4 + SECURITY | Token as git HTTPS; force origin; `auto_init` / templates; silent create; live github.com in tests; in-app PRs |
| **S4** | `github.rs` `GET /repos/…/pulls` parse + `/pull/{n}` allowlist; GitHub sidebar PR list + detail; tests T13–T14; L4 + SECURITY | Merge API; silent poll/timer/mode-enter; issues; token as git; live github.com in tests |
| **S5** | `github.rs` `GET /repos/…/issues` parse + `/issues/{n}` allowlist; skip PR items; GitHub sidebar issue list + detail; tests T15; L4 + SECURITY | Replacing github.com; silent poll/timer/mode-enter; token as git; live github.com in tests |
| **S6** | `github.rs` HTTPS-only OAuth git-auth helper + T16–T17; `git.rs` Fetch/Push optional `HttpsPlaintextAuth`; `window.rs` load libsecret token on those actions; SECURITY Accounts/Network/Secrets rewrite; L4 | Silent fetch/push; token in remote URL/git config/logs; replacing SSH; live github.com in tests |

---

## 5. QA contracts

`cargo test` is **not** Domain A/B. It **is** a product fixture check. Helpers and tests **ship in the same change set**. Python: **skip**. Do not open `github.com` in tests.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `github_repo_page_url(ref)` → `https://github.com/{owner}/{repo}` (no `.git`, no trailing slash) | S1 | unit |
| T2 | `github_compare_url(ref, base, head)` → `https://github.com/{owner}/{repo}/compare/{base}...{head}` with branch names percent-encoded | S1 | unit |
| T3 | `github_new_pull_request_url` is the compare URL plus `?expand=1` | S1 | unit |
| T4 | Launcher helper allows only `https://github.com/{owner}/{repo}` and the compare/PR paths for **that** ref. Other hosts, `http://`, extra query except `expand=1`, or a different owner/repo are error and must not launch | S1 | unit |
| T5 | Missing `GithubRepoRef`, empty branch, or detached/unborn → no URL (error); chrome hides or disables the action | S1 | unit |
| T6 | URL builders and home paint do not call `GitHubTransport` (`github_mode_enter_uses_transport` stays false) | S1 | unit |
| T7 | Signed-out **with** a local github.com remote still gets Open/Compare (browser; no token). Signed-out **without** a remote: Sign in CTA only (v2) | S1 | unit |
| T8 | `GET /user/repos` JSON parse: name, owner.login, clone_url, private; missing field is error | S2 | unit |
| T9 | Clone destination must canonicalize under the projects grant; outside is refused | S2 | unit |
| T10 | Clone is explicit confirm; not on open, timer, or mode enter | S2 | unit |
| T11 | Create-repo JSON parse / error body; confirmed; no force | S3 | unit |
| T12 | Optional `origin` URL after create is the github.com HTTPS URL; no token in git config | S3 | unit |
| T13 | PR list JSON: number, title, html_url, draft; `html_url` must pass T4-style allowlist | S4 | unit |
| T14 | PR list is explicit refresh (or first enter of the PR row), not a timer | S4 | unit |
| T15 | Issue list JSON: number, title, html_url, state; allowlisted `html_url` | S5 | unit |
| T16 | HTTPS git with OAuth: token never in Debug/logs; SECURITY Accounts/Network/Secrets rewritten in the same change set | S6 | unit |
| T17 | Fetch/Push remain explicit after S6; SSH agent still works without the OAuth token | S6 | unit |

T8–T17 are **named** now so the remaining set is testable. Fill fixture shapes when that phase is `active`. Do not implement them in S1.

Manual (not Domain A/B), after S1:

1. Open a repo whose `origin` is github.com. GitHub pane: Open on GitHub loads the repo.  
2. On a feature branch, Compare opens `…/compare/{base}...{head}`. Open pull request adds `?expand=1`.  
3. Detached HEAD: compare/PR disabled.  
4. No github.com remote: those actions absent; signed-out CTA unchanged.  
5. Entering GitHub mode still does not contact api.github.com.

Manual, after S2:

1. On the GitHub App, add Repository **Metadata (read)**. Sign out, then Sign in.  
2. GitHub pane: Refresh lists repositories. Entering the mode still does not list.  
3. Clone confirms into `{projects-folder}/{name}` and opens the worktree.  
4. No projects folder: clone is refused with honest copy. Destination outside the grant is refused.  
5. Signed-out: no list. Private clone uses the Git credential helper / SSH agent, not the OAuth token.

Manual, after S3:

1. On the GitHub App, add Repository **Administration (write)**. Sign out, then Sign in.  
2. GitHub pane: Create repository. Confirm. Entering the mode still does not POST.  
3. Open tree with no origin: optional “Set origin on this repository”. Existing origin is not replaced.  
4. Or create an empty folder under the projects grant with that origin.  
5. `git remote -v` / the remotes list shows `https://github.com/…` with no token.

Manual, after S4:

1. On the GitHub App, add Pull requests **read**. Sign out, then Sign in.  
2. Open a github.com repo. GitHub pane: Refresh pull requests lists open PRs. Entering the mode still does not list.  
3. Select a row: right pane shows title and body. Open in browser loads `…/pull/{n}`.  
4. No github.com remote: PR list absent. Signed-out: no list.

Manual, after S5:

1. On the GitHub App, add Issues **read**. Sign out, then Sign in.  
2. Open a github.com repo. GitHub pane: Refresh issues lists open issues (not PRs). Entering the mode still does not list.  
3. Select a row: right pane shows title and body. Open in browser loads `…/issues/{n}`.  
4. No github.com remote: issue list absent. Signed-out: no list.

Manual, after S6:

1. On the GitHub App, add Contents **read/write**. Sign out, then Sign in.  
2. HTTPS github.com remote: Fetch/Push as signed-in user. `git remote -v` still has no token.  
3. SSH github.com remote: Fetch/Push still uses the SSH agent without the OAuth token.  
4. Signed out: HTTPS Fetch/Push still uses the Git credential helper (no OAuth).  
5. Fetch/Push still do not run on open, timer, or GitHub mode enter.

---

## 6. Master order of operations

```text
github-v2 complete        [archive `88ab15e`]
        │
        ▼
S0 Register annex + remaining feature map + QA T1–T17
   → board Optional annex points here
        │
        ▼
S1 Open / compare / new PR in the browser
   → T1–T7; UriLauncher; L4
        │
        ▼
S2 Clone from GitHub (list + grant jail)
   → T8–T10; permission bump + re-authorize
        │
        ▼
S3 Create GitHub repository
   → T11–T12
        │
        ▼
S4 In-app pull requests
   → T13–T14
        │
        ▼
S5 In-app issues
   → T15
        │
        ▼
S6 OAuth token as git HTTPS
   → T16–T17; SECURITY rewrite
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Plan | Named QA + permission order before widgets or API | Annex linked; S1 brief filled |
| **S1** | Browser | Uses v2 remotes; no App change; unblocks “open this on GitHub” | T1–T7; L4; gates |
| **S2** | Clone | First extra permission; needs grant + git2 clone | T8–T10; re-authorize documented |
| **S3** | Create | Same permission family as clone; confirmed write | T11–T12 |
| **S4** | PRs | Needs Pull requests permission; in-app after browser PR exists | T13–T14 |
| **S5** | Issues | Same chrome as PRs | T15 |
| **S6** | Git HTTPS | Trust rewrite last so S1–S5 never feed the token to git | T16–T17 |

Tracker: **[s6.md](./s6.md)**.

### Active phase brief

S0 is **`done`** (`da1cf4c`). S1 is **`done`** (`fc51ccb`). S2 is **`done`** (`b9c214f`). S3 is **`done`** (`2ee6123`). S4 is **`done`** (`1eaaae2`). S5 is **`done`** (`e09c090`). S6 is **`done`** this change set.

### S1

| Field | Value |
|-------|--------|
| **Current state** | GitHub home shows login + local github.com remote (or none). No Open/Compare/PR actions. |
| **Issue** | G2: users need to open the repo, compare the current branch, and start a PR in the browser without extra App permissions. |
| **Fix** | URL builders T1–T3; allowlist T4; hide when T5; GitHub home buttons (Open on GitHub, Compare, Open pull request); `UriLauncher`; L4. No soup. |
| **Allow** | `crates/app/src/github.rs` URL helpers + tests; `window.rs` GitHub home actions; CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)`; this annex; workboard |
| **Deny** | `GitHubTransport`; `GET /repos`; clone/create; in-app PR/issue lists; feeding token to `auth-git2`; WebKit; extra App permissions; live github.com in tests |
| **Exit** | T1–T7; T6 still false for transport; L4; `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S2

| Field | Value |
|-------|--------|
| **Current state** | Browser Open/Compare/PR ship. GitHub home has no repo list. Clone is not in-app. App is Account Metadata only. |
| **Issue** | List + clone need `GET /user/repos`, a projects-grant jail, and an explicit confirm. Extra App permission + re-authorize. |
| **Fix** | Parse T8; dest jail T9; clone only on UserConfirm T10. Sidebar list + Refresh (not on mode enter). Confirm dialog. `git2` clone via `auth-git2` (credential helper / SSH agent; no OAuth token). Folder is `{grant}/{name}`. Permission: Repository **Metadata (read)**; user Sign out then Sign in. L4 + SECURITY. |
| **Allow** | `crates/app/src/github.rs` list parse + clone-URL allowlist + T8/T10; `library.rs` dest jail T9; `git.rs` `clone_repository`; `window.rs` list + Refresh + confirm; CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY; this annex; workboard |
| **Deny** | OAuth token as git HTTPS (S6); silent list/clone on open, timer, FileMonitor, or mode enter; clone outside the grant; live github.com in tests; create-repo (S3); in-app PRs/issues; WebKit; `client_secret` |
| **Exit** | T8–T10; `github_mode_enter_uses_transport` still false; L4 + SECURITY; `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S3

| Field | Value |
|-------|--------|
| **Current state** | List + clone ship. Create on github.com is not in-app. App still lacks Administration write. |
| **Issue** | Users need a confirmed create (`POST /user/repos`) and an optional local `origin` without putting the OAuth token in git config. |
| **Fix** | Create JSON body (`name`, `private`, `auto_init: false`, no force) + parse/error T11. Confirm dialog. Optional origin on the open tree (refused if `origin` exists) or a new empty folder under the grant. Origin URL is allowlisted github.com HTTPS (T12). Permission: Repository **Administration (write)**; Sign out then Sign in. L4 + SECURITY. |
| **Allow** | `github.rs` create body/parse/error + `post_json_bearer` + T11; `git.rs` `add_origin` (no overwrite) + T12; `window.rs` Create dialog; CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY; this annex; workboard |
| **Deny** | OAuth token as git HTTPS (S6); force-replace origin; GitHub `auto_init` / gitignore templates / git template hooks; silent create on open/timer/mode enter; live github.com in tests; in-app PRs (S4); WebKit; `client_secret` |
| **Exit** | T11–T12; `github_mode_enter_uses_transport` still false; L4 + SECURITY; `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S4

| Field | Value |
|-------|--------|
| **Current state** | Browser Open pull request and create ship. No in-app PR list or body. |
| **Issue** | Users need a read-only list of PRs for **this** `owner/repo` plus title/body, without merge or a timer. |
| **Fix** | `GET /repos/{owner}/{repo}/pulls` parse T13 (`number`, `title`, `html_url`, `draft`; `html_url` allowlisted `/pull/{n}`). List on Refresh or first enter of the PR row (T14), not mode enter. Right pane title/body; Open in browser. Permission: Pull requests **read**; Sign out then Sign in. L4 + SECURITY. |
| **Allow** | `github.rs` pulls URL/parse/allowlist + T13–T14; `window.rs` PR sidebar + detail + UriLauncher; CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY; this annex; workboard |
| **Deny** | Merge API; silent poll, timer, or mode-enter list; issues (S5); token as git HTTPS; live github.com in tests; WebKit; `client_secret` |
| **Exit** | T13–T14; `github_mode_enter_uses_transport` still false; L4 + SECURITY; `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S5

| Field | Value |
|-------|--------|
| **Current state** | In-app PRs ship. No issue list. |
| **Issue** | Users need a read-only list of issues for **this** `owner/repo`, same shell as PRs, without replacing github.com. |
| **Fix** | `GET /repos/{owner}/{repo}/issues` parse T15 (`number`, `title`, `html_url`, `state`; skip `pull_request` items; `html_url` allowlisted `/issues/{n}`). List on Refresh or first enter, not mode enter. Right pane title/body; Open in browser. Permission: Issues **read**; Sign out then Sign in. L4 + SECURITY. |
| **Allow** | `github.rs` issues URL/parse/allowlist + T15; `window.rs` issue sidebar + detail + UriLauncher; CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY; this annex; workboard |
| **Deny** | Replacing github.com; silent poll, timer, or mode-enter list; token as git HTTPS; live github.com in tests; WebKit; `client_secret` |
| **Exit** | T15; `github_mode_enter_uses_transport` still false; L4 + SECURITY; `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S6

| Field | Value |
|-------|--------|
| **Current state** | Fetch/Push may use the libsecret OAuth token for HTTPS github.com remotes (`x-access-token`, not git config). SSH remotes still use the SSH agent. Clone still does not use the token. |
| **Issue** | HTTPS github.com remotes have no signed-in token path; users must use a helper or SSH. |
| **Fix** | For **HTTPS** github.com remotes only, explicit Fetch/Push may pass the libsecret access token to `auth-git2` as `x-access-token` (not written to git config). SSH remotes ignore the token. Token Debug/Display redacted (T16). Fetch/Push stay menu actions (T17). Permission: Contents **read/write** for git HTTPS; Sign out then Sign in. SECURITY Accounts/Network/Secrets rewritten. |
| **Allow** | `github.rs` `github_https_git_auth` + T16–T17; `git.rs` `HttpsPlaintextAuth` + Fetch/Push optional creds; `window.rs` load token on Fetch/Push; CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY rewrite; this annex; workboard |
| **Deny** | Silent fetch/push on open/timer/mode enter; token in remote URL or git config; replacing SSH; writing token to GSettings/logs; live github.com in tests; WebKit; `client_secret` |
| **Exit** | T16–T17; SECURITY rewrite; L4; `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 7. Verification

Declared Domain B/A from inventory. Python: skip.

| Phase | Declared gates / checks |
|-------|-------------------------|
| **S0** | Author checklist; relative links; board Optional annex; no product Rust |
| **S1** | `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` (T1–T7) |
| **S2–S6** | Same Domain B/A + that phase’s T-ids; SECURITY author checklist when network/secrets change |

Do not claim complete if a **declared** gate was skipped or failed.

---

## 8. Docs and CHANGELOG on ship

| Phase | L4 / CHANGELOG |
|-------|----------------|
| S0 | PLAN-CONCEPT §8 pointer only; no user-facing CHANGELOG list claim |
| S1 | CHANGELOG + README + PLAN-CONCEPT + `git-mgr(1)`: Open / Compare / Open pull request |
| S2 | CHANGELOG + README + SECURITY (explicit clone HTTP) + projects-grant copy |
| S3 | CHANGELOG + README + confirmed create |
| S4–S5 | CHANGELOG + README; SECURITY if new endpoints |
| S6 | SECURITY Accounts / Network / Secrets **same change set**; CHANGELOG |

---

## 9. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Scope into a full GitHub client | Non-goals; one allow list per phase |
| Fake compare URL (phishing) | T4 allowlist; never launch a host GitHub did not own |
| Default branch wrong | S1 uses local `primary_branch` only; honest if missing |
| Permission bump forgotten | S2+ blocked until re-authorize is in the phase brief |
| Token leaks into git config on create/clone | T12; remote URL has no userinfo |
| S6 SECURITY drift | Same change set as first HTTPS use of the OAuth token |
| Pull parked on GitHub pane | Non-goal; Git program |

Rollback: S1 unused if buttons never ship. S2+ unused if permissions never added.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.6 | S6: OAuth as git HTTPS for Fetch/Push + T16–T17 (2026-09-05) |
| 1.0.5 | S5: in-app issue list + title/body + T15 (2026-09-05) |
| 1.0.4 | S4: in-app PR list + title/body + T13–T14 (2026-09-05) |
| 1.0.3 | S3: confirmed create + optional origin + T11–T12 (2026-09-05) |
| 1.0.2 | S2: list + clone into the projects grant + T8–T10 (2026-09-05) |
| 1.0.1 | S1: browser Open / Compare / Open pull request + T1–T7 (2026-09-05) |
| 1.0.0 | S0: remaining GitHub feature map + QA T1–T17; S1 next (browser compare) (2026-09-05) |
