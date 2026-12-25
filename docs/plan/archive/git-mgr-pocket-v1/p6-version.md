---
title: "Set package 0.7.6"
description: "Working text for moving the package version from 0.7.5 to 0.7.6."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../../ARCHITECTURE.md
  - path: ../../../../Cargo.toml
  - path: ../../../../SECURITY.md
last_updated: "2026-12-25"
---

# Set package 0.7.6

Working text for moving the package version from 0.7.5 to 0.7.6.

## Do

Set 0.7.6 on the surfaces that still exist: `Cargo.toml`, the `git-manager` entry in `Cargo.lock`, `meson.build`, the Debian control files and changelog, AppStream metainfo, `SECURITY.md`, `ARCHITECTURE.md` where it states the package version, and `packaging/linux/debian/deb13/README.md`.

Do not recreate `CHANGELOG.md` or `CLI-GUIDE.md`. Do not change the hayro pin. Do not run `cargo update`. Do not commit the `.deb` files.

## Done when

- Those live surfaces read 0.7.6.
- `CHANGELOG.md` and `CLI-GUIDE.md` are still absent.
- The checks named on the workboard pass for this edit.
