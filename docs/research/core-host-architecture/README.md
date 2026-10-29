---
title: "Core / host / payload architecture"
description: "Research map for OS-native chrome plus structure habits: shared core, per-OS hosts, ship channels, kebab noun leaves, and README-driven src/ audits. Not kit law."
version: "1.1.2"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../archive/windows-port.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../kit/rules/architecture.md
  - ../../../kit/rules/files.md
  - ../../../kit/rules/code-density.md
last_updated: "2026-10-24"
---

# Core / host / payload architecture

Research map for OS-native chrome plus structure habits: shared core, per-OS hosts, ship channels, kebab noun leaves, and README-driven `src/` audits. Not kit law.

**Related:** [research index](../README.md) · [windows-port](../archive/windows-port.md) · [PLAN-CONCEPT](../../concept/PLAN-CONCEPT.md) · [architecture](../../../kit/rules/architecture.md) · [files](../../../kit/rules/files.md) · [code-density](../../../kit/rules/code-density.md)

## Intent

Git Manager stays a **Rust product**. Long-term UI is **native per OS** (Linux GTK/Adwaita today; Windows and macOS native hosts later). Reusable logic stays in **core**. Chrome and OS APIs live in **host**. Installers, certify, and trust rows are **payload channels**.

Module craft (kebab nouns, one job per leaf, density report, segment `README.md` as audit graph) is [structure.md](./structure.md). It **cites** [files.md](../../../kit/rules/files.md) and [code-density.md](../../../kit/rules/code-density.md); it does not fork them.

Shipped artifact today remains **Debian 13** (`deb13`) on the Linux host. Do not empty-scaffold `windows/` or `macos/` source until that payload is in progress. Do not treat this folder as L4 or as a substitute for [PLAN-CONCEPT](../../concept/PLAN-CONCEPT.md).

Upstream shape borrowed from [repo-kit](https://github.com/shainemeister/repo-kit) `docs/library/platforms`: compose layers; one payload OS per artifact; directory indexes list file → function.

## One-page map

```text
PRODUCT (one binary per channel)
├── CORE     src/<domain>/           no native UI; snake_case <noun>.rs
├── HOST     src/host/<os>/…         native chrome + OS APIs
└── PAYLOAD  packaging/… + trust/CI  channel IDs (deb13, win11, …)
```

```text
src/host/
  linux/
    common/          shared across Linux distros (GTK app today)
    debian/          Debian-family deltas only when required
    arch/            Arch-family deltas only when required
  windows/           future native host
  macos/             future native host

packaging/
  linux/debian/deb13/
  linux/arch/…
  windows/win11/
  macos/<channel>/
```

Verbs name **functions inside** a leaf (`fn apply_mark`), not the `.rs` file name. Rust leaves are snake_case. Details: [structure.md](./structure.md).

## Files

| File | Function |
|------|----------|
| [map.md](./map.md) | Target trees for core, host, and packaging channels |
| [layers.md](./layers.md) | Definitions and placement rules for core, host, and payload |
| [hosts.md](./hosts.md) | OS families, `linux/common`, and distro deltas |
| [channels.md](./channels.md) | Ship channel IDs, certify, and trust rows |
| [structure.md](./structure.md) | Kebab nouns, verbs-as-functions, density cite, README audit graph |
| [promotion.md](./promotion.md) | Path from this research pack into `docs/library` and kit overlays |

## Diagnostic rule

| Symptom | Look first |
|---------|------------|
| Same failure on every OS | **Core** |
| One OS or one distro only | **Host** for that family, then that **channel**’s packaging/trust |
| Installer / SONAME / certify only | **Payload** channel |
| Leaf missing from segment README (or README cites a missing file) | **Structure** / index audit ([structure.md](./structure.md)) |

## Status vs tree today

| Layer | Today (de facto) | Target |
|-------|------------------|--------|
| Core | Parts of `src/git/`, host-free github/library/markdown IR | Explicit OS-free domains |
| Linux host | `src/app/`, GTK views, VTE Tools, libsecret, GSettings | `src/host/linux/common/…` |
| Other hosts | None | Add when a Windows/macOS program opens |
| Payload | `packaging/linux/debian/deb13/`, ELF certify | `packaging/linux/debian/deb13/` |
| Structure | `files.md` + `code-density.md`; mixed markdown core/GTK | Same owners + host path exception; soft cite on `src/*/README.md` |

Moves and segment-README blurb rollout are later programs. This pack locks the reference map first.

## Document history

| Version | Notes |
|---------|--------|
| 1.1.2 | Debian 13 payload path is `packaging/linux/debian/deb13/` (2026-10-24) |
| 1.1.1 | Rust leaves are snake_case; hyphens stay on directories (2026-10-24) |
| 1.1.0 | Add structure.md; cite code-density; README audit + kebab/verb habits (2026-10-24) |
| 1.0.0 | Initial core / host / payload research map (2026-10-24) |
