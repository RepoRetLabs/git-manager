# Architecture

Git Manager is a native Debian desktop application. Law at the repository root is `kit/RULES.md`. Trust and safety rules are [SECURITY.md](SECURITY.md). Replacing `kit/` does not edit this file.

## Summary

Git Manager (`git-manager`, binary `git-mgr`, application ID `io.github.gitmanager.GitManager`) is one GTK 4 and libadwaita process for Debian 13. It walks a local Git repository, lists history, and previews a file before and after. Domain logic stays off the widget toolkit. The window, the Linux host, and the preview surface sit at the edge. `src/main.rs` is the composition root.

The supported operating system is Debian. This map names no other operating system, package, or host module. The optional Nautilus extension is a separate package, built from `src/nautilus/`. GitHub network and the secret store run only for an explicit user action.

Package version 0.7.6. Edition 2021. `rust-version` 1.92. License GPL-3.0-or-later.

## Foundational documents

| Document | Owns |
|----------|------|
| [SECURITY.md](SECURITY.md) | Security and safety: privilege, network, secrets, the worktree jail, and untrusted files |

## Workspace Map

```text
git-manager/
├── Cargo.toml              # one package; resolver = "2"; edition 2021; rust-version 1.92; version 0.7.6; exclude src/build/vendor/hayro
├── Cargo.lock              # committed
├── rustfmt.toml            # rustfmt
├── clippy.toml             # clippy allow and deny notes for the declared lint
├── .cargo/config.toml      # LIBGIT2_NO_VENDOR=1; distro libgit2, no private static libgit2
├── meson.build             # GNOME install wrapper; probes gtk4, libadwaita, gtksourceview-5, vte, libgit2, libsoup, libsecret
├── src/
│   ├── main.rs             # AdwApplication entry; binary git-mgr
│   ├── app/                # identity, chrome, settings, theme, window shell
│   ├── git/                # local git2: walk, status, commit, conflicts, restore, fetch, push. No GTK
│   ├── github/             # GitHub JSON shapes for sign-in, clone, and sync. No GTK
│   ├── host/
│   │   └── linux/          # shipped host family: Files tree and editor, libsecret, libsoup, VTE, spell tags, preview widgets
│   ├── library/            # projects folder, recents, clone destination, zip restore
│   ├── markdown/           # widget-free Markdown text
│   ├── preview/            # before/after SourceView, raster, SVG, PDF
│   ├── worktree/           # jailed file tree and ignore rules. No GTK
│   ├── pack/               # zip export. No GTK
│   ├── tools/              # Tools pane model. VTE stays in the Linux host
│   ├── spell/              # spell check. Enchant stays in the Linux host
│   ├── nautilus/           # optional GNOME Files extension; separate package
│   └── build/              # run-dev.sh, certify.py, cargo.sh
├── data/                   # desktop entry, GSettings schema, metainfo, icons, git-mgr(1)
├── packaging/
│   └── linux/
│       └── debian/
│           └── deb13/      # Debian 13 .deb and the optional Nautilus package
└── tests/                  # font configs for card screenshots
```

`src/host/` contains `linux/` only. Do not add a Windows or macOS module under it.

## Verification Pipeline

The checks a change passes on this machine. There is no CI matrix. `src/build/certify.py` runs format, the kit clippy lint, and `cargo audit --no-fetch` before a product compile. Product edits also run the test command. That test command is not the style gate and not the audit gate.

| Check | Command | Purpose |
|---|---|---|
| Format | `cargo fmt --check` | Consistent formatting, no diffs |
| Lint | `cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity` | Declared clippy gate |
| Test | `cargo test --all-targets` | Unit and integration tests on product edits |
| Security audit | `cargo audit --no-fetch` | Known vulnerabilities from the local RustSec database |

## Platform Targets

The desktop target this repository builds and ships. An operating system counts as supported when this table names it.

| OS | Target | Package |
|---|---|---|
| Debian 13 | `x86_64-unknown-linux-gnu` | `.deb` from `packaging/linux/debian/deb13/` |

## Foundational Libraries

The libraries this crate builds on. Each row is a dependency in `Cargo.toml` or a tool the verification pipeline runs.

| Library | Description |
|---|---|
| `gtk4` | GTK 4 widgets. Feature `v4_18`. |
| `libadwaita` | GNOME application shell. Feature `v1_7`. |
| `sourceview5` | GtkSourceView 5 editor and diff view. Feature `v5_16`. |
| `vte4` | VTE terminal. Feature `v0_80`. |
| `git2` / `libgit2-sys` | Distro libgit2. Pins `git2` 0.20.2 and `libgit2-sys` 0.18.1. Features `https` and `ssh`. No vendored libgit2. |
| `auth-git2` | Credentials for an explicit fetch or push. |
| `soup3` | Distro libsoup 3 for explicit GitHub HTTP. |
| `libsecret` | Distro secret store for an explicit GitHub sign-in. |
| `serde_json` | JSON shapes for GitHub and local records. |
| `pulldown-cmark` | Markdown parse. Version 0.10. Widgets stay outside this crate. |
| `image` | JPEG, PNG, and BMP decode for preview. |
| `resvg` | SVG raster for preview. |
| `hayro` | PDF raster for preview. Patched copy under `src/build/vendor/hayro`. |
| `zip` | Archive read and write. |
| `flate2` | Deflate for Markdown print streams. |
| `libc` | POSIX calls: PTY probe in the Linux host, file-open flags in `src/git` and `src/worktree`. |
| `rustfmt` | Formatter. Configured by `rustfmt.toml`. |
| `clippy` | Linter. Configured by `clippy.toml`. |
| `cargo-audit` | RustSec audit, run with `--no-fetch`. |

## Library Positions & Boundaries

Where each library sits. **Owning layer** is where it is used. **Forbidden in** is where it must not be imported.

| Library | Owning layer | Forbidden in | Rationale |
|---|---|---|---|
| `gtk4` / `libadwaita` | `src/main.rs`, `src/app`, `src/host/linux`, `src/preview` | `src/git`, `src/github`, `src/markdown`, `src/worktree`, `src/pack`, `src/library`, `src/tools`, `src/spell` | The widget toolkit stays on the window, the Linux host, and the preview surface. |
| `sourceview5` | `src/preview`, `src/host/linux` | `src/git`, `src/markdown` | The editor widget stays on the preview surface. Markdown text stays widget-free. |
| `vte4` | `src/host/linux` | `src/tools`, `src/git` | The terminal widget stays in the Linux host. `src/tools` keeps the pane model. |
| `git2` / `libgit2-sys` | `src/git`, `src/worktree`, `src/github`, `src/pack`, `src/app`, `src/host/linux` | `src/preview`, `src/markdown` | Distro libgit2 through pkg-config. `LIBGIT2_NO_VENDOR=1`. Callers outside `src/git` open a repository for their own check. |
| `auth-git2` | `src/git` | `src/app`, `src/host/linux`, `src/preview` | Credentials for an explicit fetch or push stay in `src/git`. |
| `soup3` / `libsecret` | `src/host/linux` | `src/git`, `src/app` | HTTP and the secret store stay in the Linux host, behind an explicit GitHub action. |
| `serde_json` | `src/github`, `src/git`, `src/library` | `src/preview` | JSON stays on records and GitHub shapes. The preview surface does not parse JSON. |
| `pulldown-cmark` | `src/markdown` | `src/app`, `src/host/linux` | Markdown parse stays widget-free. |
| `image` / `resvg` / `hayro` | `src/preview` | `src/git`, `src/app` | Decode and raster stay in preview. |
| `zip` | `src/pack`, `src/library` | `src/git` | Archive read and write stay out of the Git module. |
| `flate2` | `src/markdown` | `src/git` | Print-stream deflate stays with Markdown text. |
| `libc` | `src/host/linux`, `src/git`, `src/worktree` | N/A | The PTY foreground probe stays in the Linux host. File-open flags stay with the caller that opens the file. |
| `rustfmt` | `rustfmt.toml`, `src/build/certify.py` | N/A | The format check runs locally. |
| `clippy` | `clippy.toml`, `src/build/certify.py` | N/A | The lint runs locally. It is not a crate dependency. |
| `cargo-audit` | `src/build/certify.py` | N/A | The audit reads the local RustSec database. It is not a crate dependency. |
