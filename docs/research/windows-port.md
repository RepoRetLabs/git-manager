---
title: "Windows port — friction and portability habits"
description: Research note on Git Manager as a second payload OS (Windows): GTK vs native host, ranked friction, Tools ConPTY/PowerShell vs VTE, and forward-only habits. Not SECURITY and not a kit Must.
version: "1.1.2"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../SECURITY.md
  - ../../CLI-GUIDE.md
  - ../concept/PLAN-CONCEPT.md
  - ../../kit/rules/architecture.md
  - ../../kit/rules/files.md
  - ../../src/tools/README.md
  - ./core-host-architecture/README.md
last_updated: "2026-10-24"
---

# Windows port — friction and portability habits

Working memory for a **possible** Windows artifact. Shipped product remains Debian 13 GTK 4 ([PLAN-CONCEPT](../concept/PLAN-CONCEPT.md), [SECURITY.md](../../SECURITY.md)). This file is **not** a promise to ship Windows, **not** a workboard program, and **not** a repo-kit Must.

**Related:** [SECURITY](../../SECURITY.md) · [CLI-GUIDE](../../CLI-GUIDE.md) · [PLAN-CONCEPT](../concept/PLAN-CONCEPT.md) · [architecture overlay](../../kit/rules/architecture.md#this-repository) · [files.md](../../kit/rules/files.md) · [tools catalog](../../src/tools/README.md) · [core-host-architecture](./core-host-architecture/README.md)

Do not empty-scaffold `src/windows/` or `src/core/`. Do not fold OS policy packs into `kit/`. One payload OS per artifact: a Windows installer does not inherit Debian ELF certification or `LIBGIT2_NO_VENDOR` as written for apt. Layout target for native hosts: [core-host-architecture](./core-host-architecture/README.md).

---

## Two port shapes

| Shape | Keep | Rewrite |
|-------|------|---------|
| **A. GTK on Windows** (MSYS2 / gvsbuild) | Most of `src/app`, `preview`, GTK `worktree` | Secrets, Tools PTY, packaging, Explorer, paths, certify `--post` |
| **B. Native Windows UI** | Domain *ideas* in `src/git/` (not `files_changes.rs`) | Almost all of `src/app/window/`, `tools/`, `data/`, Nautilus |

**A** is the smaller port and still large. **B** needs a host-free git API that does not exist as a crate today. Do not start B by renaming folders.

---

## What already fights Windows

### Toolkit and ship format

Meson probes pkg-config for gtk4, libadwaita, gtksourceview-5, vte-2.91-gtk4, libsoup-3.0, libsecret-1, libgit2. SECURITY forbids a private/vendored libgit2 so Debian can patch it. Windows must either ship those shared libs or **rewrite the trust row for that artifact only**.

`data/` (desktop, AppStream, hicolor, `git-mgr.1`) and `packaging/linux/debian/deb13/` do not apply. Need an installer (MSIX / WiX + GTK runtime), not a `.deb`. `src/build/certify.py --post` is ELF RELRO / BIND_NOW / PIE — not a PE binary.

### Secrets

OAuth tokens live in **libsecret**. GSettings must never hold tokens. Windows analog is Credential Manager (or a full GNOME stack, which a normal Win32 user will not have). Sign in, Sign out wipe, and HTTPS `x-access-token` for Fetch/Push all go through that store. The portable seam already in tree is `TokenStore` (`MemoryTokenStore` / `LibsecretTokenStore` in `src/github/secret.rs`).

### Tools pane

`src/tools/` is a VTE PTY (`$SHELL` in the worktree). Busy detection uses `ioctl(TIOCGPGRP)`, `/proc/<pid>/`, `systemd-inhibit --who=grok`, and `/usr/share/sounds/freedesktop/stereo/complete.oga`. `process.rs` is `std::os::unix`. VTE on Windows is weak or absent. **Defer Tools** on a first Windows cut. An integrated PowerShell tab is a later **ConPTY host**, not a VTE port — [Integrated terminal on Windows](#integrated-terminal-on-windows-conpty--powershell).

### Paths and jail

`src/worktree/workdir.rs` uses Unix metadata (`std::os::unix::fs::MetadataExt`). Jail: canonicalize inside the worktree, never under `.git`. Windows extras: drive letters, `\\?\`, junctions, case-insensitive default volume, `MAX_PATH`, CRLF / `core.autocrlf`. Files **Properties** (owner/group/Unix mode) is not NTFS ACLs. Library `~/…` labels assume POSIX.

### Session desktop

| Linux (shipped) | Windows |
|-----------------|--------|
| GSettings + schema + XDG | Glib GSettings *if* you install schemas, or another store |
| `git-manager-nautilus` | Explorer verb — still **not** the folder handler |
| `gio` / `.desktop` Open | `ShellExecute` / association for a **file**, not `inode/directory` |
| FileMonitor | GIO if GTK; else `ReadDirectoryChangesW` |
| Adwaita / hicolor symbolics | GTK theme on Windows, or rasters |

### Git network

libgit2 + `auth-git2` can work if a real shared libgit2 is linked. SSH agent vs OpenSSH/Pageant. Git Credential Manager is either the **OS** store (like libsecret) or a forbidden extra keyring — decide in the Windows SECURITY overlay, do not invent a second store in the app. Device-flow Sign in (browser) is the most portable GitHub piece.

### Not the hard part

- `src/git/` walk, status, stash, commit, restore (GTK-free today; no `gtk`/`adw` imports)
- History paging / worker thread
- Markdown IR (`pulldown-cmark`) if GTK widgets stay
- Explicit-network / no WebKit / no hooks — OS-agnostic; keep them

`src/app/window/files_changes.rs` mixes GitHub GTK with stash policy (~3.5k lines). Shape A can keep it. Shape B cannot.

---

## Integrated terminal on Windows (ConPTY / PowerShell)

Same **product idea** as Linux Tools: user-opened tabs, cwd = worktree, no hooks to start a session, Close Repository tears sessions down, confirm close if a command is still running (not `kill`), busy dial is UI-only ([SECURITY.md](../../SECURITY.md) Tools row). Same **engine**: no.

PowerShell is a **shell**, not a terminal. Linux Tools does not implement bash; VTE spawns `$SHELL`. Windows would spawn `pwsh.exe` or `powershell.exe` (or `cmd.exe`) inside **ConPTY** (Windows 10+). Windows Terminal is a separate app (DirectX / WinUI `TermControl`). Do not implement PowerShell inside Git Manager.

| Piece | Linux (shipped) | Windows |
|-------|-----------------|---------|
| Shell | `$SHELL` | `pwsh.exe` / `powershell.exe` (spawned, not written here) |
| Session | POSIX PTY (`VtePty`) | ConPTY (`CreatePseudoConsole`) |
| Widget | VTE in GTK | Not VTE. WinUI can embed `Microsoft.Terminal.Control`; GTK has no first-class equivalent |
| Busy | `TIOCGPGRP` + `/proc` | Process list / job object / ConPTY clients — rewrite `process.rs` |
| Grok turn | `systemd-inhibit --who=grok` | No analog; a later Windows overlay if that dial ships |
| Sound | Freedesktop `complete.oga` | System sound API, or skip |

**Shape A (GTK on Windows):** overlay chrome in `pane.rs` can stay. `terminal.rs` and `process.rs` cannot. Options are a limited GTK terminal talking ConPTY, a custom ConPTY view, or **external** Windows Terminal (not in-process). VTE-on-Windows is not a drop-in.

**Shape B (native WinUI):** closest *feel* to Linux integration via Windows Terminal’s embeddable control. That is a second UI stack, not a port of VTE.

**Can match later:** Tools overlay, tabs, open only when the user asks, worktree cwd, destroy on Close Repository, confirm busy close, UI-only busy.

**Cannot reuse:** `terminal.rs` (VTE spawn), `process.rs` (Unix busy probe), Grok `systemd-inhibit`, Freedesktop complete-sound path.

**Practical takeaway:** an integrated PowerShell tab is possible and should keep the Linux *rules*. It is not a theme swap of the Debian terminal. Treat it as its own Windows slice (ConPTY + a Windows emulator, busy-detect rewritten). First Windows cut: skip Tools; users run Windows Terminal / PowerShell beside the app. Do not leave the only contract in this note if that slice ships — promote SECURITY / CLI-GUIDE host-only verbs then.

---

## Ranked friction

| Rank | Item | If ignored |
|------|------|------------|
| 1 | GTK/libadwaita/VTE/libsecret + installer | No runnable app |
| 2 | Secret store | Sign in / HTTPS push broken or unsafe |
| 3 | Tools `/proc` + PTY (ConPTY rewrite, not VTE) | Compile fail or a fake terminal |
| 4 | Path jail / case / CRLF | Wrong files, broken Restore/Save |
| 5 | Schemas / icons / Explorer | Runs but not installed |
| 6 | ELF certify + `.deb` | Irrelevant; do not fail the Linux tree |
| 7 | Nautilus | Optional on Linux; skip on Windows v1 |

---

## Suggested Windows v1 scope (if that program opens)

Ship: open worktree, History, Files tree, GitHub status/commit, explicit Fetch/Push, device-flow Sign in.

Defer: Tools VTE and any ConPTY/PowerShell host, Explorer extension, POSIX Properties, Grok busy dial, Nautilus Python inventory, Debian packaging. A later Tools cut is ConPTY + spawned `pwsh`, not VTE.

---

## What to do *now* (efficiency, not a port)

No layout program. No kit change. Habits when already touching a file:

| Do | Do not |
|----|--------|
| Keep new git domain logic in `src/git/` (GTK-free) | Grow stash/commit policy inside `files_changes.rs` unless the task is that chrome |
| Keep new secret I/O behind `TokenStore` | Store tokens in GSettings, git config, or a new ad-hoc file |
| Keep new PTY/`/proc` and any later ConPTY host in `src/tools/` | Call `/proc`, `TIOCGPGRP`, or `CreatePseudoConsole` from `git/` or `workdir`; implement PowerShell; embed Windows Terminal as if it were VTE |
| Prefer `std::fs` / `std::path` in jail helpers when the logic is OS-agnostic | Add more `std::os::unix` to `git/` without a Windows note here |
| Mark host-only verbs in CLI-GUIDE only when behavior ships | Promise Windows in SECURITY or README |
| One payload OS: Windows trust/packaging is a **new** overlay | Copy `LIBGIT2_NO_VENDOR` / ELF `--post` onto a PE as if it were Debian |

`src/git/` is already the best accidental core. `TokenStore` is already the secret seam. Tools and libsecret are already isolated modules. That is enough until a Windows artifact is real.

When a Windows ship is real: new SECURITY runtime row, CLI-GUIDE host-only verbs, installer (not `packaging/linux/debian/deb13/`), certify `--post` for PE or skip with OverallPass rules documented. Promote from this note; do not leave the only contract here.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.1.2 | Debian payload path is `packaging/linux/debian/deb13/` (2026-10-24) |
| 1.1.1 | Cite core-host-architecture for the native-host layout target (2026-10-24) |
| 1.1.0 | Tools: ConPTY/PowerShell vs VTE; first cut still defers the host (2026-09-20) |
| 1.0.0 | Export of 2026-09-18 Windows friction discussion; efficiency habits only |
