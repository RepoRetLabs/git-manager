---
title: "Native GNOME Git History Viewer — Architecture & Dependencies"
description: Planned GTK 4 Git Manager architecture, Debian and Rust stack, GitHub/Repository/History chrome with Repository|Commits tabs, History last on both tabs, tree-action row, right-click menu, editable single-pane Repository file with Find/Replace, Save and Discard icons, credential model, and primary-menu GitHub Sign in. Not a substitute for shipped L4 contracts.
version: "1.1.117"
status: current
audience:
  - developers
  - ai-agents
doc_type: concept
related:
  - ../../README.md
  - ../../SECURITY.md
  - ../../kit/RULES.md
  - ../WORKBOARD.md
  - ../gnome-app-wrapper/README.md
last_updated: "2026-09-08"
---

# Native GNOME Git History Viewer — Architecture & Dependencies

Planned GTK 4 Git Manager architecture, Debian and Rust stack, GitHub/Repository/History chrome with Repository|Commits tabs, History last on both tabs, tree-action row, right-click menu, editable single-pane Repository file with Find/Replace, Save and Discard icons, credential model, and primary-menu GitHub Sign in. Not a substitute for shipped L4 contracts.

**Related:** [README.md](../../README.md) · [SECURITY.md](../../SECURITY.md) · [kit/RULES.md](../../kit/RULES.md) · [WORKBOARD.md](../WORKBOARD.md) · [GNOME wrapper](../gnome-app-wrapper/README.md)

## Contents

1. [Fundamental Architecture Concept](#1-fundamental-architecture-concept)
2. [System Dependencies](#2-system-dependencies-install-via-apt)
3. [Rust Crate Dependencies](#3-rust-crate-dependencies-via-cargotoml)
4. [Optional / Supporting Packages](#4-optional--supporting-packages)
5. [High-Level Component Layout](#5-high-level-component-layout)
6. [Security Model (Credentials)](#6-security-model-credentials)
7. [Recommended Installation Command](#7-recommended-installation-command-all-in-one)
8. [Next Practical Steps](#8-next-practical-steps)

---

## 1. Fundamental Architecture Concept

**Goal**: A native Debian GNOME Git application. History viewer (commit list + before/after preview) is shipped. HeaderBar **mode shell** (Changes · History · Conflicts) was M0 — [modes-v2 OOO](../plan/archive/modes-v2/OOO.md). **work-v1** replaced that cluster with a sidebar Changes / History dropdown. **work-v2** replaces the dropdown with History / Changes switcher buttons and a shared sidebar width. Changes (M1), Conflicts (M2), explicit Fetch/Push (M3), and Files worktree discovery (F1) are shipped. **repo-v1** relabels that middle mode **Repository** with tabs Repository \| Commits and a jailed worktree file tree.

**Core design**:
- Single main window. History split: left commit list, right before/after GtkSourceView.
- Sidebar **GitHub / Repository / History switcher buttons** (not HeaderBar icons, not a title DropDown). GitHub sits above Repository; History sits below. A GitHub button at the top of Repository slides up to GitHub; a History button at the bottom of Repository and of Commits (the commit composer sits above History) slides down to History; a Repository button at the top of History slides up. Inside Repository, tabs are **Repository \| Commits**. Commits is local status/stage/confirmed commit. Repository is a worktree file tree (create/delete, copy/paste, drop; jailed off `.git`; filter by ordered path words or globs such as `*.md` (prefix-friendly while typing), keeping ancestor folders of hits without auto-expanding them (Expand All / Collapse All on right-click); the current row uses the system accent and opens on click (markdown files default to Split (Viewer left, Editor right; header Viewer / Split / Editor is a compact slider that fans out on hover, Ctrl+Alt+1/2/3) with document type — 1.6 leading, 0.9em blocks, a 46rem column — H1–H3 underlines, inline code chips, clickable heading and worktree file links, GFM pipe tables that fill their columns, unwrapped syntax-highlighted fenced code with a header Copy control, and document-start YAML front matter as wrapping scheme-colored YAML between rules; Editor is the existing buffer; Tools pane from Split tucks Editor under Viewer and disables Split; Editor-only stays in Editor); header is `./<rel>`, not Before/After). GitHub uses the right file-preview column. On open, dirty or conflicted worktrees show Repository on the Commits tab; a clean tree shows History (never GitHub). Live refresh repeats that switch when History is idle (no file, no expanded commit, no History cursor) and does not leave GitHub; History shows a pending dot on the Repository button while the tree has uncommitted work. A clean Commits list is not left empty: the Repository tab is selected. Merge conflicts are a helper under Commits (ours/theirs/result plus confirmed write and stage).
- Git operations via libgit2 (`git2` crate). Browse and live refresh are local. Fetch and Push are explicit primary-menu actions via `auth-git2`. Push fetches first and pauses if origin has moved; Pull from that pause merges upstream into HEAD. HTTPS github.com remotes may use the signed-in OAuth token as `x-access-token` (not git config); SSH remotes still use the SSH agent. Restore, commit, and conflict resolution are confirmed.
- Credentials and privacy: [SECURITY.md](../../SECURITY.md).
- Native GNOME look & feel via GTK4 + libadwaita.

**Technology stack**:
- Language: Rust
- UI toolkit: GTK4 + libadwaita
- Source highlighting: GtkSourceView 5
- Git library: libgit2 (via `git2` crate)
- Auth helper: `auth-git2`

---

## 2. System Dependencies (install via `apt`)

These provide the C libraries and development headers required at build and runtime.

```bash
sudo apt install \
  libgtk-4-dev \
  libadwaita-1-dev \
  libgtksourceview-5-dev \
  libvte-2.91-gtk4-dev \
  libgit2-dev \
  libsecret-1-dev \
  libsoup-3.0-dev \
  pkg-config \
  meson \
  ninja-build \
  build-essential
```

| Package                  | Purpose                                      |
|--------------------------|----------------------------------------------|
| `libgtk-4-dev`           | GTK4 core widgets and rendering              |
| `libadwaita-1-dev`       | GNOME HIG widgets, styling, adaptive layout  |
| `libgtksourceview-5-dev` | Syntax highlighting widget (GtkSourceView 5) |
| `libvte-2.91-gtk4-dev`   | VTE terminal widget (GTK 4)                  |
| `libgit2-dev`            | Low-level Git library                        |
| `libsecret-1-dev`        | Headers + `libsecret-1.pc`. Runtime `.deb` is `libsecret-1-0` |
| `libsoup-3.0-dev`        | Headers + `libsoup-3.0.pc`. Runtime `.deb` is `libsoup-3.0-0` (TLS via glib-networking) |
| `pkg-config`             | Required for discovering library flags       |
| `meson` / `ninja-build`  | Recommended build system for GNOME apps      |
| `build-essential`        | Compiler toolchain                           |

---

## 3. Rust Crate Dependencies (via `Cargo.toml`)

Add these to your project’s `Cargo.toml`. Most can also be installed system-wide as Debian packages for offline/reproducible builds.

### Core UI & Application
| Crate            | Debian package (if available)     | Purpose                              |
|------------------|-----------------------------------|--------------------------------------|
| `gtk4`           | `librust-gtk4-dev`                | GTK4 Rust bindings                   |
| `libadwaita`     | `librust-libadwaita-dev`          | libadwaita bindings (GNOME HIG)      |
| `sourceview5`    | `librust-sourceview5-dev`         | GtkSourceView 5 bindings             |
| `vte4`           | (Cargo; distro `libvte-2.91-gtk4`) | VTE GTK 4 terminal widget          |
| `glib`           | (pulled in by gtk4)               | GObject / event loop                 |
| `gio`            | (pulled in by gtk4)               | Application & file I/O helpers       |

### Git Integration
| Crate            | Debian package                    | Purpose                              |
|------------------|-----------------------------------|--------------------------------------|
| `git2`           | `librust-git2-dev`                | libgit2 bindings (history, diffs)    |
| `auth-git2`      | `librust-auth-git2-dev`           | Safe authentication for git2         |

### Recommended additional crates
| Crate            | Purpose                                          |
|------------------|--------------------------------------------------|
| `anyhow`         | Convenient error handling                        |
| `thiserror`      | Structured error types                           |
| `once_cell`      | Lazy statics if needed                           |
| `log` + `env_logger` | Simple logging                               |

**Minimal `Cargo.toml` example**:

```toml
[dependencies]
gtk4 = { version = "0.9", features = ["v4_12"] }
libadwaita = { version = "0.7", features = ["v1_5"] }
sourceview5 = "0.9"
git2 = { version = "0.20", features = ["https", "ssh"] }
auth-git2 = "0.5"
anyhow = "1"
```

---

## 4. Optional / Supporting Packages

| Package / Tool       | When to install                                      |
|----------------------|------------------------------------------------------|
| `gh` (GitHub CLI)    | Unused. Sign-in is GitHub App device flow in the app |
| `git`                | Always useful; credential helper configuration       |
| `libssh2-1-dev`      | Usually pulled in by libgit2; explicit if needed     |
| `openssh-client`     | Required for SSH agent usage                         |

---

## 5. High-Level Component Layout

```
┌──────────────────────────────────────────────────────────────┐
│  AdwApplicationWindow (libadwaita)                           │
│  ┌────────────────────┬────────────────────────────────────┐ │
│  │ Commits (expander) │  Before        │  After            │ │
│  │  date + short id   │  (SourceView)  │  (SourceView)     │ │
│  │  subject           │  parent blob   │  commit blob      │ │
│  │  ▾ files…          │                │                   │ │
│  │  ▾ message + meta  │                │                   │ │
│  └────────────────────┴────────────────────────────────────┘ │
│  HeaderBar: F9 sidebar · branch · path button                │
└──────────────────────────────────────────────────────────────┘
```

Chrome: one OverlaySplitView. Sidebar switches **GitHub**, **Repository**, and **History** with pinned buttons and a slide-up/slide-down stack animation (Ctrl+Up / Ctrl+Down move one step). Repository has tabs **Repository \| Commits** (file tree vs status/stage/commit). While GitHub is showing, the right pane is GitHub content (not Before/After) and the local-branch dropdown is hidden. Signed out, the pane offers Sign in with GitHub (existing device flow). Signed in, it shows the public login and a github.com remote parsed from local git config, or that there is none. Entering the mode does not open a socket. **Open on GitHub**, **Compare**, and **Open pull request** launch the current repository in the browser from local remotes and the current branch (no GitHub API; Compare/PR hide when HEAD is detached or unborn). Signed in, **Refresh repositories** lists GitHub repos (`GET /user/repos` all and private, merged with `GET /user/installations/{id}/repositories` and GraphQL `viewer.repositories(privacy:PRIVATE)`). If that list has no private rows, the pane says to **install** the App on the account with All repositories and Metadata (read); Refresh may open `https://github.com/settings/apps`. **Clone** confirms into `{projects-folder}/{name}` via `auth-git2` (not the OAuth token). **Create repository** is a confirmed `POST /user/repos` (no README); optional origin is github.com HTTPS with no token and does not overwrite. **Refresh pull requests** lists open PRs for this repo (`GET /repos/…/pulls`); the right pane shows title and body (read); Open in browser uses an allowlisted `/pull/{n}` URL. **Refresh issues** is the same shell for `GET /repos/…/issues` (PR items omitted; allowlisted `/issues/{n}`). The local-branch dropdown sits on the window HeaderBar to the right of the F9 sidebar button (a dirty Commits view selects the current checkout; walks that ref, does not checkout). HeaderBar **path button** (window overlay flush under the button: **Repositories** then, when signed in, a collapsed **GitHub** expander (expand to list the same GitHub repositories as the GitHub pane, including private; cloned matches get a GitHub mark; opening Ctrl+O does not `GET /user/repos` or read remotes) then **Folders** (first-level directories without `.git`) above Change Repo Folder; Initiate Git on a Folder asks for Name and Email; projects library last-opened then mtime; list height animates from the button; height hugs a short list, else `min(90% of window, space under the button)` and follows resize; button stays visible and joins the list when open; path button 240px, centered in the header (accent border pulses while no repository is open and the window is active; hidden while inactive); dropdown 400px centered under the button; Ctrl+O toggles the list (no focus ring); Up/Down/Home/End move in it; letter keys jump to a matching name; Escape closes and restores focus; does not move the canvas). F9 or Ctrl+[ (left sidebar) and F4 or Ctrl+] (right Tools pane: overlay stays until F4, Ctrl+], last-tab close, or Esc in the pane; does not dim or block the file preview; the pane covers half the file preview and stays even when the window is resized; opening or closing the overlay slides Before and After together so After moves left with the pane; with no file selected the empty preview recenters in the remaining space with the same motion; maximize control and New tab on the left then tabs, no Tools title, pin, or collapse; window-maximize and window-restore enlarge and restore the overlay (larger maximize glyph in the same control size; New tab uses the GNOME `tab-new` icon; maximize width is kept when hiding and showing the pane); `exit` closes the tab and the last tab hides the pane; the full overlay tracks window resize; tab titles follow the VTE window title; each tab is a VTE `$SHELL` in the worktree whose colors follow the GNOME light or dark palette; Ctrl+Shift+T opens a new tab; a session switcher on the right of the tabs (Ctrl+=) cycles worktrees that have an active terminal session (an idle unused shell is not a session; more than two sessions opens a dropdown for Up/Down/Enter); Ctrl+O list rows show a dot to the left of the folder icon when that tree has an active session; a hidden tab id ties each tab to its worktree so switching repositories restores the last tab for that tree (or creates one if the previous tree had a session); while the terminal has focus, arrows and Enter go to the shell) plus the branch dropdown and Fetch/Push are hidden until a repository is open. The primary menu account section (above **Open Repository…**) offers **Sign in with GitHub** / **Sign out** (no HeaderBar avatar; the public Client ID is set on first Sign in or in Preferences). **Open Repository…** (folder chooser) and **Close Repository** live in the primary menu (Close does not quit). History page is the existing OverlaySplitView (`empty` | `open`). Empty is a StatusPage; pick a repository from the path button (not Restore Session). The Repository tab lists the worktree (skip `.git`; New file / New folder / Delete on their own row under the tabs; right-click (menu opens to the right, not in the files scroll) for those plus Copy/Paste/Rename (F2); create/delete/copy/drop jailed) and opens a file in an editable SourceView with display path `./<rel>` (Find/Replace stays in the buffer; Ctrl+S save icon writes jailed worktree bytes; a discard icon restores the buffer; not Before/After). Commits lists live in the sidebar (History-style icon and basename); + stages one file and − unstages one; **Stage all** / **Unstage all** sit on the Unstaged / Staged headings (Unstaged | Stage all and Staged | Unstage all heading rows use a tinted error-red / success-green background; Unstaged heading is error red; Staged heading is success green; Stage all and + are success green; Unstage all and − are error red). Click a path for the same Before / After preview as History (idle status refresh does not re-paint unchanged sides; History paints on file click); Up/Down move between the GitHub button (Enter opens GitHub), files, then the History button (Enter opens History; the next Down selects the first History commit), + stages, − unstages, Ctrl++ stages all, Ctrl+− unstages all (except in the composer); History Up/Down move between the Repository button (Enter opens Repository; the next Down selects the first file), commits, and expanded files; Page Up/Down move the selection by one view; Home and End jump to the first and last list row (not in the composer); Right or Enter expands, Left or Escape deselects a file then collapses; after Escape, arrows continue from the last place; Escape deselects the selected file in Repository, Commits, and History (except in the composer or repository list); the commit composer is one card (subject on the first line with overflow past 50 characters in error color, comment grows and is wrapped to 72 columns on commit, smaller Commit in the comment corner; Ctrl+Enter opens the confirm dialog, Enter confirms). While the index is conflicted, Commits shows a helper (remaining paths + Ours / Theirs / Result) instead of Unstaged / Staged. Live refresh watches `.git` (no silent fetch). History and Repository share one sidebar width (240–300px).

**Data flow**:
1. Open repository with `git2::Repository`.
2. Walk commits → one-line expander rows (no wrap).
3. Expand a commit → file list + monospace message (untrusted data).
4. Select a file → before/after `sourceview5::View` (guessed language).
5. Commits: `git2` status, stage worktree bytes as data, click a path for worktree/index Before/After, confirmed `commit` on the current local branch (two parents when `MERGE_HEAD` is set).
6. Repository tab: list worktree files, confirmed create/delete, copy/paste and drop into a jailed dest (never `.git`). Click a file for an editable SourceView (display path `./<rel>` from the worktree root; Find/Replace; Save icon left of the path, hover reveals Discard over the path; not Before/After).
7. Conflicts: load index stages, edit Result as data, confirmed write and stage.
8. Fetch/Push: explicit primary-menu actions and `auth-git2::GitAuthenticator`. Push fetches, classifies HEAD vs origin, and pauses to Pull when it would not fast-forward. HTTPS github.com may pass an in-memory OAuth `x-access-token`. Live local refresh does not open sockets.

---

## 6. Security Model (Credentials)

Canonical owner: **[SECURITY.md](../../SECURITY.md)**. Do not keep a second full trust boundary here.

Browse and live refresh are local (no sockets). Restore is a confirmed one-branch move (hard reset only if that branch is HEAD). Commit is a confirmed index write. Conflict resolution is a confirmed worktree + index write. Repository-tab create/delete/copy/drop are explicit and jailed to the worktree (never `.git`). Find/Replace edits the buffer only. Editor Save is an explicit jailed overwrite of worktree bytes (not autosave). Editor Discard restores the buffer without writing disk. Initiate Git is a confirmed local init plus local `user.name` / `user.email` (GSettings autofill is identity strings, not secrets). Optional GitHub OAuth access and refresh tokens live in libsecret. GSettings `github-login` is a public login string (empty = signed out). Fetch/Push are explicit. Push fetches first; Pull from a pause is a confirmed merge (no auto-push). HTTPS github.com remotes may use the libsecret access token as `x-access-token` (not written to git config); SSH remotes still use the SSH agent.

---

## 7. Recommended Installation Command (all-in-one)

`libsecret-1-dev` / `libsoup-3.0-dev` are **build** packages (`*.pc` + headers). The shipped `.deb` Depends the runtime SONAMEs `libsecret-1-0` and `libsoup-3.0-0` plus `glib-networking` for soup TLS. Meson `dependency('libsoup-3.0')` is the pkg-config module, not the apt package `libsoup-3.0-0`. `librust-auth-git2-dev` is for Fetch/Push ([SECURITY.md](../../SECURITY.md)).

```bash
sudo apt update
sudo apt install \
  libgtk-4-dev libadwaita-1-dev libgtksourceview-5-dev \
  libvte-2.91-gtk4-dev libgit2-dev libsecret-1-dev libsoup-3.0-dev \
  librust-gtk4-dev librust-libadwaita-dev librust-sourceview5-dev \
  librust-git2-dev librust-auth-git2-dev \
  pkg-config meson ninja-build build-essential git
```

---

## 8. Next Practical Steps

Live execution: [docs/WORKBOARD.md](../WORKBOARD.md). Left pane tabs: [nav-v1](../plan/nav-v1/OOO.md) (S0 parked inventory). Markdown Preview typography: [md-v2](../plan/archive/md-v2/OOO.md) (S0–S3 shipped). Native markdown viewer: [md-v1](../plan/archive/md-v1/OOO.md) (S0–S3 shipped). Repository tree filter polish: [repo-v6](../plan/archive/repo-v6/OOO.md) (S0–S2 shipped). Repository tree filter: [repo-v5](../plan/archive/repo-v5/OOO.md) (S0–S2 shipped). Tools overlay polish: [pane-v2](../plan/archive/pane-v2/OOO.md) (S0–S3 shipped). Repository chrome: [repo-v4](../plan/archive/repo-v4/OOO.md) (S0–S4 shipped). Predecessor chrome: [repo-v3](../plan/archive/repo-v3/OOO.md) (S0–S2 shipped). Repository file editor: [repo-v2](../plan/archive/repo-v2/OOO.md) (S0–S4 shipped). History OOO: [foundations-v1/OOO.md](../plan/foundations-v1/OOO.md) (P0–P5 shipped). Modes: [modes-v2](../plan/archive/modes-v2/OOO.md) (M0–M3 and F1 shipped). Worktree library: [library-v1](../plan/archive/library-v1/OOO.md) (P0–P3 shipped). Sidebar shell: [work-v1](../plan/archive/work-v1/OOO.md) (W0–W3 shipped). Unified panel: [work-v2](../plan/archive/work-v2/OOO.md) (S0–S2 shipped). Right tools pane: [pane-v1](../plan/archive/pane-v1/OOO.md) (S0–S3 shipped; VTE in Tools tabs). Ctrl+O folders + Initiate Git: [library-v2](../plan/archive/library-v2/OOO.md) (S0–S2 shipped). GitHub sign-in: [github-v1](../plan/archive/github-v1/OOO.md) (S0–S3 shipped). GitHub workspace: [github-v2](../plan/archive/github-v2/OOO.md) (S0–S3 shipped). GitHub features: [github-v3](../plan/archive/github-v3/OOO.md) (S0–S6 shipped). Safe Push: [push-v1](../plan/archive/push-v1/OOO.md) (S0–S2 shipped). Ctrl+O GitHub match: [library-v3](../plan/archive/library-v3/OOO.md) (S0–S2 shipped). Ctrl+O GitHub expander: [library-v4](../plan/archive/library-v4/OOO.md) (S0–S1 shipped). Repository \| Commits hybrid: [repo-v1](../plan/archive/repo-v1/OOO.md) (S0–S1 shipped).

F1 is worktree discovery: optional “Open in Git Manager” (`git-manager-nautilus`), gitdir→worktree, in-app picker. GNOME Files keeps Nautilus as `inode/directory`. Not a `.git` document default and not Restore Session.

P0 already instantiated [gnome-app-wrapper](../gnome-app-wrapper/README.md) (GTK 0.11 / libadwaita 0.9). Do **not** use the crate versions in §3 as a pin, and do not copy-out again.

`auth-git2` is used for explicit Fetch/Push ([SECURITY.md](../../SECURITY.md)).
