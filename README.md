# Git Manager

Native GNOME Git history viewer for Debian — accordion commit history and a per-file before/after preview, not a full IDE.

## Overview

Git Manager (`git-manager`, CLI `git-mgr`, application ID `io.github.gitmanager.GitManager`) is a GTK 4 + libadwaita app that walks a local Git repository, expands a commit to its files and message, and previews each file before and after. Open a worktree folder, a `.git` directory, or a gitdir file; the app resolves the worktree and does not execute gitdir contents. Optional GNOME Files “Open in Git Manager” is a separate `git-manager-nautilus` package. The HeaderBar path button (Ctrl+O toggles) opens an overlay dropdown of **Repositories** (first-level worktrees under a user-chosen projects folder, path only; not a sandbox; last-opened first then last modified) then, when signed in, a collapsed **GitHub** expander (expand to list the same GitHub repositories as the GitHub pane, including private; matching local clones get a GitHub mark) then **Folders** (first-level directories without `.git`) above **Change Repo Folder**. Opening Ctrl+O does not contact GitHub. **Initiate Git** on a Folder asks for Name and Email, writes local Git identity, and remembers those strings for next time. A dot to the left of the folder icon means that worktree has an active Tools terminal session. The path button is 240px, centered in the header; the list is 400px and centered under the button. While no repository is open and the window is active, that button’s border pulses in the system accent color. The ring is hidden while the window is inactive. Ctrl+O does not draw a focus ring on the button or list rows. Arrow keys move in the list; letter keys jump to a matching name. The dropdown does not move the window content. It does not restore the last session. After a repository is open, F4 or Ctrl+] (or the HeaderBar tools button) opens a right Tools pane: the overlay stays until F4, Ctrl+], last-tab close, or Esc in the pane; it does not dim or block the file preview (scroll still works). The pane covers half the file preview and stays even when the window is resized. Opening or closing the overlay slides Before and After together so After moves left with the pane. With no file selected, the empty preview recenters in the remaining space with the same motion. The pane chrome is a maximize control and New tab on the left, then tabs; there is no Tools title, pin, or collapse. Maximize expands the overlay to the whole preview; restore returns it to half (window-maximize and window-restore icons; larger maximize glyph in the same control size). New tab uses the GNOME Terminal tab-new icon. Maximize width is kept when hiding and showing the pane. `exit` in a shell closes that tab; the last tab hides the pane. Tab titles follow the terminal window title. Each tab is a VTE terminal (`$SHELL` in the open worktree) whose colors follow the GNOME light or dark palette (and the system accent for selection). Ctrl+Shift+T opens a new tab. A session switcher on the right of the tabs (Ctrl+=) cycles worktrees that have an active terminal session; with more than two sessions it opens a dropdown (Up/Down/Enter). An idle unused shell is not a session. Each tab has a hidden id for its worktree: switching repositories restores the last tab for that tree, or creates one when the previous tree already had a session. While that terminal has focus, arrows, Enter, and the sidebar-mode shortcuts go to the shell (Esc still hides the overlay; F4, F9, Ctrl+[, and Ctrl+] still toggle the panes). After a repository is open, the sidebar switches GitHub, Repository, and History with buttons (GitHub at the top of Repository; History at the bottom of Repository and of Commits (the commit composer sits above History); Repository at the top of History and at the bottom of GitHub) and a short slide animation (Ctrl+Up / Ctrl+Down move one step; F9 or Ctrl+[ shows or hides the sidebar). GitHub uses the right file-preview column. Signed out, that pane offers Sign in with GitHub (same device flow as the primary menu). Signed in, it shows the public login and a github.com owner/repo parsed from local remotes, or that this repository has no github.com remote. Entering GitHub mode does not open a socket. **Open on GitHub**, **Compare**, and **Open pull request** open the current github.com repository in the browser from local remotes and the current branch (Compare and Open pull request hide on a detached or unborn HEAD). Signed in, **Refresh repositories** lists GitHub repos including private ones the installed App can see; **Clone** confirms into the projects folder (Git credentials, not the sign-in token). **Create repository** confirms an empty github.com repo and may set origin (HTTPS, no token) on this tree or a new projects folder. **Refresh pull requests** lists open PRs for this repository; select a row to read title and body, or open it in the browser. **Refresh issues** lists open issues the same way (not pull requests). The local-branch dropdown sits on the window HeaderBar to the right of the sidebar button; uncommitted work selects the current checkout (does not checkout). A dirty or conflicted repo opens on Repository (Commits tab); a clean tree opens on History. Live refresh follows that rule when History is idle (no file, no expanded commit, no History cursor): a clean tree switches to History; new uncommitted files switch to Repository (Commits). Expanding a commit is activity and does not switch away. While History is showing and there is uncommitted work, a dot sits to the left of the Repository button. Repository has tabs Repository | Commits. The Repository tab lists the worktree as a folder tree (not `.git`); click a file for a single-pane editor with that `<repo>/<rel>` path (edit, undo/redo, Find/Replace, Ctrl+S save icon left of the path (hover reveals Discard and shifts the path); not Before/After). New file (Ctrl+N) / New folder (Ctrl+Shift+N) / Delete on their own row under the tabs, right-click (menu opens to the right, outside the files scroll) for the same actions plus Copy/Paste/Rename (F2), Ctrl+C / Ctrl+V, and drag-drop copy into the selected folder (paths outside the worktree are refused). After the last commit the Commits list is not left empty: the Repository tab is selected. Commits lists unstaged and staged files like History (icon and name); Unstaged | Stage all and Staged | Unstage all sit on tinted heading rows; + / Stage all (green) and − / Unstage all (red) update the index; click a path for Before/After. In Commits, Up/Down move between files, + stages the selected file, − unstages it, Ctrl++ stages all, and Ctrl+− unstages all (not while typing in the composer). Up past the first file focuses the GitHub button; Enter opens GitHub. Down past the last file focuses the History button; Enter opens History. In History, Up/Down move between commits and expanded files; Up past the first commit focuses the Repository button; Enter opens Repository. After that switch, Down selects the first file or commit. Page Up/Down move the selection by one view; Home and End jump to the first and last row (not in the composer). Right or Enter expands a commit (Enter then opens the first file, or re-selects a parked file); Left or Escape deselects a file, then collapses the commit. After Escape, arrows continue from the last place instead of jumping to the ends of the list. Escape deselects the selected file in Repository, Commits, and History (not in the composer or repository list). In the Repository tab, Right expands a folder, Left collapses or goes to the parent, Ctrl+C copies, Ctrl+V pastes, and Delete confirms delete. The commit composer is one sidebar card: subject on the first line (characters past 50 turn red), a thin separator, a comment that grows while typing (wrapped to 72 columns when committing), and a smaller Commit button in the comment corner (Ctrl+Enter opens the confirm dialog; Enter confirms). Merge conflicts are a helper under Commits (ours/theirs/result, confirmed write). Sign in with GitHub (device flow) is an explicit primary-menu action above Open Repository; the public Client ID is set on first Sign in or in Preferences; Sign out wipes the desktop keyring item. Fetch and Push are explicit primary-menu actions (`auth-git2`). Push fetches first and pauses if origin has moved; Pull from that pause merges upstream into HEAD and does not auto-push. HTTPS github.com remotes may use the signed-in token as `x-access-token` (not written to git config); SSH remotes still use the SSH agent. Close Repository returns to the empty canvas without quitting. History and Repository refresh from local Git state; Commits idle refresh does not reset an unchanged Before/After scroll. Restore is an explicit confirmed move of one local branch (hard reset only when that branch is HEAD). Privacy-first; trust boundary: [SECURITY.md](./SECURITY.md).

Working identity (replace when a real GitHub/GitLab owner exists; never `org.gnome.*`):

| Field | Value |
|-------|--------|
| Application ID / schema / icon | `io.github.gitmanager.GitManager` |
| Project / full name | `git-manager` |
| CLI binary | `git-mgr` |
| Display name | Git Manager |
| GSettings path | `/io/github/gitmanager/GitManager/` |

| You want to… | Start here |
|--------------|------------|
| Understand the product idea | [docs/concept/PLAN-CONCEPT.md](./docs/concept/PLAN-CONCEPT.md) |
| Security and privacy | [SECURITY.md](./SECURITY.md) |
| Maintenance policy | [kit/RULES.md](./kit/RULES.md) |
| GNOME application wrapper | [docs/gnome-app-wrapper/README.md](./docs/gnome-app-wrapper/README.md) |
| Debian packaging / OS rules (resources, not product law) | [debian-application-policy.md](./docs/resources/debian-application-policy.md) · [debian-os-policy.md](./docs/resources/debian-os-policy.md) |

### Use cases

| Use case | What you get | Start here |
|----------|--------------|------------|
| Run the empty shell | Uninstalled Adw window | `./build-aux/run-dev.sh` |
| Commit local changes | Commits tab: click a file for Before/After, stage, confirm commit | Open a repo, then Repository → Commits (switcher at the top of History, or auto on a dirty tree) |
| Resolve merge conflicts | Helper under Commits: ours/theirs/result, confirm write | Open a conflicted repo (Repository opens on Commits) |
| Fetch or push | Explicit Fetch / Push in the primary menu. Push fetches first and pauses if origin has moved. HTTPS github.com may use the signed-in token | Open a repo with a remote |
| Sign in with GitHub | Device-flow Sign in / Sign out in the primary menu. Set the public Client ID on first Sign in or in Preferences → Library. Private repos need the App installed on the account (All repositories, Metadata read), then Refresh | `./build-aux/run-dev.sh`, then primary menu (no repository required) |
| Open from Files | Right-click a worktree → Open in Git Manager | Optional `git-manager-nautilus` package |
| Browse worktree files | Repository tab: hierarchical tree, click opens a single-pane editor with `<repo>/<rel>` (markdown files default to Split (Viewer left, Editor right) with document type — 1.6 leading, 0.9em blocks, a 46rem column — heading underlines, inline code chips, clickable heading and worktree file links, GFM pipe tables that fill their columns, unwrapped syntax-highlighted fenced code (header Copy), and document-start YAML front matter as wrapping scheme-colored YAML between rules; Editor to edit; Tools pane from Split tucks Editor under Viewer and disables Split; Editor-only stays in Editor)); undo/redo, Find/Replace, Ctrl+S save icon left of the path (hover reveals Discard and shifts the path); folders expand/collapse), filter by path words or globs (`*.md`; folders stay collapsed; right-click Expand All / Collapse All), accent highlight matching the system theme, arrows, create/delete, copy/paste, drop | Open a repo, then Repository (auto when the tree is clean) |
| Browse local projects | Path button lists Repositories then a collapsed GitHub expander (same GitHub list as the pane, including private) then Folders. Expand GitHub to load that list and mark matching clones. Initiate Git on a Folder | Click the header path, Ctrl+O (toggle), or Preferences → Library |
| Close the open repo | Empty History page; path button stays; window does not quit | Primary menu → Close Repository |
| Read the concept | Stack, layout, and Git access | [PLAN-CONCEPT.md](./docs/concept/PLAN-CONCEPT.md) |
| Trust boundary | Privacy, credentials, v1 local-only | [SECURITY.md](./SECURITY.md) |
| Start from the GNOME shell | Copy-out GTK 4 + libadwaita wrapper | [gnome-app-wrapper](./docs/gnome-app-wrapper/README.md) |
| Maintain this repo | Authority map, Rust inventory, kit baseline | [kit/RULES.md](./kit/RULES.md) |
| Later kit upgrades | Merge procedure after first adopt | [kit/UPGRADE.md](./kit/UPGRADE.md) |

### What’s included

| Path | Role |
|------|------|
| `SECURITY.md` | Privacy and trust boundary (L4) |
| `crates/app/` | Product crate `git-manager`; CLI binary `git-mgr` |
| `data/` | Desktop, gschema, metainfo, icons, `git-mgr(1)` (`io.github.gitmanager.GitManager.*`) |
| `packaging/debian/` | Vendor `.deb` recipe (`build-deb.sh`); optional `git-manager-nautilus`; do not commit `.deb` files |
| `extensions/nautilus/` | Optional GNOME Files “Open in Git Manager” (separate package) |
| `rustfmt.toml` / `clippy.toml` | Domain B style configs (edition 2021) |
| `kit/` | Portable standards (RULES hub, domain modules, templates) |
| `docs/concept/` | Planned architecture |
| `docs/gnome-app-wrapper/` | Native GNOME app starter (not the product binary) |
| `docs/resources/` | Curated Debian maps (not L4 for this product) |
| `CHANGELOG.md` | Project history |

### Quick start

Uninstalled developer run. Needs Debian `-dev` packages including `libgit2-dev` (CLI binary is `git-mgr`):

```bash
./build-aux/run-dev.sh
```

Vendor `.deb` (Policy/FHS apply to the installed prefix; do not commit `.deb` files):

```bash
./packaging/debian/build-deb.sh
# then, as root:
# dpkg -i packaging/git-manager_0.1.0_amd64.deb
```

Do not compile [docs/gnome-app-wrapper/](./docs/gnome-app-wrapper/README.md) as this product. Language gates: [inventory](./kit/RULES.md#language-surface-inventory). Packaging notes: [packaging/debian/README.md](./packaging/debian/README.md).

### For maintainers

Canonical policy: [kit/RULES.md](./kit/RULES.md). Trust: [SECURITY.md](./SECURITY.md). Certificates: [certification/README.md](./certification/README.md). Packaging: [packaging/debian/README.md](./packaging/debian/README.md). Project history: [CHANGELOG.md](./CHANGELOG.md). License: GPL-3.0-or-later ([LICENSE](./LICENSE)).

---

## Operator prompts

Session load path for **this** repository. Law stays in [kit/RULES.md](./kit/RULES.md). This section is not a second RULES tree and not a product CLI/API contract.

1. Open `kit/RULES.md` — authority map, inventory, operator checklist.
2. Use **declared** inventory rows only (Rust: `cargo fmt --check`, kit clippy, `cargo audit`; Python Nautilus extension: pylint + bandit). Do not treat `meson test` / `cargo test` as Domain A/B. Wrapper under `docs/` is not a declared surface.
3. If a coding agent is used: `kit/agents/HABITAT.md` and root `AGENTS.md` (do not clobber a filled file).
4. If Instruct (PLAN Agent models or `kit/agents/generated/` packs): `kit/agents/OPS.md`. Instruct is **not** enabled.
5. Multi-phase: `docs/WORKBOARD.md` (no `active` program). Archives: `docs/plan/archive/library-v4/`, `docs/plan/archive/library-v3/`, `docs/plan/archive/push-v1/`, `docs/plan/archive/github-v3/`, `docs/plan/archive/github-v2/`, `docs/plan/archive/github-v1/`, `docs/plan/archive/library-v2/`, `docs/plan/archive/pane-v1/`, `docs/plan/archive/work-v2/`, `docs/plan/archive/work-v1/`, `docs/plan/archive/home-v1/`, `docs/plan/archive/library-v1/`, `docs/plan/archive/modes-v2/`. Foundations archaeology: `docs/plan/foundations-v1/OOO.md`. Workspace index: `docs/README.md`. Concept: `docs/concept/PLAN-CONCEPT.md`. Wrapper: `docs/gnome-app-wrapper/`. Debian maps: `docs/resources/` (not L4). Trust: `SECURITY.md` (do not paste into the landing).
