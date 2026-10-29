---
title: "Rust peers for Linux libraries"
description: "Explore-only map of Rust crates that could replace Git Manager's distro C libraries, and why syntect does not remove GtkSourceView."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../../research/README.md
  - ../../../research/archive/windows-port.md
  - ../../../concept/PLAN-CONCEPT.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/architecture.md
last_updated: "2026-10-19"
---

# Rust peers for Linux libraries

Status: explore only. Not a workboard phase and not a license to add crates.

Shipped product stays Debian 13 GTK 4 ([PLAN-CONCEPT](../../../concept/PLAN-CONCEPT.md)). Trust stays in [SECURITY.md](../../../../SECURITY.md): distro libgit2, no vendored libgit2, no private TLS. A second payload OS rewrites that trust row for that artifact only ([windows-port](../../../research/archive/windows-port.md)).

**Related:** [research index](../../../research/README.md) · [windows-port](../../../research/archive/windows-port.md) · [PLAN-CONCEPT](../../../concept/PLAN-CONCEPT.md) · [SECURITY](../../../../SECURITY.md) · [architecture overlay](../../../../kit/rules/architecture.md#this-repository)

## Already Rust

Preview, Markdown, and zip do not use a distro library for the decode or parse itself: `image`, `resvg`, `hayro`, `pulldown-cmark`, and `zip` in the workspace `Cargo.toml`.

## Syntax highlighting

Coloring is GtkSourceView 5 (`sourceview5` 0.11, `v5_16`). `LanguageManager::guess_language` uses the file path only. Markdown fences map the info string onto the same language specs (`md_source_language` in `src/worktree/md_preview.rs`). Colors are the Adwaita and Adwaita-dark schemes. Highlighting turns off above 256 KiB in the editor and compare views, and above 24 KiB in a fence.

`syntect` 5.3 with `default-features = false` and an empty `features` list does not highlight. A working set needs `parsing`, `highlighting`, `dump-load`, and one regex backend. It returns spans. The editor widget, search, undo, and schemes stay `sourceview5`. `regex-onig` is still C. `regex-fancy` is Rust and matches fewer Sublime syntaxes. Tree-sitter grammars are C as well. Markdown fences already rejected a syntect path (`docs/plan/archive/md-v2/`).

## Library map

| Now | What it owns | Rust peer | What remains |
|-----|--------------|-----------|--------------|
| `git2` 0.20.2 / distro libgit2 | Status, history, fetch, push, SSH | `gix` (gitoxide) | An OS SSH agent and a TLS stack. Vendoring libgit2 stays C, and the Debian trust row forbids it. |
| `soup3` 0.9 + glib-networking | GitHub HTTP on the GTK main loop | `reqwest` with `rustls` | A runtime. Soup is tied to GLib. |
| `libsecret` 0.9 | Credential store | `keyring` | The OS store: Secret Service, Keychain, or Credential Manager. |
| `sourceview5` | Editor widget, search, syntax, schemes | `syntect` or `tree-sitter` for spans only | A text widget. |
| `vte4` 0.10 | Terminal widget and PTY | `portable-pty` plus `alacritty_terminal` | Drawing, scrollback, and selection. |
| GTK 4 0.11 + libadwaita 0.9 | Every window, list, dialog, and theme | `iced` or `slint` | A new interface. |

`gix`, then `reqwest` and `keyring`, are the swaps that remove a distro library while the UI stays. Syntax highlighting and the terminal pay off after the editor widget is gone. GTK 4 and libadwaita are one dependency. Replacing them rewrites the application. Windows shape B in [windows-port](../../../research/archive/windows-port.md) is that rewrite. This note names `gix` as the git library to evaluate for it.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Record the syntect finding and the distro-library peer map (2026-10-19) |
