---
title: Git Manager Security
description: Trust boundary for Git Manager—privilege, network, secrets (explicit GitHub actions may refresh a user token once), and confirmed writes. Open when changing sockets, libsecret, or jailed disk writes; in-app verbs live in CLI-GUIDE.
version: "0.1.198"
status: current
audience:
  - security
  - developers
doc_type: security
related:
  - README.md
  - CLI-GUIDE.md
  - kit/rules/security.md
  - kit/RULES.md
  - certification/README.md
  - docs/project_build/git-mgr-dir.md
last_updated: "2026-12-21"
---

# Git Manager — Security & Execution Notes

Privacy-first **local** Git history viewer on Debian 13. Optional GitHub Sign in is an explicit primary-menu action; OAuth tokens live in **libsecret** only (no app-side password store). Opening a repository, walking history, and live UI refresh do **not** use the network. **Fetch** / **Push** / **Pull** / **Clone** / **Create repository** / **Create and push** are explicit. Writes (Restore, commit, Files-tab tree) are confirmed and jailed off `.git`, except private Git Manager clone metadata. **Stage resolution** writes the Result and stages it without a dialog. The Files editor writes continuously into the jailed worktree (no second confirm, no git add, no hooks). Untrusted text renders in GtkSourceView or GTK widgets — **not WebKit**. In-app verbs: [CLI-GUIDE.md](./CLI-GUIDE.md).

**Package version:** 0.7.5  
**Runtime:** Linux (Debian 13), current-user GTK 4 + libadwaita process  
**Related:** [README.md](./README.md) · [CLI-GUIDE.md](./CLI-GUIDE.md) · [kit security](./kit/rules/security.md) · [certification](./certification/README.md) · [`.git-mgr` layout](./docs/project_build/git-mgr-dir.md)

Inventory and SAST: [kit/rules/security.md](./kit/rules/security.md). Product trust lives **here** — do not reprint the kit SAST catalog.

---

Public URL clones reserve their own private staging directory. Opening the clone queue never deletes existing `.gm-clone-*` folders; a collision is refused and preserved. Clone destinations are reserved before cloning; failed-clone cleanup refuses to remove a destination whose directory identity differs at the cleanup check. Other processes running as the same user can still race filesystem changes.

## Privacy first

Local history viewer. Nothing phones home.

| Promise | Status |
|---------|--------|
| **Telemetry / analytics** | None |
| **Phone-home** | None. No update pings, usage beacons, or vendor endpoints |
| **Accounts / identity** | Optional GitHub OAuth App device flow (primary menu only; not on startup). The device-code request sends the built-in public OAuth App client ID and `scope=repo`. A build option or a saved client ID cannot replace that ID. A GitHub App user token or a personal access token is not this session. That OAuth token can read and write repositories the signed-in account can access, including repositories owned by someone else. Tokens in libsecret. GSettings holds the public login and Git name-email strings only — never tokens or a client ID. Sign out wipes the libsecret item locally (no revoke API). No `client_secret` |
| **Crash relays** | None |
| **Remote config** | None. Behavior is local (GSettings / XDG when those exist) |
| **Runtime CDN** | Forbidden |
| **User-repo contents** | Shown only on this machine. Never uploaded, logged to a vendor, or copied into this project’s git |

Working application ID is `io.github.gitmanager.GitManager` (replace when a real GitHub/GitLab owner exists; never `org.gnome.*`). GSettings path `/io/github/gitmanager/GitManager/` and XDG still hold **paths and UI state** (style, display line numbers, wrap, line-change-only, pin-root-readme, open-tools-when-wide, app-success-sound, the unused legacy os-notifications key, recent repository **paths**, optional **projects folder** path, optional Git **name** and **email** strings for Initiate Git autofill, optional GitHub **login** string, **stop-automatic-archive-updates** (default true; background archive rewrites are opt-in)), never secrets, diffs, or file contents.

A failed-save log records the file path and the error text, never the file contents. The next panic writes its message and source location to `$XDG_STATE_HOME/git-manager/last-panic.log`, or to `$HOME/.local/state/git-manager/last-panic.log` when `XDG_STATE_HOME` is unset, and prints that same text on stderr. That file replaces the previous log. It holds the panic payload only: no file contents, editor buffer text, or credentials. The process still exits. Rust’s own panic hook may still print its backtrace on stderr when that hook is configured to; that backtrace is not copied into the log. `global-ignore-rules` stores paths the app ignores in every repository. Those paths are not written to git.

---

## Trust boundary

UI verbs: [CLI-GUIDE.md](./CLI-GUIDE.md). Unique trust rules:

| Area | Behavior |
|------|----------|
| **Privilege** | Current user only. No setuid, polkit, or installer elevation in this tree. |
| **Network** | Opening the repository list (the HeaderBar path button or **Open Repository**), tab enter, timers, and FileMonitor **must not** open sockets. **Ctrl+O** toggles the repository list and does not open a socket. With the **Repository Center** list focused, **Ctrl+O** opens the selected repository. **Ctrl+Shift+O** opens or closes **Repository Center**. GitHub HTTP is explicit (Sign in, first **open** of **Repository Center** while signed in, Refresh, clone, create, Create-and-push, PR/issue list, first open of the signed-in account slide-down for About, **selecting** a catalog row for About). The About `GET` does not block the UI; cached `{workdir}/.git-mgr/github/about.json` and catalog `{workdir}/.git-mgr/github/catalog-about.json` are local. Repository-list row snapshots in `{workdir}/.git-mgr/library.json` are local git2 only; GitHub `pushed_at` is copied from that explicit list (date compare, not fetch). GitHub marks may pulse from local unpublished ahead or upstream behind (not `pushed_at` vs HEAD); that pulse does not open a socket. **Repository Center** paints `{workdir}/.git-mgr/github/repos.json` immediately; `GET /user/repos` still runs off the UI thread on first catalog open or Refresh and only rebuilds rows when the list changed. That same Refresh or first catalog open may `GET /repos/{owner}/{name}` for a local github.com remote missing from the list (not tab enter, not a timer). A 404 removes that remote. Viewing one cloned repository in **GitHub repositories** runs one `ls-remote` for that worktree (`UserAction` / `FirstEnter`; not the whole list, not repository-list open, not a timer, not FileMonitor). **Refresh** runs that `ls-remote` again for the open worktree and the viewed clone (not every row). When that tip is not already local, the same check fetches the remote without merging or checking out, so **Pull N Commits** can show the count. The refresh icon on open **Repository Management** is that same check. Not a timer. Not GitHub tab enter. **Open** stays **Open**. **Pull / Push** then shows **Push N Commits** or **Pull N Commits** (**Pull** when the remote tip is not local). Catalog **Pull / Push**, to the right of **Open** for a repository already on disk, is an explicit click on that worktree: the same conflict, dirty-tree, and pull order as account Pull/Push, then pushes on that click (not a force push; no second confirm; no auto-push). Painting the list does not fetch those rows. A row highlight for unpublished commits is local git2 only. First open of the signed-in GitHub account slide-down (Ctrl+Shift+G) may `ls-remote` the same way (`UserAction` / `FirstEnter`); **Refresh** repeats it for the open worktree. GitHub **tab** enter / Ctrl+2 still must not open sockets. Account **Pull** stays a confirmed primary click (no auto-push). Committing the resolution of that Pull runs one follow-up Pull. An ordinary commit does not. That follow-up does not run on open, timer, tab enter, or FileMonitor. Fetch/Push/Pull remain explicit. An explicit GitHub action may POST `grant_type=refresh_token` once when the saved user access token is expired or GitHub returns 401, then retry that action. That POST does not run on open, timer, tab enter, or FileMonitor. Create-and-push does not list repos on Push; it POSTs only after confirm. Confirmed Create / Create-and-push may `GET /repos/{owner}/{name}` to refuse a duplicate Name (debounced worker while the dialog is open, and again before POST). About description `PATCH` runs only when **Save** is clicked (`UserConfirm`), including from **GitHub repositories**. A failed send stays under `.git-mgr` and is not retried on open, tab enter, or a timer. No JWT / App private key. Allowlisted browser URLs only (`https://github.com/settings/apps`, `/pull/{n}`, `/issues/{n}`). |
| **Linked source-tip check** | An explicit linked replacement uses a same-fetch branch/refspec observation and anonymous, redirect-disabled `GET /repos/{owner}/{repo}/git/ref/heads/{branch}`. The API OID must equal both the advertisement and current tracking tip. A second exact-ref lookup before apply must still match. Missing, malformed, redirected, rate-limited or mismatched evidence refuses replacement, never falls back to ordinary Pull. No token is sent. A fetch already equal to unchanged HEAD/tracking/configuration reports current without a replacement API check or worktree/index writes. Plain repositories retain ordinary Pull behavior. |
| **Signed-out linked-clone checks** | The existing Repository Management and selected Repository Center clone checks, including Refresh, can run anonymously when a linked clone is signed out or GitHub Account is off. They can fetch configured remote objects and tracking refs but do not merge or check out. Ordinary signed-out repositories retain their login gate. Tab entry, timers and FileMonitor do not initiate these checks. |
| **Divergence preflight** | The advisory review reports automatic CRLF conversion, changed-path filter and conversion attributes, changes to attributes files, changed symlinks or submodules, and unsupported index entry flags, including skip-worktree and assume-unchanged, which can hide tracked edits. It inspects a bounded index snapshot and supports only v2 indexes with a valid SHA-1 checksum and without extensions other than `TREE`; unsupported mandatory extensions can prevent review. It checks bounded regular tracked-file bytes and modes against the index, without following symlinks, rather than relying solely on status caching; hard-linked tracked files are unsupported. It also checks bounded target-tree regular-file objects for availability and content integrity. This is not a complete checkout safety check and does not authorize repair; external writers and unsaved buffers remain limitations. |
| **Editor coordination** | Files and conflict Result buffers hold cooperative shared worktree-directory leases. Source replacement requires the exclusive worktree-directory and operation locks. Saved Files buffers can close before apply; dirty buffers and comparisons refuse. A retained Result, including a hidden one, needs explicit discard in its owner window. Other windows' buffers continue blocking. These locks do not control external writers or older versions; the user must stop them and confirm. |
| **Automatic icon README** | Repository open and Change icon create the icon README only when it is absent from both HEAD and index, using exclusive creation. They do not replace an existing file or recreate a tracked deletion. Explicit Icon info retains its separate write behavior. External writers can still race repository state checks. |
| **Secrets / identity** | Never store tokens in GSettings, XDG, `.git-mgr`, git config, remote URLs, or logs. OAuth access/refresh tokens may live in libsecret (`service=github`, `host=github.com`, `kind=oauth`). An explicit GitHub action may POST `grant_type=refresh_token` once when the access token is expired or GitHub returns 401, then retry that action. The refresh token stays in libsecret. A rejected refresh still asks the user to sign out and sign in. Refresh does not run on open, timer, tab enter, or FileMonitor. No `client_secret`. HTTPS github.com Fetch/Push/confirmed Clone may pass an in-memory `x-access-token`; SSH uses the agent. The token is not written to git config or the clone URL. |
| **Writes** | Browse is read-only. Restore, commit, Files-tab create/delete/rename. **Stage resolution** writes the Result and stages it without a dialog, Files-tab confirmed copy of a Versions blob into the current worktree file (unstaged; not History Restore), GitHub-tab discard unstaged (one path or confirmed **Discard all**; worktree ← index, or unlink untracked; staged stay), GitHub-tab discard hunk (worktree bytes for that hunk; other unsaved edits in the file are kept), GitHub-tab confirmed soft undo of the last unpublished commit (Ahead or no upstream; hidden when Even/Behind/Diverged or classify fails; local git2 classify, no sockets; not a force-reset of github.com; files stay staged; overlapping uncommitted files on those paths are stashed first; not History Restore), Initiate Git, Open Repository **Create New** (one confirmed folder under the projects grant, then the Initiate Git Name/Email confirm; local init only after that confirm), clone, create-repo, Create-and-push (one confirm: create, origin if missing, push; not a force push), Push, and Pull are **confirmed**. GitHub-tab **Stash all** and **Stash this file** write on the control (no second dialog; staged paths only). GitHub-tab **About** `PATCH`es the github.com repository description from **Edit** → **Save** (Administration write). Stash pop (duplicate paths keep newest unless the user picks current/stashed/review each), one-path unstash (writes that jailed path only; drops the stash when it was the last remaining file), and one-path stash drop (siblings stay; last path drops that stash) are **confirmed**. Files-tab OS paste and drop copy files and folders from `FileList`, `text/uri-list`, and `x-special/gnome-copied-files` into that jailed dest (a cut from outside the worktree is still a copy; dest symlink escape is refused). A confirmed Files delete moves the path to the desktop trash when the filesystem allows it, and Ctrl+Z on the Files list restores that batch; a refused trash unlinks and cannot be restored. Destinations canonicalize inside the open worktree (or projects grant) and never under `.git`. Files may open and save paths under `.git-mgr/data/` only. Creating, renaming, or deleting `.git-mgr` or `.git-mgr/data`, and any other path under `.git-mgr`, is refused. Bytes as data (no smudge/clean, no hooks). The Files editor auto-saves the open buffer into that jailed worktree file (quiet period, and on leave, Ctrl+S, commit confirm, and Close Repository; no second confirm; no git add; no hooks). A confirmed drop onto a Markdown editor may copy an outside file into `docs/import/` (the folder is created on first copy; a taken name uses `-2`, then `-3`) and does not run it. An on-disk mtime this editor did not write skips that write. Find-Replace does not write except through that auto-save. There is no editor Discard. No silent reset/commit/checkout/fetch/push/pull/clone/init; no amend. Opening, cloning, Pull metadata refresh, Detach, and Restore Link do not make Git Manager commits or alter the staged index. Confirmed Pull fast-forward checks the upstream tree out into the worktree before moving HEAD. Confirmed Pull also clears an open merge when no file is conflicted and the worktree is clean (a discarded resolution), then merges. It does not clear a merge that still has conflicts or uncommitted files. The follow-up Pull after that resolution is committed uses the same merge: only overlapping paths are conflicted, and a file that merges cleanly is written without a conflict marker. Refresh and the first Repository Center list may delete a github.com remote and its branch upstream keys when `GET /repos/…` returns 404 for a repository this account had listed or that the signed-in login owns. Local commits stay. Not on tab enter. When stash, commit, Pull merge, or clone would sign a Git object and the worktree has no `user.name`, the app may write **local** `user.name` / `user.email` from GSettings identity or Git’s default config. If neither is on file, the Initiate Git Name/Email form is shown and writes only after Save. Never global Git config. The app may silently write `{workdir}/.git-mgr/github/about.json` after a successful About GET or PATCH (public description and star/watch/fork counts only; never tokens), `{workdir}/.git-mgr/github/catalog-about.json` after a successful catalog About GET (same public fields, keyed by slug for the signed-in login; never tokens), `{workdir}/.git-mgr/github/repos.json` after an explicit catalog list (public owner/name/clone URL/`pushed_at` only; never tokens), and `{workdir}/.git-mgr/library.json` after a local repository-list row snapshot (never tokens). **Change icon** writes only `{workdir}/.git-mgr/data/icon.svg` after you pick a local SVG (not another path, not a non-SVG). **Icon info** overwrites `{workdir}/.git-mgr/data/README.md` with the repository name, the repo-relative path `.git-mgr/data/icon.svg`, and GitHub `owner/name` when known (no local folder, no tokens, no cache paths). The app may silently write `{workdir}/.git-mgr/data/about.json` when **About** is saved (`version`, `description`, `pending`; `pending` means a linked repository still needs `PATCH`). A repository that is not cloned stores that waiting text in `.git-mgr/data/about-pending.json` (`owner/name` → description) on a worktree already on this computer. Never tokens. Creating a GitHub repository still sends the stored description. The app may silently write `{workdir}/.git-mgr/worklist/pins.json` when a Worklist file is pinned, unpinned, or **Clear all Pins** runs (worktree-relative paths in pin order; never tokens; a commit does not remove them). `{workdir}/.git-mgr/worklist/undo.json` is the versioned per-file undo document (same relative paths; floor, baseline, and undo/redo text; never tokens). A settled edit writes it. Opening that file restores the stack when the bytes still match the saved baseline. Any other bytes drop that path and keep the file text. The Files list shows `.git-mgr` and `.git-mgr/data/**` only. Status lists `.git-mgr/data` except an untracked app-generated README; tracked, staged, conflicted, or user-owned README files remain visible. `github/`, `worklist/` and `library.json` stay local and hidden. **Export Repository…** writes only the zip path chosen in the Save dialog. The pack is off the UI thread (temp file, then rename). It includes a sanitized `.git/` (no hooks, reflogs, or credential helpers), non-ignored worktree files, and `.git-mgr/data/**`. It does not include live `github/`, `library.json`, `worklist/undo.json`, or tokens. Archives with Git also preserve private source-recovery snapshots, which can include ignored files and undo text. A zip larger than 24.9 MB (decimal) asks before the rename. Cancel removes the temp file. A worktree symlink is stored as the target's bytes when that target stays inside the worktree and is a normal non-ignored file. A target outside the worktree, under `.git/`, under `.git-mgr/`, or ignored or excluded is not read into the zip. **Archive locally** writes `{projects}/archives/{name}.zip`, including `.git-mgr/archive.json` (HEAD, content fingerprint, slug, remote URL with userinfo removed, date, app version; no token). **Archive & Close** and **Close Repository** save the open editor first and refuse to continue while the tree has uncommitted changes. They trash with `gio` only after the zip verifies. **Update Archive** rewrites the zip and does not trash. Unpushed commits are a local notice. No GitHub request. When that target is the open worktree, the app unloads it before the trash. **Delete Archive…** trashes the zip only after confirm. **Delete Repository…** trashes the worktree with `gio` only after confirm, with the typed name for the last copy or uncommitted changes. It unloads the open repository first. No GitHub request. Confirmed **Clean…** on that same menu deletes ignored untracked worktree files on disk, the set an archive leaves out. `.git`, `.git-mgr`, tracked files, and untracked files that are not ignored stay. A symlink is not followed. Nothing goes to the trash and nothing is removed from GitHub. **Restore** is offered only when no worktree under the projects folder and no open repository matches the archive by folder name, slug, or remote. It extracts off the UI thread into a temporary folder under the projects folder, then renames that folder into place. A name clash asks for another name and does not overwrite. Entry names stay jailed. A symlink entry is written as real file bytes from a target inside that folder. **Relink** writes the local origin URL and the current branch upstream from the manifest. It does not change GitHub. **Clone & Archive** clones into a hidden temporary folder under the projects folder, writes one verified archive zip, and removes that folder with a normal directory delete. The temporary folder is not kept and is not opened. Cancel removes it. The clone is the same explicit GitHub fetch as **Clone**. No other GitHub write. No network. **Clone from GitHub** (`Ctrl+D`) accepts only public `https://github.com/<owner>/<repo>` URLs (rejecting credentials in URLs, non-GitHub hosts, SSH URLs, and extra path segments), performs an anonymous `git2` HTTPS clone with no credentials callback, and issues one unauthenticated `GET https://api.github.com/repos/{owner}/{repo}` (5 s timeout) at clone time. Clone identity and public About/stars are stored locally in `.git/git-manager/clone.json`, with the source commit baseline; private state takes precedence over a valid legacy tracked `.git-mgr/data/clone.json`, which is left intact. Archives with Git include the private state and fingerprint it. Corrupt or unreadable private state blocks Push. Linked clones refuse pushes to every remote; after Detach, pushes to the original source remain refused. Linked updates follow the confirmed source-managed replacement boundary below; ordinary Pull cannot check out linked files. Redownloading a clone cannot recover local-only state or unpushed work without a backup. Layout: [git-mgr-dir.md](./docs/project_build/git-mgr-dir.md). |
| **Open file** | After-bar **Edit** switches to Files and opens that worktree path in the editor. It does not launch the desktop handler. A double-click on a file, or **Open** on a binary preview, asks first and then hands a jailed worktree file to the OS default application. Cancel is the default. A dangling symlink, a target outside the worktree, an executable bit, a desktop entry, a shebang, or an ELF program is not handed over. A too-large picture asks the same way. A preview does not follow a dangling symlink. A desktop entry is held even when the file name does not end in `.desktop`. The app does not run the file. No blob dump, no hooks. |
| **Tools terminal** | User-opened VTE PTY (`$SHELL` in the worktree). The app does not run hooks to start it. The user’s shell may network; that is not silent app network. Close Repository destroys PTYs. Closing a tab ends that PTY (confirmed if a command is running; not `kill`). Busy/idle is **UI-only**. Probe is read-only on the app PTY master (`TIOCGPGRP`) and `/proc/<pid>/` for that shell’s descendant tree (numeric pids 2..=PID_MAX, size-capped reads). No `kill`, no `/proc` exec, no cmdline execution. Grok turn = argv basename `systemd-inhibit` + `--who=grok` + `--why=agent turn in progress`. Terminal activity does not produce completion notifications, sounds, or a spinning repository-list icon. The optional `app-success-sound` setting defaults off and plays `/usr/share/sounds/freedesktop/stereo/complete.oga`, if available, for a successful in-app clone or archive; the legacy `os-notifications` key is retained but unused. |
| **Untrusted content** | Messages, diffs, conflict text, markdown preview, and Files/GitHub/History images/PDF pages are **data**. GtkSourceView / GTK widgets / crate rasters — **not WebKit**. Image and PDF bytes load only after a worktree jail (or a commit blob for History). No `http(s):` / `file:` / `data:` / `javascript:` from SVG; external SVG hrefs are omitted. Raster is `image` (jpeg/png/bmp); SVG is `resvg` / `usvg` (no `resources_dir`). PDF pages are **hayro**, one page at a time (no JS, fail closed on encrypt/parse/empty). An ELF or shebang prefix is not parsed. | Caps: 20 MiB images, 30 MiB PDF, 8192 decode pixels. `{workdir}/.git-mgr/data/icon.svg` is the same SVG class (resvg, no external href, no local-file search directory) with a 64 KiB cap. A bad file is omitted and the themed icon stays. `GtkPicture::for_filename` is not the jail. gitdir files are path resolve only. A PDF link is shown in full before Open. Web Open needs a host, rejects text before @, and rejects hidden or control characters in the address that would open, including any added by the PDF base. The warning still names the real host. Mail Open allows only to, cc, bcc, subject, and body. Anything else is copy-only. Link parsing stays off the UI thread. A page whose links cannot be read is tried a few times, then left alone. A Markdown link outside the repository uses that same review and does not open until Open. Hover on http or https, or on an executable, uses the warning color and a tooltip, and nothing is fetched before Open. http, https, and mailto may Open after that confirm. javascript, data, file, and a network share are copy-only. An executable is copied or opened in the editor and is not run. A link to another file in the repository still opens in the app. A folder link expands that folder in Files. A drop from outside the repository warns that the link may break if the repository moves: keep a full path, or copy into `docs/import/` and insert a relative link. A path that climbs out with `../` is refused unless that dialog stored it. |
| **Projects folder** | GSettings path grant for the in-app library. `stat` of `.git` only. Not a sandbox. Open / CLI / Files can still open a repo outside it. |

Pull is not fully transactional: an I/O failure after checkout or during index restoration can leave changes even when Pull reports an error. Inspect HEAD, the index and worktree before retrying; keep a backup of important uncommitted work. When Pull sets staged entries aside, it saves the original index in the Git directory as `git-manager/pull-index-backup`, with owner-only permissions on Unix. A failure retains that copy and reports its path; a later staged Pull refuses to overwrite it.

### Source-managed replacement

Registered linked clones refuse both Git-layer commit entry points and every
Push, independent of UI sensitivity. Detach allows commits but refuses source
update/Refresh routes and still blocks a push whose remote is the saved source.
Restore Link requires confirmation and refuses independent
HEAD/index/tracked disk state or a missing saved source baseline.

When an explicit repository list (Repository Center refresh or Sign in) reports
push permission for that saved source, Git Manager deletes the private clone
record and leaves remotes in place. The same deletion runs when Repository
Management is already open while signed in and the live `GET /repos/{owner}/{repo}`
body reports `permissions.push` or a write-level viewer permission. That is the
existing About request for that page, including a linked clone. The About cache
stores description and counts only, and a cached file cannot grant push. The
folder is then an ordinary repository: later commits and Push use the existing
confirmed paths. A response without push permission stays linked. Opening a
repository, selecting the GitHub tab while Repository Management stays closed,
timers, and FileMonitor do not fetch it.

For a linked clone, the explicit **Update from source** click authorizes verified
source replacement, including overlapping local edits and local-only commits;
there is no second approval dialog or checkbox. A successful fetch already equal
to HEAD makes no replacement, preserves staged/disk edits and needs no API
evidence for a write that will not occur. It still validates the saved source
configuration and same-fetch branch/refspec/tracking context. Unknown or failed
checks do not establish current state; no background network polling is added.

The configured raw fetch URL must be HTTPS github.com for the saved source.
Unambiguous positive refspec mapping, the fetched advertisement, tracking OID and
independent anonymous API OID must agree. Git URL rewrites can select a different
transport endpoint: the API verifies the target commit, **not** which endpoint
supplied objects. Off-site Git redirects refuse; same-host redirects are allowed
and Git's effective TLS configuration still applies. Source checking is explicit,
not Files rendering, a monitor or a new polling loop.

Verification failures report safe classifications rather than raw HTTP bodies
or transport details. Rate limiting pauses replacement; neither sign-in credentials,
stale evidence nor automatic retries bypass the anonymous check. A refusal before
preview leaves source files, HEAD and index unchanged, although the preceding
fetch can update objects and tracking refs. The before-apply check also preserves
its failure cause and refuses before creating replacement recovery state.

Preview binds Git/worktree directory identities, branch/HEAD, raw index, parsed
and raw private clone state, fetch configuration, exact source target, and bounded
regular-file disk bytes/modes including ignored/hidden files. Apply takes
exclusive cooperative operation/editor locks, rechecks inputs before and after
the second API lookup and before mutation, and holds HEAD/branch/backup,
index.lock and packed-refs.lock coordination. Existing locks are never adopted or
deleted. Arbitrary same-user writers can still race descriptor checks and renames;
stop external writers before the explicit update. The action tooltip and
operator guide disclose this; the application cannot enforce it. Retained
conflict Result buffers refuse updates rather than being silently discarded.

Before any replacement, an owner-local `source-backup-<id>` directory contains
verified, synced original index, staged blobs, clone state and full disk snapshot
with modes, plus a separate verified target index and manifest. A unique backup
ref retains the old tip; reachable history is checked (one million object limit).
Shallow/partial/promisor, alternates, linked worktrees, unsafe object stores,
active Git operations, special/hard-linked files, nested repositories,
unsupported index flags/formats and conversion/filter attributes refuse.
Disk limits are 16,384 entries, 64 MiB per file, 512 MiB total; staged blobs have
a separate 512 MiB bound. Unsupported input fails closed, not a partial checkout.

Only reviewed source paths are written, via exclusive temporaries and
descriptor-relative nofollow access. No hooks, external filters, merge, rebase,
synthetic commit, clean or hard reset runs. Non-colliding absent-source disk files
remain byte/mode-identical, including old source deletions/rename paths. The index
and current branch become the exact source target, followed by private baseline.
Success verifies raw target index, source bytes/modes, retained files, branch,
backup ref and link state. Backups and archives containing them may contain
**sensitive ignored content and editor undo text**; they are local recovery data,
not logs. Plan Debug omits file contents.

A durable `source-update.json` marker precedes mutation and remains on any
incomplete apply. Success moves it into the backup as `completed.json` only after
verification and owned index/packed lock release. An incomplete update blocks
coordinated conflicting operations; it is not retried automatically. Archives
with Git include recovery directories and backup history and fingerprint recovery
contents. Export without Git omits recovery data. Manual recovery is documented
and tested at injected mutation boundaries in
[CLI-GUIDE](./CLI-GUIDE.md#manual-source-update-recovery); actual crashes can leave
Git locks requiring separate owner inspection. Old repair-journal formats remain
preservation-only and are not interpreted as source-update markers.

Fetch, Push, complete direct/continue/staged-choice/linked-refresh Pull routes, explicit divergence-backup creation, jailed editor saves, app-managed About/icon/README/archive-preference data, worklist pins and undo, library-row cache and close-failure logs, selected stage/unstage, local Git identity writes, commit, hunk, unstaged-discard, stash save/apply/drop, Git branch/file Restore, conflict resolution, soft undo, tracking-sync index apply/undo, clone-state record/detach/restore-link, origin addition, upstream configuration changes, and remote removal, worktree export/archive staging, archive publication, and Files create/delete/rename/move/copy/paste/trash/restore routes on ordinary worktrees acquire a nonblocking shared operation lock in `.git/git-manager/operation.lock`; multi-path trash and Ctrl+Z restoration hold the lock for the batch, and Ctrl+Z retains its undo batch when lock acquisition is refused. The owner-local empty lock file is retained and excluded from archives. Unsafe lock files, a group/other-writable private directory, or an exclusive repair lock cause refusal. New clone-state directories are created owner-only; existing directory permissions are not changed automatically. Guarded operations that verify lock identity after writing report an uncertain outcome if the lock changed. Worktree trash verifies immediately before moving the folder, because its repository path is removed. Bare repositories and Git linked worktrees do not participate. Archive-file deletion and actions outside these listed routes are not yet coordinated; archive Restore writes only to a new, collision-checked folder and seals `.git/git-manager` owner-only (`0700` directories, `0600` files) so a group-writable unpack cannot block source fetches. A linked clone's Archive & Close packs the same non-ignored worktree files as Archive locally, including files that cannot be committed, verifies the zip, then trashes the folder. Git-ignored paths and Git Manager program files other than `.git-mgr/data` are not in that zip. An ordinary repository still refuses that close until the changes are committed. This lock does not enable repair or control external writers.

An unfinished older private repair journal or reserved v2 recovery marker also blocks Pull, fetch, Push and archive. Preserve those artifacts for separate inspection; this version does not resolve them. Malformed or unsupported snapshots remain blocked. Even a non-forcing checkout can overwrite an edit made concurrently by another process.

Detach writes the local link state before removing source remotes. If remote removal fails, it reports the partial result and the original source remains blocked for Push. Restore Link likewise reports when the link is stored but its remote setup fails.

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
| **Libraries** | Distro libgit2, GTK stack, libvte-2.91-gtk4, `libsoup-3.0-0` + glib-networking, `libsecret-1-0`. Preview decode is Rust crates (`image`, `resvg`, `hayro`). |

---

## Recommended validation

Declared language inventory is **Rust** and **Python** (Nautilus extension only) ([RULES](./kit/RULES.md#language-surface-inventory)): Domain B `cargo fmt --check` + kit clippy + pylint; Domain A `cargo audit` + bandit. Formal pre/post certificates: [certification/README.md](./certification/README.md). Docs edits: [author checklist](./kit/MARKDOWN-STANDARD.md#author-checklist) on this file.

Primary OS: **Linux (Debian 13)**.

---

## Document history

| Version | Notes |
|---------|--------|
| 0.1.198 | Sign-in is the built-in OAuth App only. A saved client ID and a GitHub App user token are not the session. GSettings no longer has `github-client-id` (2026-12-21) |
| 0.1.197 | Package version 0.7.5 (2026-12-19) |
| 0.1.196 | Package version 0.7.4 (2026-12-19) |
| 0.1.195 | Package version 0.7.3 (2026-12-19) |
| 0.1.194 | Clean… deletes ignored untracked files on disk. .git and .git-mgr stay (2026-12-19) |
| 0.1.193 | Package version 0.7.2 (2026-12-19) |
| 0.1.192 | A local `last-panic.log` stores the panic message and location, not file contents or credentials (2026-12-15) |
| 0.1.191 | Package version 0.7.1 (2026-12-13) |
| 0.1.190 | Package version 0.7.0 (2026-12-13) |
| 0.1.189 | Package version 0.6.6 (2026-12-07) |
| 0.1.188 | Sign-in requests the OAuth App `repo` scope. The token can write repositories that account can push, including another owner's repository (2026-12-06) |
| 0.1.187 | A signed-in Repository Management About response with push permission drops the private clone record; the About cache cannot grant push (2026-12-06) |
| 0.1.186 | A listed repository with push permission drops its private clone record and keeps its remote (2026-12-06) |
| 0.1.185 | Package version 0.6.5 (2026-12-06) |
| 0.1.184 | A linked clone's Archive & Close packs uncommitted files, then trashes the folder (2026-12-06) |
| 0.1.183 | Archive Restore seals `.git/git-manager` owner-only so source fetches are not refused (2026-12-06) |
| 0.1.182 | Repository list does not animate for terminal activity (2026-12-06) |
| 0.1.181 | Explicit one-click source authorization and non-mutating current-fetch path; retain replacement verification and backups (2026-12-03) |
| 0.1.180 | Actionable anonymous source-check failures without body/transport disclosure or fallback (2026-12-03) |
| 0.1.179 | Source replacement confirmation, preservation, interruption and archive privacy boundaries (2026-12-03) |
| 0.1.178 | Preserve existing and tracked icon README files on automatic preparation (2026-12-03) |
| 0.1.177 | Report unsupported divergence-review index flags (2026-12-03) |
| 0.1.176 | Restrict legacy README candidate matching to a complete supported template (2026-12-03) |
| 0.1.175 | Describe anonymous signed-out linked-clone status checks (2026-12-03) |
| 0.1.174 | Preserve existing clone-staging directories (2026-12-03) |
| 0.1.173 | Clarify the confirmed source-tip OID and remaining repair limits (2026-12-03) |
| 0.1.172 | Document explicit branch-tip corroboration for eligible linked Pull (2026-12-03) |
| 0.1.171 | Document same-fetch observation coverage for continue-Pull (2026-12-02) |
| 0.1.170 | Document strict same-fetch redirect behavior and remaining provenance limits (2026-12-03) |
| 0.1.169 | Require HTTPS GitHub source URL for configured clone-source match (2026-12-03) |
| 0.1.168 | Require an unambiguous fetch-refspec mapping for same-fetch comparison (2026-12-03) |
| 0.1.167 | Document Files mutation, trash and batch-restore coordination (2026-12-03) |
| 0.1.166 | Document shared locking for app-managed About, icon, README, pins and undo writes (2026-12-03) |
| 0.1.165 | Document advisory same-fetch observation and its limits (2026-11-27) |
| 0.1.164 | Identify linked-worktree backup limitation in divergence review (2026-11-27) |
| 0.1.163 | Refuse duplicate-field legacy clone records in divergence classification (2026-11-27) |
| 0.1.162 | Read-only linked-divergence review and its limits (2026-11-23) |
| 0.1.161 | Private clone state, no automatic clone commits, linked Pull safeguards, and opt-in app-success sound (2026-11-22) |
| 0.1.160 | Exclude only the untracked app-generated README from status (2026-11-22) |
| 0.1.159 | Package version 0.6.0 (2026-10-28) |
| 0.1.158 | A too-large picture asks before it opens. A preview does not follow a dangling symlink. A desktop entry is held even under another name (2026-10-28) |
| 0.1.157 | A double-click or binary **Open** asks before a jailed file is handed to the OS default application. A dangling or outside symlink, an executable bit, a desktop entry, a shebang, or an ELF program is not handed over. The app does not run the file (2026-10-28) |
| 0.1.156 | Files delete uses the trash when it can, and Ctrl+Z on the Files list restores that delete. Paste reads a GNOME Files copy. A cut from outside the worktree is copied in (2026-10-28) |
| 0.1.155 | A Markdown link shows its full target before Open. http, https, and mailto can open after confirm. An executable is not run. javascript, data, file, and a network share are copy-only. An outside drop warns, then keeps a full path or copies into docs/import/ (2026-10-20) |
| 0.1.154 | Package version 0.5.0. A failed save logs the path and the error, not the file contents. App-wide ignore paths are not written to git (2026-10-19) |
| 0.1.153 | GSettings `os-notifications` (default true) controls whether a finished Tools task sends a desktop notification; the in-app message still shows (2026-10-15) |
| 0.1.152 | Clone from GitHub (`Ctrl+D`) uses anonymous public HTTPS clone and a 5 s unauthenticated `GET /repos/{owner}/{repo}` to write `.git-mgr/data/clone.json` (`0600`); linked clones refuse pushes to all remotes until Detach and refuse pushes to the original `source` remote after Detach (2026-10-14) |
| 0.1.151 | Writes: one silent creation commit of app-written `.git-mgr/data` files only, with trailer `Generated-by: Git Manager` (2026-10-13) |
| 0.1.150 | Status lists `.git-mgr/data`. `github/`, `worklist/`, and `library.json` stay local and hidden (2026-10-13) |
| 0.1.149 | A Markdown link outside the repository shows the address and waits for Open. A script or file link is copy-only. A link to another file in the repository still opens in the app (2026-10-12) |
| 0.1.148 | Ctrl+O opens the repository list and does not open a socket. Ctrl+Shift+O opens or closes Repository Center. PDF pages are drawn one at a time. A catalog push is one click, with no second confirm (2026-10-11) |
| 0.1.147 | PDF web Open rejects text before @. The warning still names the real host (2026-10-10) |
| 0.1.146 | PDF link Open rejects hidden or control characters in the address that would open, including any added by the PDF base. A page whose links cannot be read is tried a few times, then left alone (2026-10-10) |
| 0.1.145 | PDF link Open allows a full web address, or a mail link whose fields are to, cc, bcc, subject, and body. Anything else is copy-only. Parsing stays off the UI thread (2026-10-10) |
| 0.1.144 | GSettings `stop-automatic-archive-updates` defaults to true, so background archive rewrites are opt-in. A saved choice is kept (2026-10-09) |
| 0.1.143 | Writes: **Delete Repository…** trashes the worktree with `gio` only after confirm. The last copy or uncommitted changes require the name. No GitHub request (2026-10-09) |
| 0.1.142 | Writes: a repository's first archive is **Archive locally** and stays on this computer (2026-10-09) |
| 0.1.141 | Package version 0.4.0 (2026-10-08) |
| 0.1.140 | **Ctrl+O** opens **Repository Center** and may list on first open while signed in. Opening the repository list still must not open sockets (2026-10-06) |
| 0.1.139 | **Clone & Archive** fetches one repository into a temporary folder, writes the archive, and deletes that folder. No other GitHub write (2026-10-06) |
| 0.1.138 | **Restore** is local. It is hidden when a matching worktree exists. **Relink** writes origin and upstream in the local config only (2026-10-06) |
| 0.1.137 | **Delete Archive…** trashes the zip after an other-copy check. The last copy requires the repository name. GitHub is not changed (2026-10-06) |
| 0.1.136 | GSettings `stop-automatic-archive-updates` (default false). Background archive rewrites do not run on quit (2026-10-06) |
| 0.1.135 | Writes: close refuses an uncommitted tree. **Update Archive** rewrites the zip and does not trash. Unpushed commits are a notice (2026-10-06) |
| 0.1.134 | Writes: archive zip includes `.git-mgr/archive.json` (HEAD, fingerprint, slug, remote URL without userinfo, date, app version; no token) (2026-10-06) |
| 0.1.133 | Writes: **Archive & Close** saves the open editor, then unloads the open worktree before `gio` trash. The dirty warning is not a destructive button (2026-10-05) |
| 0.1.132 | Writes: Archive zip under `{projects}/archives/`; trash after verify or confirm; Restore stays inside the projects folder and does not create symlinks (2026-10-05) |
| 0.1.131 | Writes: Export does not follow a symlink into `.git/`, `.git-mgr/`, or an ignored or excluded path (2026-10-05) |
| 0.1.130 | Writes: Export follows an in-worktree symlink and stores the target bytes. A target outside the worktree is skipped (2026-10-05) |
| 0.1.129 | Writes: **Export Repository…** writes a user-chosen zip (sanitized `.git/`, non-ignored worktree, `.git-mgr/data/**`; no caches, undo file, or tokens; cancel leaves no partial file) (2026-10-05) |
| 0.1.128 | Writes: **Icon info** overwrites `{workdir}/.git-mgr/data/README.md` (repository name, folder, icon path, optional GitHub slug; no tokens) (2026-10-05) |
| 0.1.127 | Writes: Files may open and save `{workdir}/.git-mgr/data/**` only. `.git-mgr` and `data` cannot be created, renamed, or deleted from Files. `github/`, `worklist/`, and `library.json` stay hidden. Status still omits `.git-mgr` (2026-10-05) |
| 0.1.126 | Writes: **Choose SVG…** writes only `{workdir}/.git-mgr/data/icon.svg` (SVG bytes; other paths and non-SVG picks are refused) (2026-10-04) |
| 0.1.125 | Untrusted content: `{workdir}/.git-mgr/data/icon.svg` uses the preview SVG path (resvg, no external href, 64 KiB). A bad file keeps the themed icon (2026-10-04) |
| 0.1.124 | Committing a Pull's conflict resolution runs one follow-up Pull. Clean files are not conflicted. An ordinary commit does not pull (2026-10-03) |
| 0.1.123 | Confirmed Pull clears an open merge when nothing is conflicted and the worktree is clean, then merges. Conflicts and uncommitted files stay (2026-10-03) |
| 0.1.122 | **Stage resolution** writes the Result and stages it without a dialog. Still jailed off `.git`, with no hooks (2026-10-03) |
| 0.1.121 | Network: the one-repository check fetches when the advertised tip is not local, without merging or checking out, so Pull can show the commit count. Repository Management's refresh icon is that check. Not a timer or tab enter (2026-10-03) |
| 0.1.120 | Network: GitHub Center **Refresh** repeats `ls-remote` for the open worktree and the viewed clone, not every row. Writes: confirmed Pull fast-forward checks that tree out before moving HEAD (2026-10-03) |
| 0.1.119 | Secrets/Network: an explicit GitHub action may POST `grant_type=refresh_token` once and retry. Not on open, timer, tab enter, or FileMonitor. A rejected refresh still asks to sign out and sign in (2026-10-03) |
| 0.1.118 | Writes: Open Repository **Create New** makes one folder under the projects grant after confirm, then Initiate Git after the Name/Email confirm (2026-09-27) |
| 0.1.117 | After-bar **Edit** opens the worktree path in the Files editor. It does not launch the desktop handler (2026-09-27) |
| 0.1.116 | Opening a file restores `.git-mgr/worklist/undo.json` when the bytes match the saved baseline. A mismatch drops that path only (2026-09-27) |
| 0.1.115 | Settled Files edits write `.git-mgr/worklist/undo.json`. Opening a file does not restore that history. Never tokens (2026-09-27) |
| 0.1.114 | `.git-mgr/worklist/undo.json` may hold per-file undo text. The editor does not read or write it yet. Never tokens (2026-09-27) |
| 0.1.113 | Refresh and the first GitHub Center list may delete a github.com remote on `GET /repos/…` 404. Local commits stay. Not tab enter (2026-09-26) |
| 0.1.112 | Writes: About **Save** sets `pending` on `.git-mgr/data/about.json`, or `.git-mgr/data/about-pending.json` when the repository is not cloned. Network: description `PATCH` is the **Save** click only (2026-09-25) |
| 0.1.111 | Writes: silent `{workdir}/.git-mgr/data/about.json` (local About description only; uploaded when the GitHub repository is created) (2026-09-25) |
| 0.1.110 | Network: viewing one cloned repository in GitHub repositories runs one `ls-remote` for that worktree. **Pull / Push** shows the commit count. Listing the catalog still does not fetch those rows (2026-09-25) |
| 0.1.109 | Network: selecting a catalog row does not `ls-remote`. **Pull / Push** beside **Open** is the explicit fetch. List highlight for commits to push is local (2026-09-25) |
| 0.1.108 | Network: catalog **Pull / Push** is an explicit click (fetch, then pull or confirmed push). Listing the catalog does not fetch those rows (2026-09-25) |
| 0.1.107 | The public GitHub App client ID ships in the binary. It is not a token or client secret. Preferences does not show it (2026-09-25) |
| 0.1.106 | Sign-in uses a saved public GitHub client ID when the build has none. Preferences still does not show the field (2026-09-25) |
| 0.1.105 | Preferences no longer accepts a GitHub client ID. `github-account` off blocks sign-in and clears a signed-in session (2026-09-25) |
| 0.1.104 | GSettings `pin-root-readme` (default off) may pin root `README.md` into `.git-mgr/worklist/pins.json` on repository open (2026-09-25) |
| 0.1.103 | Writes: silent `.git-mgr/worklist/pins.json` for Worklist pins (relative paths only; a commit does not clear them) (2026-09-25) |
| 0.1.102 | Writes: Files editor auto-save is a continuous jailed worktree write (no per-save confirm, no git add, no hooks). Commit, GitHub discard, and Restore stay confirmed (2026-09-22) |
| 0.1.101 | Untrusted content + Libraries: PDF first page via hayro; raster/SVG `image`/`resvg`; not poppler-glib / WebKit (2026-09-20) |
| 0.1.100 | Writes: GitHub Undo last commit hidden when published; classify is local git2 (2026-09-20) |
| 0.1.99 | Writes: Files OS paste/drop (FileList and text/uri-list) stays jailed; dest symlink escape refused (2026-09-20) |
| 0.1.98 | Untrusted content: jailed image/PDF preview (poppler-glib cairo; no WebKit; no SVG network) (2026-09-20) |
| 0.1.97 | Writes: missing identity prompts the Initiate Git Name/Email form; local only after Save (2026-09-20) |
| 0.1.96 | Writes: local user.name/email when a GitHub clone has no signature (stash/commit/merge) (2026-09-20) |
| 0.1.95 | Network: first signed-in account slide-down may `ls-remote`; Pull still confirmed; tab enter still no sockets (2026-09-20) |
| 0.1.94 | Network: Ctrl+O GitHub-mark pulse is local ahead/behind, not `pushed_at` (2026-09-20) |
| 0.1.93 | Network: Ctrl+O GitHub-mark pulse is local unpublished/`pushed_at` only (2026-09-20) |
| 0.1.92 | Writes: silent `.git-mgr/github/catalog-about.json` after a catalog About GET (2026-09-20) |
| 0.1.91 | Network: catalog Pull fetches then merges in one click after `ls-remote` (2026-09-20) |
| 0.1.90 | Network: selecting a cloned Ctrl+Shift+O catalog row may `ls-remote` off the UI thread; Fetch/Pull still wait for that button (2026-09-20) |
| 0.1.89 | Confirmed HTTPS github.com clone may use in-memory OAuth like Fetch/Push (2026-09-20) |
| 0.1.88 | Network: selecting a Ctrl+Shift+O catalog row may GET About (2026-09-20) |
| 0.1.87 | Writes: silent `.git-mgr/github/repos.json` after an explicit catalog list; Network: catalog GET is off the UI thread (2026-09-20) |
| 0.1.86 | Writes: silent `.git-mgr/library.json` after a local Ctrl+O snapshot; Network: `pushed_at` is copied from an explicit list only (2026-09-20) |
| 0.1.85 | Network: first open of the Ctrl+O GitHub catalog may list; Ctrl+O open still must not (2026-09-20) |
| 0.1.84 | GUI does not POST refresh; expired tokens need Sign in (2026-09-20) |
| 0.1.83 | Network: Create Name GET is debounced on a worker while the dialog is open (2026-09-19) |
| 0.1.82 | Network: confirmed Create GET /repos/{owner}/{name} to refuse a duplicate Name (2026-09-19) |
| 0.1.81 | Writes: silent `.git-mgr/github/about.json` (public About only); Files/status omit `.git-mgr`; About GET off UI thread (2026-09-19) |
| 0.1.80 | Writes: GitHub About description PATCH from Edit Save (2026-09-19) |
| 0.1.79 | Network: first account slide-down GET About; Writes: About description PATCH on focus-out (2026-09-19) |
| 0.1.78 | Writes/Network: confirmed Create-and-push (create, origin if missing, push; no silent list) (2026-09-19) |
| 0.1.77 | Writes: confirmed GitHub-tab Discard all of every unstaged path (2026-09-18) |
| 0.1.76 | Package version 0.3.0; YAML description current-content (2026-09-18) |
| 0.1.75 | Writes: confirmed GitHub-tab soft undo may stash overlapping uncommitted files (2026-09-17) |
| 0.1.74 | Writes: confirmed one-path stash drop leaves sibling stash blobs (2026-09-16) |
| 0.1.73 | Writes: GitHub-tab stash save runs on the Stash control (no second dialog) (2026-09-16) |
| 0.1.72 | Writes: one-path unstash leaves sibling stash blobs (2026-09-16) |
| 0.1.71 | Writes: stash pop resolves duplicate paths (newest suggested; keep current/stashed/review each) (2026-09-14) |
| 0.1.70 | Writes: confirmed GitHub-tab stash of one status path (2026-09-14) |
| 0.1.69 | Writes: confirmed Files-tab copy of a Versions blob into the current worktree file (unstaged; not History Restore) (2026-09-13) |
| 0.1.68 | Writes: confirmed Files-tab restore of a Versions blob onto the worktree (unstaged; not History Restore) (2026-09-13) |
| 0.1.67 | Writes: confirmed GitHub-tab soft undo of the last unpublished commit (not Hard Restore) (2026-09-13) |
| 0.1.66 | Stash save is staged paths only (2026-09-13) |
| 0.1.65 | Stash save requires staged paths; untracked files stay (2026-09-13) |
| 0.1.64 | GitHub-tab stash save, pop, and drop are confirmed (2026-09-13) |
| 0.1.63 | GitHub-tab discard hunk is confirmed (worktree bytes for that hunk) (2026-09-13) |
| 0.1.62 | GitHub-tab discard unstaged is confirmed (worktree ← index; untracked unlink) (2026-09-13) |
| 0.1.61 | Closing a Tools tab ends that PTY; busy-tab close is confirmed (not `kill`) (2026-09-12) |
| 0.1.60 | Task-complete notify: basename only; local freedesktop complete sound (2026-09-13) |
| 0.1.59 | Tools busy probe: descendant tree only, capped `/proc` reads, argv-exact inhibit, no `kill` (2026-09-13) |
| 0.1.58 | Grok turn = `systemd-inhibit --why=agent turn in progress` cmdline (2026-09-12) |
| 0.1.57 | Grok idle: CPU/I/O/timer/child-wait; idle sockets are not work (2026-09-12) |
| 0.1.56 | Grok-style TUI idle: no PTY output/CPU and poll/tty wait (2026-09-12) |
| 0.1.55 | Tools busy probe prefers `/proc/<shell>/stat` tpgid (read-only); ioctl fallback (2026-09-12) |
| 0.1.54 | Tools busy probe is `TIOCGPGRP` on the app PTY; no `/proc` execution (2026-09-12) |
| 0.1.53 | Dropped starter-tree runtime row; wrapper tree is gone (2026-09-11) |
| 0.1.52 | Package version line 0.2.0 (2026-09-11) |
| 0.1.51 | Density: trust table cites CLI-GUIDE; unique privilege/network/secrets/writes only (2026-09-11) |
| 0.1.50 | GitHub sidebar **section** removed; tab enter still must not open sockets; clone/refresh stay on Ctrl+O GitHub expand |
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
