# Git Manager

Native GNOME Git history viewer for Debian — accordion commit history and a per-file before/after preview, not a full IDE.

![Screenshot](docs/Screenshot.png)

## Overview

Git Manager (`git-manager`, CLI `git-mgr`, application ID `io.github.gitmanager.GitManager`) is a GTK 4 + libadwaita app. It walks a **local** Git repository, lists commits, and previews each file before and after. Open a worktree, a `.git` directory, or a gitdir file; the app resolves the worktree and does not execute gitdir contents. Optional GNOME Files “Open in Git Manager” is a separate `git-manager-nautilus` package.

After a repository is open, the left pane is **Files \| GitHub \| History**. Opening a repo does not use the network. **Sign in**, **Fetch**, and **Push** are explicit menu actions. In-app verbs, keys, and `git-mgr` invocation: [CLI-GUIDE.md](./CLI-GUIDE.md). Trust (privilege, network, secrets, writes): [SECURITY.md](./SECURITY.md).

Working identity (never `org.gnome.*`):

| Field | Value |
|-------|--------|
| Application ID / schema / icon | `io.github.gitmanager.GitManager` |
| Project / full name | `git-manager` |
| CLI binary | `git-mgr` |
| Display name | Git Manager |
| GSettings path | `/io/github/gitmanager/GitManager/` |

| You want to… | Start here |
|--------------|------------|
| Launch, tabs, keys, Fetch/Push | [CLI-GUIDE.md](./CLI-GUIDE.md) |
| Compile, certify, and run `git-mgr` tests | [docs/resources/cargo.md](./docs/resources/cargo.md) |
| Security and privacy | [SECURITY.md](./SECURITY.md) |
| Architecture / stack | [ARCHITECTURE.md](./ARCHITECTURE.md) |
| Maintenance policy | [kit/RULES.md](./kit/RULES.md) |

### Use cases

| Use case | What you get | Start here |
|----------|--------------|------------|
| Run uninstalled | Adw window | `./src/build/run-dev.sh` |
| Browse history | Accordion commits, Before/After | Open a repo → **History** |
| Edit worktree files | Jailed Files tab editor | Open a repo → **Files** ([CLI-GUIDE.md](./CLI-GUIDE.md)) |
| Compare a file’s past | Files **Versions** versus **Current** | Open a repo → **Files** (header or right-click) |
| File properties | Name, type, size, location, dates, permissions | Files tree right-click **Properties** |
| Copy an old file version into the current file | Confirmed paste over the worktree file; GitHub lists it to commit | Files **Versions** |
| Stage and commit | GitHub tab + confirmed commit | Open a repo → **GitHub** |
| Undo last commit | Confirmed; unpublished tip only; files stay staged; overlapping uncommitted edits are stashed; message returns to the composer | **GitHub** tab |
| Discard unstaged | File back to the index, or delete untracked; **Discard all** under Unstaged | **GitHub** tab (confirmed) |
| Stash work | Stage files, then Stash. Expand a stash to review files; Unstash or Delete | **GitHub** tab |
| Stage or discard a hunk | After header on the GitHub-tab preview | **GitHub** tab Before/After |
| Edit a change in Files | GitHub-tab row opens the Files editor | **GitHub** tab **Edit in Files** |
| Clone public GitHub repositories by URL | **Clone** (**Ctrl+D**) in **Repository Center** queues one or more public `https://github.com/owner/repo` repositories under **Clone from GitHub**, records `.git-mgr/data/clone.json`, and refuses pushes until **Detach from GitHub Source** | **Repository Center** (**Ctrl+Shift+O**) |
| Push | Explicit GitHub-tab action | GitHub account ([SECURITY.md](./SECURITY.md)) |
| Sign in with GitHub | Device flow; tokens in libsecret | Primary menu |
| Open from Files | Right-click a worktree | Optional `git-manager-nautilus` |
| Vendor `.deb` | `/usr/bin/git-mgr` | `./packaging/linux/debian/deb13/build-deb.sh` |
| Review card screenshots (Linux only) | PNGs and `manifest.json` in `target/visual/` | `FONTCONFIG_FILE=$PWD/tests/fonts/card.conf GM_VISUAL=1 xvfb-run -a cargo test -- --ignored card_shots` |

### What’s included

| Path | Role |
|------|------|
| [CLI-GUIDE.md](./CLI-GUIDE.md) | GUI / CLI verbs (L4) |
| [SECURITY.md](./SECURITY.md) | Trust boundary (L4) |
| `src/` | Product crate, Nautilus source, build helpers |
| `data/` | Desktop, gschema, metainfo, icons, `git-mgr(1)` |
| `packaging/linux/debian/deb13/` | Vendor `.deb` recipe; optional Nautilus package |
| `kit/` | Portable standards |
| [CHANGELOG.md](./CHANGELOG.md) | Project history |

### Quick start

Needs Debian `-dev` packages including `libgit2-dev`:

```bash
./src/build/run-dev.sh
```

That launch does not fetch crates or the RustSec advisory database (`CARGO_NET_OFFLINE=true`, `cargo audit --no-fetch`). Seed those caches while online with `CARGO_NET_OFFLINE=false cargo fetch` and `CARGO_NET_OFFLINE=false cargo audit`. GitHub network stays inside the app (Sign in, Fetch, Push, and the other explicit GitHub actions).

Vendor `.deb` (do not commit `.deb` files):

```bash
./packaging/linux/debian/deb13/build-deb.sh
```

Do not compile [docs/gnome-app-wrapper/](./docs/gnome-app-wrapper/README.md) or anything else under `docs/` as this product. Language gates: [inventory](./kit/RULES.md#language-surface-inventory).

### For maintainers

Canonical policy: [kit/RULES.md](./kit/RULES.md). Trust: [SECURITY.md](./SECURITY.md). GUI/CLI: [CLI-GUIDE.md](./CLI-GUIDE.md). Cargo commands: [docs/resources/cargo.md](./docs/resources/cargo.md). Certificates: [certification/README.md](./certification/README.md). License: GPL-3.0-or-later ([LICENSE](./LICENSE)).

---

## Operator prompts

Session load path for **this** repository. Law stays in [kit/RULES.md](./kit/RULES.md). This section is not a second RULES tree and not a product CLI/API contract.

1. Open `kit/RULES.md` — authority map, inventory, operator checklist.
2. Use **declared** inventory rows only (Rust: `cargo fmt --check`, kit clippy, `cargo audit`; Python Nautilus: pylint + bandit). `cargo test --all-targets` is required on product edits and is **not** Domain A/B. The `git-mgr` suite report is `python3 src/build/test_git_mgr.py` ([docs/resources/cargo.md](./docs/resources/cargo.md)). Wrapper under `docs/` is not a declared surface.
3. If a coding agent is used: `kit/agents/HABITAT.md` and root `AGENTS.md` (do not clobber a filled file).
4. If Instruct (PLAN Agent models or `kit/agents/generated/` packs): `kit/agents/OPS.md`. Instruct is **not** enabled.
5. Multi-phase: `docs/WORKBOARD.md` (do not paste live phase tables here). Workspace index: `docs/README.md`. Concept: `docs/concept/PLAN-CONCEPT.md`. Trust: `SECURITY.md`. GUI/CLI: `CLI-GUIDE.md`.
