---
title: "Host OS families"
description: "Linux common vs distro deltas, and future Windows and macOS native hosts."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ./README.md
  - ./map.md
  - ./layers.md
  - ./channels.md
  - ../archive/windows-port.md
  - ../../resources/debian-os-policy.md
last_updated: "2026-10-24"
---

# Host OS families

Linux common vs distro deltas, and future Windows and macOS native hosts.

**Related:** [index](./README.md) · [map](./map.md) · [layers](./layers.md) · [channels](./channels.md) · [windows-port](../archive/windows-port.md) · [debian-os-policy](../../resources/debian-os-policy.md)

## Linux

| Path | Role |
|------|------|
| `src/host/linux/common/` | Default home for GTK 4 + Adwaita UI, VTE Tools shape, GSettings, Unix FS helpers, libsecret adapter |
| `src/host/linux/debian/` | Rare compile or API deltas for Debian-family hosts |
| `src/host/linux/arch/` | Rare deltas for Arch-family hosts |

**Why `common` first.** Distros share the same GTK session model more often than they diverge in Rust. Duplication drops when chrome lives once under `common/`. Distro **packaging** still splits by channel (`deb13`, Arch package, …).

**When to add a distro folder under `src/`.** Only when code must `#cfg` or link differently (SONAME floors, missing VTE feature, path layout). Prefer expressing skew in **payload** Depends and Meson/pkg-config probes.

Shell integration (Nautilus) may remain a **separate package** joined at “Open in Git Manager,” matching today’s architecture overlay.

## Windows (future)

Native chrome (WinUI or chosen native stack). Credential Manager for tokens. Tools as ConPTY later; first cut may omit Tools. Details and friction: [windows-port.md](../archive/windows-port.md). End state is **native host**, not GTK-on-Windows as the product UI.

## macOS (future)

Native chrome (AppKit or SwiftUI). Keychain for tokens. Finder verbs for reveal/open. Payload owns notarization / store vs direct distribution when that program opens.

## Shared habits across hosts

| Habit | Detail |
|-------|--------|
| Native chrome | Each OS family owns its look and widget set |
| Secrets behind a trait | Core names `TokenStore`; host supplies the backend |
| Tools deferred until ready | Same product rules; different session engine |
| No empty trees | Create `windows/` / `macos/` / `arch/` when work starts |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Initial host-family map (2026-10-24) |
