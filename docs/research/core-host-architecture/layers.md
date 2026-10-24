---
title: "Core, host, and payload layers"
description: "What belongs in core, host, and payload, and how product verbs stay OS-neutral."
version: "1.0.1"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ./README.md
  - ./map.md
  - ./structure.md
  - ./hosts.md
  - ./channels.md
  - ../../../SECURITY.md
last_updated: "2026-10-24"
---

# Core, host, and payload layers

What belongs in core, host, and payload, and how product verbs stay OS-neutral.

**Related:** [index](./README.md) · [map](./map.md) · [structure](./structure.md) · [hosts](./hosts.md) · [channels](./channels.md) · [SECURITY](../../../SECURITY.md)

## Definitions

| Layer | Owns | Must stay free of |
|-------|------|-------------------|
| **Core** | Git/domain logic, IR, policies, traits, pure data | Native widgets, distro `.so` UI stacks, keyring backends, PTY widgets |
| **Host** | Native chrome, OS services, FS metadata adapters | Product verb *definitions* (those stay in L4); foreign-OS APIs |
| **Payload** | Packaging, dependency pins, certify, channel trust | Application behavior that belongs in core or host |

## Placement rules

1. If a module imports GTK / Adwaita / SourceView / VTE / WinUI / AppKit, it is **host**.
2. If a module talks to libsecret, Credential Manager, Keychain, GSettings, or an OS settings store, it is **host** (behind a core trait when possible).
3. If a file only exists for `.deb` / MSI / DMG / ELF / PE / notarization, it is **payload**.
4. Product verbs (Open, Fetch, Push, Stash, Tools rules) stay **OS-neutral** in [CLI-GUIDE](../../../CLI-GUIDE.md) and [SECURITY](../../../SECURITY.md). Each host implements them.
5. One **payload OS** per ship artifact (repo-kit platforms habit). A Windows installer does not inherit Debian ELF certify or apt trust rows.

## Classification cheat sheet

| Concern | Layer |
|---------|--------|
| Status, stash, commit, history paging ideas | Core |
| Markdown parse / print model / link policy | Core |
| TokenStore trait; device-flow state machine | Core |
| Window tabs, HeaderBar, dialogs, toasts | Host UI |
| Markdown / preview **widgets** | Host UI |
| Secrets backend, settings schema | Host services |
| Terminal / Tools session | Host services |
| Nautilus / Explorer / Finder | Host shell (or separate package) |
| Path jail **rules** | Core; OS metadata probes in host `fs/` |
| `deb13` Depends, lintian, ELF harden | Payload |

## Rust vs native

Rust crates such as `gtk4` / `libadwaita` are **bindings**. The dependency that defines the host is the **native stack** those crates link. Core remains plain Rust (plus host-free C libs such as libgit2 when the trust row allows). GTK is Linux-host chrome today, not the reusable core.

## Module identity

One job per leaf; kebab noun file; programmatic verbs inside the file ([structure.md](./structure.md)). Platform layer (core vs host) and module job are separate axes: a Markdown IR leaf is core; a Markdown preview widget leaf is Linux host; both stay one-job nouns.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | Cite structure.md for one-job / kebab identity (2026-10-24) |
| 1.0.0 | Initial layer definitions (2026-10-24) |
