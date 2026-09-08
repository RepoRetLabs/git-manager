---
title: Git Manager Security
description: Privacy-first trust boundary: optional GitHub Sign in (device flow) stores OAuth tokens in libsecret, no app password store, explicit Fetch/Push (Push fetches first; HTTPS github.com may use the OAuth token), optional Pull from a Push pause, clone from the GitHub pane or Ctrl+O, create, PR list, issue list, confirmed worktree file-tree writes jailed off `.git` (including Rename), editor Save as an explicit jailed overwrite (not autosave), editor Discard that restores the buffer without writing disk, Find/Replace that stays in the buffer until Save, and Repository markdown Preview as GTK widgets (not WebKit).
version: "0.1.49"
status: current
audience:
  - security
  - developers
doc_type: security
related:
  - README.md
  - docs/concept/PLAN-CONCEPT.md
  - kit/rules/security.md
  - kit/RULES.md
  - docs/gnome-app-wrapper/README.md
  - certification/README.md
last_updated: "2026-09-07"
---

# Git Manager — Security & Execution Notes

Privacy-first **local** Git history viewer on Debian 13. GitHub sign-in is optional and an explicit primary-menu action; OAuth access and refresh tokens live in **libsecret** only. The application does **not** keep an app-side password store. Opening a repository, walking history, and live UI refresh do **not** use the network. **Fetch** and **Push** are explicit menu actions using `auth-git2`. **Push** fetches the default remote first, then compares HEAD to the upstream tip; it pushes only when that cannot overwrite remote commits. If origin has moved, Push **pauses** and may **Pull** (merge upstream into HEAD; no rebase; no force). Pull does not auto-push. For **HTTPS** github.com remotes Fetch/Push may use the signed-in libsecret access token as `x-access-token` for that call only (never written to git config or the remote URL). SSH remotes still use the SSH agent without the OAuth token. Signed-out HTTPS still uses the Git credential helper. **Restore** is an explicit, confirmed move of **one local branch** to a selected commit. If that branch is HEAD, it is a hard reset (worktree follows). Other branches are not changed. **Commit** (Changes) is an explicit, confirmed write of the staged index as one new commit on the current local branch (a merge commit when `MERGE_HEAD` is set). **Conflict resolution** (helper under Commits) is an explicit, confirmed write of a resolved file plus the index. It does not run repo hooks. The **Repository** tab may **create**, **delete** (confirmed), **copy/paste**, or **drop** files in the open worktree; dest paths outside the worktree or under `.git` are refused. A tree **right-click** menu offers those same actions plus **Rename** (F2; same-folder `fs::rename`; not a separate write path). Copies are bytes (no smudge/clean, no hooks). **Editor Save** (Ctrl+S or the save icon) is an explicit jailed overwrite of worktree bytes for the open text file (never `.git`, no hooks/smudge/clean). It is not autosave. **Editor Discard** (discard icon) restores the buffer to the last loaded or saved bytes and does not write disk. **Find/Replace** (Ctrl+F / Ctrl+H) edits the buffer only and does not write disk. **Initiate Git** is an explicit dialog that creates `.git` in a first-level folder under the projects grant and writes **local** `user.name` / `user.email` only (no template hooks, no initial commit, no global gitconfig). The Tools pane **terminal** is an explicit user-opened VTE PTY (`$SHELL` in the worktree); the app does not run hooks to start it.

**Package version:** 0.1.0  
**Runtime:** Linux (Debian 13), current-user GTK 4 + libadwaita process (planned)  
**Related:** [README.md](./README.md) · [PLAN-CONCEPT.md](./docs/concept/PLAN-CONCEPT.md) · [kit security](./kit/rules/security.md) · [certification](./certification/README.md)

Inventory and SAST: [kit/rules/security.md](./kit/rules/security.md). Product trust lives **here** — do not reprint the kit SAST catalog.

---

## Privacy first

Local history viewer. Nothing phones home.

| Promise | Status |
|---------|--------|
| **Telemetry / analytics** | None |
| **Phone-home** | None. No update pings, usage beacons, or vendor endpoints |
| **Accounts / identity** | Optional GitHub login via OAuth device flow. **Sign in with GitHub** is always in the primary menu (it does not run on startup or repo open). If no public GitHub App client ID is stored, Sign in asks for it (also Preferences → Library). After success, `GET /user` verifies the login. Listing repositories needs the GitHub App **installed** on the account (or org) plus Repository **Metadata (read)**; creating a repository needs Repository **Administration (write)**; listing pull requests needs Pull requests **read**; listing issues needs Issues **read**; Fetch/Push over HTTPS github.com needs Contents **read/write**. The user Sign out then Sign in after a permission bump. GSettings `github-login` is a **public login string** (empty = signed out). GSettings `github-client-id` is a **public** GitHub App client ID (`Iv1.…`), never a token. Sign out wipes the libsecret item and the login string locally (no GitHub revoke API). Initiate Git prompts for Name and Email (Git `user.name` / `user.email`) and may remember those strings in GSettings for autofill. Not passwords, tokens, or keys |
| **Crash relays** | None |
| **Remote config** | None. Behavior is local (GSettings / XDG when those exist) |
| **Runtime CDN** | Forbidden |
| **User-repo contents** | Shown only on this machine. Never uploaded, logged to a vendor, or copied into this project’s git |

Working application ID is `io.github.gitmanager.GitManager` (replace when a real GitHub/GitLab owner exists; never `org.gnome.*`). GSettings path `/io/github/gitmanager/GitManager/` and XDG still hold **paths and UI state** (style, display line numbers, wrap, line-change-only, recent repository **paths**, optional **projects folder** path, optional Git **name** and **email** strings for Initiate Git autofill, optional GitHub **login** string, optional public GitHub App **client ID**), never secrets, diffs, or file contents.

---

## Trust boundary

| Area | Behavior |
|------|----------|
| **Privilege** | Current user only. No setuid, polkit, or installer elevation in this tree. |
| **Network** | Opening a repo, listing local branches, walking commits, diffs, live `GFileMonitor` refresh, library needs-work hints, Changes status idle, and **opening the GitHub sidebar mode** **must not** open sockets. GitHub mode paints the public login string and local `github.com` remotes only. GitHub OAuth (device code, poll, `GET /user`, refresh) is explicit only — **not** on open, timer, FileMonitor, Ctrl+O, or entering GitHub mode. **Refresh repositories** is an explicit GitHub-pane action or the first **expand** of the Ctrl+O GitHub group when the in-memory list is empty (not on opening Ctrl+O, not on mode enter). It calls `GET /user/repos` (`visibility=all` and `visibility=private`) and merges `GET /user/installations` plus `GET /user/installations/{id}/repositories` and GraphQL `viewer.repositories(privacy:PRIVATE)` so GitHub App user tokens still include private repositories the App is installed on. REST rows may omit `clone_url`; the app synthesizes the github.com HTTPS URL from owner/name and skips one bad row instead of dropping the page. Extra list endpoints fail open. The app does not mint installation tokens (no JWT / App private key). Private repositories need the App **installed** on the account (not only authorized by Sign in) with Metadata (read) and **All repositories** (or each private repo selected). When a refresh returns no private rows, the GitHub pane keeps that hint and **Refresh** may launch the allowlisted `https://github.com/settings/apps` page (exact URL only). Opening Ctrl+O does not read local remotes and does not contact GitHub. Expanding the (collapsed) GitHub group lists the same cached GitHub repositories as the GitHub pane (including private) and may then read **local** remotes (no fetch) to badge matches. **Clone** is an explicit confirmed `git2` clone via `auth-git2` (credential helper / SSH agent) into the projects-folder grant from the GitHub pane or that Ctrl+O group; it does **not** use the GitHub OAuth token. **Create repository** is an explicit confirmed `POST /user/repos` (empty; no README / `auto_init`). Optional `origin` is the github.com HTTPS URL with no token in git config; an existing origin is not replaced. **Refresh pull requests** (`GET /repos/{owner}/{repo}/pulls`) is an explicit GitHub-pane action or first click on the Pull requests heading (not on mode enter, not a timer). There is no merge API. **Refresh issues** (`GET /repos/{owner}/{repo}/issues`) is the same shell for issues (pull-request items omitted; not on mode enter, not a timer). **Fetch** and **Push** are explicit menu actions only (`auth-git2`). **Push** fetches the default remote before it compares or pushes. If the upstream tip is not an ancestor of HEAD, Push does not push; it pauses with **Pull** or **Cancel**. **Pull** is an explicit merge of the tracking tip into HEAD (fast-forward or a merge commit; no rebase). A conflicted merge leaves `MERGE_HEAD` for the Changes helper. Pull does not push. For HTTPS github.com remotes Fetch/Push may pass the libsecret OAuth access token as `x-access-token` for that call (never written into the remote URL or git config). SSH remotes use the SSH agent without the token. Signed-out HTTPS still uses the Git credential helper. They do not run on open, on a timer, from FileMonitor, or from the projects library. |
| **Secrets / identity** | **Never** store passwords, tokens, passphrases, or keys in GSettings, XDG, or logs. The app **may** write GitHub OAuth access and refresh tokens to libsecret under schema `io.github.gitmanager.GitManager` with attributes `service=github`, `host=github.com`, `kind=oauth`. There is no `client_secret` in the app. GSettings `github-login` is a public login string. GSettings `github-client-id` is a public GitHub App client ID. GSettings `git-user-name` / `git-user-email` are Git identity **strings** for Initiate Git autofill, not credentials. Fetch/push use `auth-git2`: for HTTPS github.com remotes, an in-memory `x-access-token` from libsecret when signed in; otherwise SSH agent, SSH keys (optional passphrase prompt via Git askpass/terminal), or the configured Git credential helper. The token is never written to git config, remote URLs, GSettings, or logs. libsecret also remains Git’s helper backend. |
| **Writes** | Browse is read-only. **Restore** is a user-confirmed move of one local branch to the selected commit (later commits on that branch discarded). If the branch is HEAD, the worktree is hard-reset; otherwise only that ref moves. Other branches are not changed. **Commit** is a user-confirmed creation of one commit from the staged index on the current local branch (or the first commit if HEAD is unborn; a two-parent merge commit when `MERGE_HEAD` is set). Detached HEAD, an empty message, nothing staged, a missing Git identity, and a conflicted index are refused. **Conflict resolution** is a user-confirmed write of result bytes to the worktree and index (`add_frombuffer`, conflict dropped). Staging and resolution copy bytes as data (no smudge/clean). **Repository tree** create and delete are explicit (delete is confirmed). Copy/paste and drag-drop **copy** bytes into a dest that must canonicalize inside the open worktree and must not be `.git` or under it. The tree **right-click** menu calls those same helpers (not a new write). **Rename** is a user-confirmed same-folder `fs::rename` (never `.git`; existing dest refused; no hooks). Name `..` / `.git` and dest-inside-source are refused. No smudge/clean. **Editor Save** is an explicit jailed overwrite of worktree file bytes (Ctrl+S or the save icon; never `.git`; no hooks, smudge, or clean). Not autosave. **Editor Discard** restores the buffer to the last loaded or saved bytes (no disk write). **Find/Replace** edits the buffer only; Save remains the write. **Initiate Git** is a user-confirmed `git2` init in a first-level folder under the projects grant: `.git` plus **local** `user.name` / `user.email`, no template hooks, no initial commit, no write to `~/.gitconfig`. Paths outside the grant and folders that already have `.git` are refused. **Clone** is a user-confirmed `git2` clone into `{projects-folder}/{name}` (first-level child only; outside the grant is refused; existing dest is refused), from the GitHub pane or the Ctrl+O GitHub group. Checkout disables smudge/clean. The origin URL is the allowlisted github.com HTTPS URL (no token in git config). **Create repository** is a user-confirmed GitHub create; optional local `origin` or empty folder under the grant uses the same HTTPS URL (no token; no force overwrite of origin; no git template hooks). **Push** fetches, then updates a remote branch after confirm when HEAD is ahead (no force). **Pull** (from a Push pause) merges the upstream tracking tip into HEAD after confirm; a dirty or conflicted worktree is refused; a conflicted merge is resolved in Commits then committed. Pull does not push. No silent reset, commit, checkout, fetch, push, pull, clone, create, or init; no amend; no hook execution. |
| **Open file** | Explicit After-bar **Open** launches the desktop default handler for the **worktree** path of the selected file. It does not write commit blobs to disk or run repo hooks. |
| **Tools terminal** | Explicit user action (F4 / Ctrl+] / Ctrl+Shift+T / New tab) spawns a distro **VTE** PTY with `$SHELL` (else `/bin/bash`) and cwd the open worktree. Switching to another worktree while Tools tabs already exist may spawn one tab for the new tree (same PTY rules). Tabs for other worktrees stay parked until that tree is opened again. The app does not execute repo hooks, smudge/clean, or `.git` scripts to start the shell. Close Repository destroys remaining PTYs (visible and parked). The user’s shell may write files or open sockets; that is the user’s process, not silent app network. No spawn when no repository is open. |
| **Untrusted content** | Commit messages, file before/after text, conflict ours/theirs/result text, and Repository **markdown preview** are **data**. Render in GtkSourceView or GTK labels/widgets — **not WebKit**. A fence **Copy** control puts that fence’s text on the clipboard on click. Preview **link** clicks may scroll to a heading, open a jailed worktree file, or launch `http(s)` / `mailto:` with the desktop handler; they never navigate a webview or run `javascript:` / `data:`. A `.git` **gitdir file** is read as text and resolved to a worktree; it is never executed or sourced. Never execute hooks, smudge/clean filters, mergetool, or `.git/` scripts to show or apply Git. |
| **Projects folder** | Optional GSettings path (`projects-folder`). A **user grant** for where the in-app library looks. Listing uses `stat` of `.git` only (no gitdir parse). Opening Ctrl+O does not open git2 remotes. Expanding the GitHub group may read **local** remotes (no fetch) to badge matches and to hide cloned slugs. Open-from-library resolves then refuses a worktree or gitdir target whose canonical path is outside the grant. Initiate Git uses the same prefix jail. Needs-work badges use local `load_status` on **visible** rows; monitors do not fetch. Empty means no grant yet. Path only. It is **not** a sandbox, kernel confinement, or a substitute for Open / Files. Open, CLI, and Files can still open a repository outside this folder. |

Kit baseline for privilege / network / secrets: [security.md](./kit/rules/security.md#security-baseline). Distro shared libraries (libgit2, GTK) receive Debian security updates — [debian-os-policy.md](./docs/resources/debian-os-policy.md).

---

## Unacceptable patterns

| Pattern | Why sensitive | Status here |
|---------|---------------|-------------|
| App-side credential store or custom keyring | Parallel secret store; leak surface | Forbidden (libsecret / GNOME keyring is the desktop service, not a parallel store) |
| Silent fetch/push on open | Unexpected network and auth | Forbidden |
| Silent GitHub network on open | Unexpected network and auth | Forbidden |
| Execute repo hooks / filters to render | Untrusted code from the opened repo | Forbidden |
| WebKit / Electron / Tauri for diffs | Extra process and URI surface | Forbidden; GtkSourceView or GTK widgets (not WebKit) |
| Telemetry, crash relays, remote config | Privacy | Forbidden |
| Vendor TLS/crypto or a private libgit2 | Debian updates stop | Forbidden; link distro libs |
| Log credentials or token material | Secret leak | Forbidden |

---

## Runtime restrictions

| Item | Expectation |
|------|-------------|
| **Version / host** | Linux (Debian 13), GTK 4 + libadwaita |
| **Libraries** | Distro libgit2, GTK stack, libvte-2.91-gtk4, `libsoup-3.0-0` + glib-networking, and `libsecret-1-0` |
| **Starter tree** | `docs/gnome-app-wrapper/tree/` is copy-out memory; do not compile it as this product |

---

## Recommended validation

Declared language inventory is **Rust** and **Python** (Nautilus extension only) ([RULES](./kit/RULES.md#language-surface-inventory)): Domain B `cargo fmt --check` + kit clippy + pylint; Domain A `cargo audit` + bandit. Formal pre/post certificates: [certification/README.md](./certification/README.md). Docs edits: [author checklist](./kit/MARKDOWN-STANDARD.md#author-checklist) on this file.

Primary OS: **Linux (Debian 13)**.

---

## Document history

| Version | Notes |
|---------|--------|
| 0.1.49 | Editor Discard icon restores the buffer (no disk write); Save is the save icon |
| 0.1.48 | Preview links: heading scroll, jailed worktree open, desktop http(s)/mailto; no WebKit |
| 0.1.47 | Preview fence Copy puts fence text on the clipboard (user click; not WebKit) |
| 0.1.46 | Repository markdown Preview is GTK widgets (not WebKit); Source stays GtkSourceView |
| 0.1.45 | Rename is a jailed same-folder `fs::rename` (never `.git`; no overwrite; no hooks) |
| 0.1.44 | Tree right-click menu reuses jailed create/copy/delete/paste; not a separate write |
| 0.1.43 | Find/Replace does not write disk; Save remains the write |
| 0.1.42 | Editor Save is an explicit jailed overwrite of worktree bytes (never `.git`, no hooks/smudge/clean); not autosave |
| 0.1.41 | Repository tab file-tree writes (create/delete/copy/drop) are explicit and jailed off `.git` |
| 0.1.40 | Refresh reports missing App install / All repositories; UriLauncher allowlist settings/apps |
| 0.1.39 | Refresh repositories merges GraphQL private viewer repos; synthesize HTTPS clone URL; skip bad REST rows; no JWT |
| 0.1.38 | Refresh repositories merges installation repos and `visibility=private`; no JWT; App must be installed for private list |
| 0.1.34 | Push fetches first; pauses when origin has moved; Pull merges upstream into HEAD (no rebase, no auto-push); dirty Pull refused |
| 0.1.33 | Fetch/Push may use the libsecret OAuth token for HTTPS github.com remotes (`x-access-token`, not git config); SSH agent unchanged |
| 0.1.32 | Explicit open-issue list and title/body; html_url allowlist `/issues/{n}`; PRs omitted from the issue list |
| 0.1.31 | Explicit open-PR list and title/body; html_url allowlist `/pull/{n}`; no merge API |
| 0.1.30 | Confirmed `POST /user/repos`; optional origin HTTPS without a token; no force overwrite |
| 0.1.29 | Explicit GitHub repo list (`GET /user/repos`) and confirmed clone into the projects grant; clone is auth-git2, not the OAuth token |
| 0.1.28 | Entering GitHub sidebar mode does not open a socket (login string + local remotes only) |
| 0.1.27 | Sign in is always in the primary menu; public GitHub App client ID is GSettings (or first Sign in / Preferences) |
| 0.1.26 | Sign in with GitHub is an explicit primary-menu action (no longer a later phase) |
| 0.1.25 | Runtime libraries named as Debian SONAME packages (libsoup-3.0-0, libsecret-1-0) |
| 0.1.24 | Optional GitHub OAuth tokens in libsecret; GSettings github-login is a public string; Fetch/Push unchanged |
| 0.1.23 | Initiate Git writes local user.name/user.email only; GSettings autofill is identity strings, not secrets |
| 0.1.20 | Tools pane terminal is a user-initiated VTE PTY; no hook execution to start it |
| 0.1.19 | Conflict resolution chrome is a helper under Changes, not a third mode |
| 0.1.18 | Fetch and Push are explicit primary-menu actions, not HeaderBar buttons |
| 0.1.17 | Library needs-work hints are local status on visible rows; monitors do not fetch |
| 0.1.16 | Library listing is `stat` of `.git` only; open-from-library jails worktree and gitdir target under the grant |
| 0.1.15 | Projects folder is a user grant (path only); not a sandbox or kernel confinement |
| 0.1.14 | Opening a gitdir file is path resolve only (data); never execute `.git` contents |
| 0.1.13 | Network: explicit Fetch/Push via `auth-git2`; live UI refresh is local only (no sockets). No app credential store |
| 0.1.12 | Writes: Restore, confirmed commit (including merge commit), **or** confirmed conflict resolution; still no network, hooks, or app identity store |
| 0.1.11 | Writes: Restore **or** confirmed local commit from the staged index; still no network, hooks, or app identity store |
| 0.1.10 | Recents store repository **paths** only in GSettings (`recent-repositories`); no contents, diffs, or credentials |
| 0.1.9 | After-bar Open launches the default handler for a worktree path; GSettings may store line-change-only |
| 0.1.8 | Restore is scoped to one local branch; hard reset only when that branch is HEAD |
| 0.1.7 | Default history is main/master; View all walks local refs only |
| 0.1.6 | Local branch dropdown walks a ref; does not checkout or fetch |
| 0.1.5 | Restore: confirmed local hard reset; still no network or hooks |
| 0.1.4 | Per-file before/after preview; messages and file text still untrusted data |
| 0.1.3 | Commit preview: full message + first-parent unified diff via git2; still local and read-only |
| 0.1.2 | P1 opens local repos read-only for the commit list; does not fetch |
| 0.1.1 | Working ID `io.github.gitmanager.GitManager`; GSettings/XDG still hold no secrets; Rust inventory cited |
| 0.1.0 | Initial trust boundary: privacy-first, no credential store, v1 local-only and read-only; certification operator guide |
