---
title: "Target source and packaging map"
description: "Concrete target trees for core domains, host OS families, and packaging channels. Research only; no scaffold obligation."
version: "1.0.2"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ./README.md
  - ./layers.md
  - ./structure.md
  - ./hosts.md
  - ./channels.md
  - ../../../kit/rules/files.md
last_updated: "2026-10-24"
---

# Target source and packaging map

Concrete target trees for core domains, host OS families, and packaging channels. Research only; no scaffold obligation.

**Related:** [index](./README.md) · [layers](./layers.md) · [structure](./structure.md) · [hosts](./hosts.md) · [channels](./channels.md) · [files](../../../kit/rules/files.md)

## Core (shared)

Noun segments stay under `src/`. No GTK, WinUI, AppKit, VTE, libsecret, or GSettings imports.

```text
src/
  git/                 # status, stash, commit, history walks
  github/              # models, device-flow logic, TokenStore trait
  library/             # catalog facts (host-free)
  markdown/            # IR + policy only
  worktree/            # jail rules and data shapes (host-free parts)
  jobs/                # host-free job runner, if kept
```

Example split for Markdown:

```text
src/markdown/                      # core IR + policy
src/host/linux/common/markdown/    # GTK views (today’s widget modules)
src/host/windows/common/markdown/  # later native views
src/host/macos/common/markdown/    # later native views
```

## Host

```text
src/host/
  linux/
    common/
      ui/              # window shell, tabs, dialogs (Adwaita)
      markdown/        # Markdown GTK views
      preview/         # widget mounts that need GTK
      tools/           # VTE + PTY busy probes
      secrets/         # libsecret adapter
      settings/        # GSettings
      fs/              # Unix metadata helpers for the jail
      shell/           # Nautilus bridge notes / glue (package may stay separate)
    debian/            # only Debian-family compile deltas
    arch/              # only Arch-family compile deltas
  windows/
    common/            # WinUI chrome, Credential Manager, ConPTY, Explorer
  macos/
    common/            # AppKit/SwiftUI chrome, Keychain, Finder
```

Prefer `*/common/`. Add `debian/`, `arch/`, or a version folder only when APIs or pins diverge.

## Packaging (payload)

```text
packaging/
  linux/
    debian/
      deb13/           # Debian 13 .deb recipe
    arch/
      <channel>/       # when an Arch payload exists
  windows/
    win11/
  macos/
    <channel>/
```

Channel IDs and trust rows: [channels.md](./channels.md).

## Path shape (kit + this map)

Default: kebab noun leaves under `src/<segment>/` ([files.md](../../../kit/rules/files.md); [structure.md](./structure.md)). Verbs are functions inside the leaf.

Host exception: `src/host/<os-family>/<common|distro>/[<area>/]<noun>.rs`. `host` is the segment; OS family, `common` or distro, and optional area are qualifiers.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | `deb13/` is the shipped Debian 13 recipe (2026-10-24) |
| 1.0.1 | Cite structure.md; host path exception and kebab nouns (2026-10-24) |
| 1.0.0 | Initial target trees (2026-10-24) |
