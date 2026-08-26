---
title: Git Manager Security
description: Privacy-first trust boundary for the native GNOME Git history viewer.
version: "0.1.0"
status: current
audience:
  - security
  - developers
doc_type: security
related:
  - README.md
  - docs/concept/PLAN-CONCEPT.md
  - kit/rules/security.md
  - kit/RULES.md
  - docs/gnome-app-wrapper/README.md
  - certification/README.md
last_updated: "2026-08-25"
---

# Git Manager — Security & Execution Notes

Privacy-first **local** Git history viewer on Debian 13. The application does **not** store credentials. v1 does **not** use the network and does **not** write to repositories.

**Package version:** 0.1.0  
**Runtime:** Linux (Debian 13), current-user GTK 4 + libadwaita process (planned)  
**Related:** [README.md](./README.md) · [PLAN-CONCEPT.md](./docs/concept/PLAN-CONCEPT.md) · [kit security](./kit/rules/security.md) · [certification](./certification/README.md)

Inventory and SAST: [kit/rules/security.md](./kit/rules/security.md). Product trust lives **here** — do not reprint the kit SAST catalog.

---

## Privacy first

Local history viewer. Nothing phones home.

| Promise | Status |
|---------|--------|
| **Telemetry / analytics** | None |
| **Phone-home** | None. No update pings, usage beacons, or vendor endpoints |
| **Accounts / identity** | None in the app. Git identity stays with the user’s Git/SSH setup |
| **Crash relays** | None |
| **Remote config** | None. Behavior is local (GSettings / XDG when those exist) |
| **Runtime CDN** | Forbidden |
| **User-repo contents** | Shown only on this machine. Never uploaded, logged to a vendor, or copied into this project’s git |

Application ID / XDG path is **not locked** yet. Whatever ID is chosen, GSettings and XDG must hold **paths and UI state**, never secrets.

---

## Trust boundary

| Area | Behavior |
|------|----------|
| **Privilege** | Current user only. No setuid, polkit, or installer elevation in this tree. |
| **Network** | **v1 local-only.** Opening a repo, walking commits, and showing diffs must not open sockets. Fetch/push/pull is a later surface: explicit user action, then `auth-git2` — update this file in the same change set. |
| **Secrets / identity** | **Never** store passwords, tokens, passphrases, or keys in the app, GSettings, XDG, or logs. `libsecret` may be used by **Git’s** credential helper; this app must not write its own secret items. When network Git exists: SSH agent, SSH keys (optional passphrase prompt), or the configured Git helper via `auth-git2`. |
| **Writes** | **v1 read-only.** No commit, checkout, reset, merge, or hook execution. |
| **Untrusted content** | Commit messages and diffs are **data**. Render in GtkSourceView. Never execute hooks, smudge/clean filters, or `.git/` scripts to show history. |

Kit baseline for privilege / network / secrets: [security.md](./kit/rules/security.md#security-baseline). Distro shared libraries (libgit2, GTK) receive Debian security updates — [debian-os-policy.md](./docs/resources/debian-os-policy.md).

---

## Unacceptable patterns

| Pattern | Why sensitive | Status here |
|---------|---------------|-------------|
| App-side credential store or custom keyring | Parallel secret store; leak surface | Forbidden |
| Silent fetch/push on open | Unexpected network and auth | Forbidden in v1 |
| Execute repo hooks / filters to render | Untrusted code from the opened repo | Forbidden |
| WebKit / Electron / Tauri for diffs | Extra process and URI surface | Forbidden; GtkSourceView only |
| Telemetry, crash relays, remote config | Privacy | Forbidden |
| Vendor TLS/crypto or a private libgit2 | Debian updates stop | Forbidden; link distro libs |
| Log credentials or token material | Secret leak | Forbidden |

---

## Runtime restrictions

| Item | Expectation |
|------|-------------|
| **Version / host** | Linux (Debian 13), GTK 4 + libadwaita |
| **Libraries** | Distro libgit2 and GTK stack; optional libsecret only as Git helper backend |
| **Starter tree** | `docs/gnome-app-wrapper/tree/` is copy-out memory; do not compile it as this product |

---

## Recommended validation

Declared language inventory is empty until product Rust exists ([RULES](./kit/RULES.md#language-surface-inventory)). Domain A `cargo audit` (and optional Gitleaks) land in the **same change set** as the first product crate. Formal pre/post certificates: [certification/README.md](./certification/README.md) — pair is not generated until compile recipes exist. Until then: [author checklist](./kit/MARKDOWN-STANDARD.md#author-checklist) on this file.

Primary OS: **Linux (Debian 13)**.

---

## Document history

| Version | Notes |
|---------|--------|
| 0.1.0 | Initial trust boundary: privacy-first, no credential store, v1 local-only and read-only; certification operator guide |
