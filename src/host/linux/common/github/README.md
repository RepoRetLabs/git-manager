---
title: "src/host/linux/common/github/"
description: "Linux host adapters for GitHub: libsecret token store, libsoup transport and anonymous lookup, and the built-in OAuth App client id."
version: "1.0.1"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../../../README.md
  - ../../../../../kit/rules/files.md
  - ../../../../github/README.md
last_updated: "2026-12-21"
---

# src/host/linux/common/github/

Linux host adapters for the GitHub protocol. Device flow, `TokenStore`, and JSON parsing stay in [src/github/](../../../../github/README.md).

**Related:** [src/README.md](../../../../README.md) · [files.md](../../../../../kit/rules/files.md) · [src/github/](../../../../github/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Host face. Declares the libsecret, libsoup, and GSettings adapters |
| `secret.rs` | `LibsecretTokenStore` and the OAuth libsecret schema |
| `oauth.rs` | `Soup3Transport` over libsoup 3. Bearer calls may refresh once |
| `clone_url.rs` | `AnonymousSoup3Lookup`. No Authorization header and a 5 s timeout |
| `chrome.rs` | `effective_client_id` is the built-in OAuth App ID. `sign_out_session` clears the libsecret item and the GSettings login |
| `tests.rs` | Adapter tests that construct soup or libsecret (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../../../kit/rules/files.md). A new leaf is a noun.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | `effective_client_id` is the built-in OAuth App ID. A saved client ID is not read (2026-12-21) |
| 1.0.0 | Split libsecret, libsoup, and GSettings adapters out of `src/github/` (2026-10-24) |
