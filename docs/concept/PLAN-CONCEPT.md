# Native GNOME Git History Viewer — Architecture & Dependencies

## 1. Fundamental Architecture Concept

**Goal**: A simple, native Debian GNOME application that provides a clean Source Control–style view of Git history (commit list + diff/message preview) with syntax highlighting. Inspired by VS Code Source Control but built as a lightweight GTK4/libadwaita app.

**Core design**:
- Single main window with split layout (left: commit list, right: preview pane).
- Preview pane uses GtkSourceView for syntax-highlighted diffs and code.
- Git operations handled via libgit2 (through the `git2` crate).
- Credentials and privacy: [SECURITY.md](../../SECURITY.md) (no app-side store; v1 local-only; Restore is confirmed).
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
  libgit2-dev \
  libsecret-1-dev \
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
| `libgit2-dev`            | Low-level Git library                        |
| `libsecret-1-dev`        | Optional: GNOME keyring integration          |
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
| `gh` (GitHub CLI)    | Only if you want to fall back to CLI for GitHub auth |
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
│  HeaderBar with repo path / branch / actions (P3)            │
└──────────────────────────────────────────────────────────────┘
```

**Data flow**:
1. Open repository with `git2::Repository`.
2. Walk commits → one-line expander rows (no wrap).
3. Expand a commit → file list + monospace message (untrusted data).
4. Select a file → before/after `sourceview5::View` (guessed language).
5. Push/pull is **not** v1. When added: explicit user action and `auth-git2::GitAuthenticator` — update [SECURITY.md](../../SECURITY.md) in the same change set.

---

## 6. Security Model (Credentials)

Canonical owner: **[SECURITY.md](../../SECURITY.md)**. Do not keep a second full trust boundary here.

v1: local history; no credential store; no network. Restore is a confirmed one-branch move (hard reset only if that branch is HEAD). `auth-git2` only when fetch/push exists.

---

## 7. Recommended Installation Command (all-in-one)

`libsecret-1-dev` and `librust-auth-git2-dev` are for later fetch/push ([SECURITY.md](../../SECURITY.md)), not v1 local history.

```bash
sudo apt update
sudo apt install \
  libgtk-4-dev libadwaita-1-dev libgtksourceview-5-dev \
  libgit2-dev libsecret-1-dev \
  librust-gtk4-dev librust-libadwaita-dev librust-sourceview5-dev \
  librust-git2-dev librust-auth-git2-dev \
  pkg-config meson ninja-build build-essential git
```

---

## 8. Next Practical Steps

Live execution: [docs/WORKBOARD.md](../WORKBOARD.md). Comprehensive OOO: [docs/plan/foundations-v1/OOO.md](../plan/foundations-v1/OOO.md). Remaining P3 is window HeaderBar **repo path** and **XDG recents**; branch chrome already lives on the Git History header.

P0 already instantiated [gnome-app-wrapper](../gnome-app-wrapper/README.md) (GTK 0.11 / libadwaita 0.9). Do **not** use the crate versions in §3 as a pin, and do not copy-out again.

`auth-git2` only when fetch/push exists (same change set as [SECURITY.md](../../SECURITY.md)) — **not** this program.
