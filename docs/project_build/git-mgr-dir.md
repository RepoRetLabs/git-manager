---
title: "Worktree .git-mgr directory"
description: Continuity overlay for the reserved worktree-root .git-mgr app directory (layout, allow/deny, GitHub About cache, Ctrl+O library row cache, Worklist pins and undo, per-repository archive updates). Open before adding files under .git-mgr; trust stays in SECURITY.md.
version: "1.0.38"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./continuity.md
  - ../../SECURITY.md
  - ../../src/worktree/mgr.rs
  - ../../src/worktree/clone_record.rs
  - ../../src/github/cache.rs
  - ../../src/worktree/pins.rs
  - ../../src/worktree/undo.rs
  - ../../src/library/archive_pref.rs
  - ../WORKBOARD.md
last_updated: "2026-10-18"
---

# Worktree `.git-mgr` directory

Reserved app directory at the **open worktree root** (`{workdir}/.git-mgr/`). Not `.git`. Open this file before adding a path under it. Trust: [SECURITY.md](../../SECURITY.md). Code: [`src/worktree/mgr.rs`](../../src/worktree/mgr.rs) · [`src/github/cache.rs`](../../src/github/cache.rs) · [`src/worktree/pins.rs`](../../src/worktree/pins.rs) · [`src/worktree/undo.rs`](../../src/worktree/undo.rs) · [`src/library/archive_pref.rs`](../../src/library/archive_pref.rs).

**Related:** [continuity.md](./continuity.md) · [SECURITY.md](../../SECURITY.md) · [mgr.rs](../../src/worktree/mgr.rs) · [cache.rs](../../src/github/cache.rs) · [pins.rs](../../src/worktree/pins.rs) · [undo.rs](../../src/worktree/undo.rs) · [archive_pref.rs](../../src/library/archive_pref.rs) · [WORKBOARD.md](../WORKBOARD.md)

---

## Summary

| Must | Must not |
|------|----------|
| Keep new files on this map in the **same change set** | Store tokens, passwords, or OAuth material |
| Stay inside the worktree; never under `.git` | List `github/`, `worklist/`, or `library.json` in Files or Git status |
| Use public metadata or app-owned UI state only | Treat user jailed create/delete as the write path for cache |
| Cite [SECURITY.md](../../SECURITY.md) for writes/network | Invent a second cache home (XDG) for this tree |

---

## Layout

```
{workdir}/.git-mgr/
  library.json
  archive-auto.json
  data/
    README.md
    about.json
    about-pending.json
    clone.json
    icon.svg
  worklist/
    pins.json
    undo.json
  github/
    about.json
    repos.json
    catalog-about.json
  log/
```

| Path | Function | Writer |
|------|----------|--------|
| `.git-mgr/` | Reserved root. Files lists only `data/`. Status lists `.git-mgr/data` and hides the rest. Staged data is set aside around Pull | App (`create_dir_all` from a leaf below) |
| `.git-mgr/log/` | Failed-save report, created on first use. Hidden from Files, status, and archives. Not committed. | `close_log.rs` |
| `.git-mgr/library.json` | Ctrl+O row snapshot: local status, github.com slug, HEAD Unix time, unpublished ahead and upstream behind (no fetch), optional GitHub `pushed_at` copied from an explicit list. Paints the overlay immediately; a worker refreshes off the GTK thread. Pulse uses ahead/behind, not `pushed_at`. | `src/library/cache.rs` after a local snapshot |
| `.git-mgr/archive-auto.json` | Update archive automatically for this repository. Absent means follow Preferences. Not packed, not fingerprinted. | `src/library/archive_pref.rs` |
| `.git-mgr/worklist/` | Worklist app state. Not GitHub protocol. | `src/worktree/pins.rs`, `src/worktree/undo.rs` |
| `.git-mgr/worklist/pins.json` | Versioned pin list (`version`, `paths`). Worktree-relative paths in pin order. A commit does not clear them. Missing files stay stored and are omitted from the list until the file is back. Never tokens. | Pin, unpin, or **Clear all Pins** |
| `.git-mgr/worklist/undo.json` | Versioned per-file undo (`version`, `files`). Keys are worktree-relative paths. Each file has `floor`, `original`, `undo` (oldest first), and `redo`. Missing, oversized, corrupt, or unknown-version files load empty. Bad paths are skipped. Never tokens. Settled edits write it. Opening the file restores Undo/Redo in the same groups as the open editor when the bytes still match the saved baseline. A different baseline drops that path and keeps the file text. | `src/worktree/editor.rs` via `src/worktree/undo.rs` |
| `.git-mgr/data/` | Permanent app data for this worktree. Not a GitHub cache. Files lists this folder and the files under it, and may open, edit, and save those files. Files may not create, rename, or delete this folder. Later features add files here. | `src/worktree/data.rs` |
| `.git-mgr/data/README.md` | How-to for this worktree. Generated from `src/app/help/repository_icon.md` with the repository name, purpose, the repo-relative path `.git-mgr/data/icon.svg`, and GitHub `owner/name` when known. The app writes it in the background after the repository opens and after **Change icon** when the file is missing or starts with the Git Manager banner. A file without that banner is left alone. **Icon info** uses the same write, then opens Markdown Preview. No local folder, no tokens, and no cache paths. A creation commit of the app-written files may follow; see below. | Open worktree / **Change icon** / **Icon info** via `ensure_repo_icon_readme` |
| `.git-mgr/data/about.json` | Versioned local About (`version`, `description`, `pending`). **Save** writes it. `pending` means a linked repository still needs `PATCH`. Create and push sends this description. Never tokens. | **Save** About, or the Create About field |
| `.git-mgr/data/about-pending.json` | Versioned map (`version`, `repos`: `owner/name` → description) for a GitHub repository that is not cloned here. Written when **Save** cannot finish the send. Cleared after a successful `PATCH`. Never tokens. | **Save** About on a cloud row |
| `.git-mgr/data/clone.json` | Versioned public-clone source record (`0600` atomic write): `source` (`https://github.com/<owner>/<repo>`), `about`, `stars`, `linked` (default `true` when omitted), optional `detached_at` / `restored_at` ISO-8601 UTC timestamps, and `pull_updates`. Written on public URL clone. **Pull** on a linked clone checks the source commits out as the branch history when the only local commits are this file and the app README, and replays other local commits on top of that tip when the replay is clean. A conflict still merges. Changed About text or stars are committed afterwards with `commit_mgr_data_paths`; an unchanged record is committed again only when the source tip does not already contain it. Toggled by **Detach from GitHub Source** (`linked: false`) and **Restore Link** (`linked: true`). When `linked: true` on `HEAD`, all pushes to all remotes are refused; when `linked: false`, pushes to the original `source` remote URL remain refused. Never tokens. | `src/worktree/clone_record.rs`, `src/worktree/clone_refresh.rs`, `src/git/remote.rs`, `src/library/clone_batch.rs` |
| `.git-mgr/data/icon.svg` | Fixed-name repository icon for a **cloned** worktree. When present and valid, replaces the themed mark on the Ctrl+O library row (16px), a cloned Repository Center list row (32px), an unlinked **Open now** or **Local Repositories** row (32px), the Repository Center emblem (128px), and the Repository Management emblem (128px). A cloud row keeps the GitHub mark. The list row stays the Adwaita 50px header. The emblem does not span the 300px preview. The push highlight stays on that row. Conflict Local and Pull marks stay themed. Deleting `icon.svg` clears the painted texture and those marks fall back at once. Cached by absolute path and mtime. Decode with the preview SVG path (64 KiB cap; no external refs). The logo click is **Change icon** and writes only this path. The **⋯** menu also has **Change icon**. A leading spacer matches that button so the logo stays centered; the spacer hides with the menu. Uncloned GitHub icons stay deferred. Never tokens. | User / **Change icon** / Files save under `data/` / AI install into this path |
| `.git-mgr/github/` | GitHub protocol cache. Add siblings here for other GitHub JSON, not at `.git-mgr/` root unless the feature is not GitHub. | `src/github/cache.rs` |
| `.git-mgr/github/about.json` | Versioned About document: `owner`, `name`, `description`, `stars`, `watching`, `forks`. Paints the signed-in slide-down immediately; `GET /repos/…` still runs on first open / Refresh off the GTK thread. | After a successful About GET or PATCH |
| `.git-mgr/github/repos.json` | Signed-in catalog list (`login`, `installation_count`, owner/name/clone_url/private/`pushed_at_unix`). Paints the Ctrl+O GitHub dialog immediately; `GET /user/repos` still runs in the background on first catalog open / Refresh. Never tokens. | After an explicit catalog list |
| `.git-mgr/github/catalog-about.json` | Signed-in catalog About map (`login`, slug → description / stars / watching / forks). Paints the Ctrl+Shift+O preview immediately; `GET /repos/…` runs only when that slug is missing. Never tokens. | After a successful catalog About GET |

Files shows `.git-mgr/` with the Git Manager icon (the expander stays). The Files menu hides Rename and Delete for this folder and for `data/`.
Files under `data/` can still be renamed or deleted.

When adding a file: new row in this table, leaf tests, and [SECURITY.md](../../SECURITY.md) if the trust class changes.

---

## Allow / deny

| Allow | Deny |
|-------|------|
| Public GitHub repo description and counts | Access/refresh tokens, `Authorization` headers, git credentials |
| Atomic JSON write (temp + rename), size-capped read | Silent GitHub sockets (network rules unchanged) |
| Lists `.git-mgr`, `.git-mgr/data`, and files under `data/` (`allow_files_rel`) | No User Files create/rename/delete of the `.git-mgr` or `data` directory nodes (`WorkdirError::AppDir`) |
| Ignore a mismatched `owner/name` or unknown `version` | Writing under `.git/` or outside the worktree |
| Export packs `.git-mgr/data/**` (icon, About, README) even when untracked or excluded | Export packs `github/`, `library.json`, `archive-auto.json`, `worklist/undo.json`, or any token |
| Export follows an in-worktree symlink and stores the target bytes under the link path when that target is a normal push-parity file | Export emits a zip symlink entry, or packs a link target outside the worktree, under `.git/**`, under `.git-mgr/**`, or omitted by ignore or exclude |

Status lists `.git-mgr/data`. Other `.git-mgr` paths stay hidden unless they are conflicted. Staged `.git-mgr/data` is set aside around Pull and restored byte for byte.

When the README carries the app banner and HEAD tracks nothing under
`.git-mgr/data`, the app makes one creation commit of app-written files
only. It includes `.git-mgr/data/README.md` and `.git-mgr/data/clone.json`
when those files exist and differ from HEAD. The icon, About, and every
other file stay out. The repository's Git identity signs it. The message
names the files, states the app version, and ends with
`Generated-by: Git Manager`. It waits and writes nothing when name or
email is unset, HEAD is detached, a merge or rebase is in progress, the
index has conflicts, or the index is locked. The third blocked try is
logged. A missing file is skipped.
The file watch descends into `data/` only. User Files also refuse any path outside `data/`.

Do not add `.git-mgr/` to the user’s `.gitignore` from the app. A user ignore cannot hide `.git-mgr/data`. The rules live in `src/git/status.rs`.

Local archive zips are not stored here. They live in the visible `{projects}/archives/` directory for the projects folder that is selected now. Changing the projects folder lists only that folder's `archives/`. Zips in a previous projects folder stay on disk and show up again if that folder is selected. Each zip stores `.git-mgr/archive.json` (HEAD, worktree fingerprint, slug, remote URL with userinfo removed, date, app version). That file is not written into the worktree. Archive identity JSON is under the platform cache directory (`glib` user cache), keyed by realpath, mtime, size, and a version stamp. There is no sidecar next to the zip.

## Cross-platform

Git Manager targets Windows, macOS, and Linux. Do not create, emit, or depend on symlinks unless the approach is explicitly cross-platform.

Export does not write symlink entries. A worktree symlink is followed and the target's file bytes are stored under the link's path when `canonicalize` stays inside the worktree. A directory link copies that tree, and each entry in it is checked the same way. The canonical directory path is remembered so a cycle stops. Skip and count a target that is outside the worktree, under `.git/**`, under `.git-mgr/**` (a link into `data/**` is skipped because those files are already packed), or omitted by the same ignore and exclude rules as push-parity membership. A tracked file that matches an ignore rule is still packed. A broken or unreadable link is skipped. The success toast counts those skips. The log line is the worktree-relative path only. Zip names use `/`.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.38 | Pull on a linked clone moves the branch onto the source commits. `clone.json` stays its own commit (2026-10-18) |
| 1.0.37 | `log/` holds a local save-failure report, hidden from Files, status, and archives (2026-10-17) |
| 1.0.36 | Add `.git-mgr/data/clone.json` (`source`, `about`, `stars`, `linked`, `detached_at`, `restored_at`, `pull_updates`) for public URL clones, Pull metadata refresh, Detach from GitHub Source, and Restore Link (2026-10-14) |
| 1.0.35 | One creation commit of app-written `.git-mgr/data` files, with trailer `Generated-by: Git Manager` (2026-10-13) |
| 1.0.34 | Status lists `.git-mgr/data`. Staged data is set aside around Pull (2026-10-13) |
| 1.0.33 | User Files cannot create, rename, or delete the `.git-mgr` or `data` directory nodes (`WorkdirError::AppDir`) (2026-10-13) |
| 1.0.32 | A conflicted `.git-mgr` path stays a status row. Other `.git-mgr` paths stay omitted (2026-10-13) |
| 1.0.31 | Per-repository automatic archive choice in `archive-auto.json`. Absent follows Preferences and is not packed (2026-10-08) |
| 1.0.30 | The shared-card emblem stays inside the 300px preview (2026-10-07) |
| 1.0.29 | Repository Center list marks are 32px. The shared-card emblem stays 128px (2026-10-07) |
| 1.0.28 | Repository Center list marks are 40px. The shared-card emblem is 128px (2026-10-07) |
| 1.0.27 | Unlinked **Open now** and **Local Repositories** rows paint `icon.svg` at 16px (2026-10-07) |
| 1.0.26 | Archive zips store `.git-mgr/archive.json` inside the zip. It is not a worktree file (2026-10-06) |
| 1.0.25 | Local archives live in visible `{projects}/archives/`. Identity cache is under the platform cache dir, not beside the zip. A previous projects folder keeps its archives on disk (2026-10-05) |
| 1.0.24 | Export link targets skip `.git/**`, `.git-mgr/**`, and ignored or excluded paths (2026-10-05) |
| 1.0.23 | Cross-platform rule: Export materializes in-worktree symlinks and skips the rest (2026-10-05) |
| 1.0.22 | Export packs `.git-mgr/data/**` and omits caches, `worklist/undo.json`, and tokens (2026-10-05) |
| 1.0.21 | `.git-mgr/data/README.md` is written in the background on open and after **Change icon** unless the file is user-owned (2026-10-05) |
| 1.0.20 | Deleting `icon.svg` restores themed marks. The Files `.git-mgr` row uses the Git Manager icon; Rename and Delete stay hidden on that folder and on `data/` (2026-10-05) |
| 1.0.19 | Cloned GitHub Center list rows and the **On this computer** row paint `icon.svg` at 16px (2026-10-05) |
| 1.0.18 | **Change icon** is the centered logo. **Icon info** writes `data/README.md` and opens it in Markdown Preview (2026-10-05) |
| 1.0.17 | Files lists `.git-mgr/data/**` only. Logo click is **Choose SVG…**. **⋯** holds **Change icon**, **Choose SVG…**, and **Reveal in Files**. Repository Management paints `icon.svg` (2026-10-05) |
| 1.0.16 | **Choose SVG…** writes only `data/icon.svg` (2026-10-04) |
| 1.0.15 | **Change icon** opens the embedded how-to in the Files preview and does not write `icon.svg` (2026-10-04) |
| 1.0.14 | `data/icon.svg` paints the Ctrl+O row and GitHub Center logo (64 KiB, path and mtime cache) (2026-10-04) |
| 1.0.13 | Note paint ships in repo-icons-v1 S1 (2026-10-04) |
| 1.0.12 | Map `data/icon.svg` for cloned-repo icons (repo-icons-v1) (2026-10-04) |
| 1.0.11 | Restored undo steps match the open editor's groups, not each letter (2026-09-27) |
| 1.0.10 | Opening a file restores `worklist/undo.json` when the bytes match the saved baseline (2026-09-27) |
| 1.0.9 | Settled Files edits write `worklist/undo.json`. Open does not restore it (2026-09-27) |
| 1.0.8 | Worklist undo document in `worklist/undo.json` (2026-09-27) |
| 1.0.7 | About `pending` and `data/about-pending.json` for a description that could not reach GitHub (2026-09-25) |
| 1.0.6 | Permanent local About in `data/about.json` (2026-09-25) |
| 1.0.5 | Worklist pins in `worklist/pins.json` (2026-09-25) |
| 1.0.4 | `library.json` stores upstream behind; pulse ignores `pushed_at` (2026-09-20) |
| 1.0.3 | Ctrl+Shift+O catalog About `github/catalog-about.json` (2026-09-20) |
| 1.0.2 | Ctrl+O GitHub catalog `github/repos.json` (2026-09-20) |
| 1.0.1 | Ctrl+O `library.json` row snapshot (2026-09-20) |
| 1.0.0 | GitHub About cache; reserved name; Files/status skip (2026-09-19) |
