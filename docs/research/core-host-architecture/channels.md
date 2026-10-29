---
title: "Payload channels"
description: "Ship channel IDs (deb13, win11, and peers), packaging homes, and trust/certify rows."
version: "1.0.1"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ./README.md
  - ./map.md
  - ./layers.md
  - ./hosts.md
  - ../../../SECURITY.md
  - ../../../certification/README.md
last_updated: "2026-10-24"
---

# Payload channels

Ship channel IDs (`deb13`, `win11`, and peers), packaging homes, and trust/certify rows.

**Related:** [index](./README.md) · [map](./map.md) · [layers](./layers.md) · [hosts](./hosts.md) · [SECURITY](../../../SECURITY.md) · [certification](../../../certification/README.md)

## What a channel is

A **channel** is a ship target: OS family + release (or rolling) + install format. It names CI matrix rows, packaging directories, and SECURITY overlays. It is usually **not** a folder under every source file.

## Channel table

| Channel | Host code | Packaging (target) | Notes |
|---------|-----------|--------------------|-------|
| `deb13` | `host/linux/common` (+ `debian` if needed) | `packaging/linux/debian/deb13/` | Shipped Debian 13 `.deb` recipe |
| `arch` (example) | `host/linux/common` (+ `arch` if needed) | `packaging/linux/arch/<channel>/` | Open when that payload exists |
| `win11` | `host/windows/common` | `packaging/windows/win11/` | Research; see [windows-port](../archive/windows-port.md) |
| `mac27` (example) | `host/macos/common` | `packaging/macos/<channel>/` | Example ID; real tag matches the macOS release you ship |

Add rows when a payload is real. Do not invent channels for unused distros.

## Trust and certify

| Concern | Rule |
|---------|------|
| One payload OS per artifact | A `win11` build does not reuse `deb13` ELF certify or apt Depends as written |
| SECURITY | Channel-specific trust rows (libs, secrets store, network) when that artifact ships |
| Certify | Linux ELF harden stays on Linux channels; PE / notarization get their own recipes |
| CI | Matrix key = channel → host family → declared gates |

## Channel vs host path

```text
Channel deb13  →  builds host/linux/common  →  packages as Debian 13 .deb
Channel arch   →  builds host/linux/common  →  packages for Arch
Channel win11  →  builds host/windows/common →  Windows 11 installer
```

Same Linux **common** sources can feed several Linux channels when Depends and probes allow.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | `deb13` packaging path is shipped (2026-10-24) |
| 1.0.0 | Initial channel table (2026-10-24) |
