---
title: "Debian packaging (wrapper skeleton)"
description: Thin vendor-.deb notes for a GTK 4 + Libadwaita app copied from this template.
version: "1.0.0"
status: current
audience:
  - developers
doc_type: other
related:
  - ../../../README.md
  - ../../../../../packaging/debian/README.md
last_updated: "2026-08-25"
---

# Debian packaging (wrapper skeleton)

Files live here (`packaging/debian/`), **not** at repo-root `debian/`. The package vendors one Rust binary so Debian rust-crate policy does not explode. Toolkit libraries come from Debian Depends.

**Related:** [wrapper README](../../../README.md) · [Markdown Editor packaging](../../../../../packaging/debian/README.md#when-debian-policy-applies)

Daily tests stay uninstalled (`./build-aux/run-dev.sh`). Debian Policy and FHS apply when producing an installable `.deb`. Host `lintian` is required for that recipe; it is not a product runtime Depends.

Copy and adapt [packaging/debian/build-deb.sh](../../../../../packaging/debian/build-deb.sh) from Markdown Editor (Meson `--prefix=/usr`, strip, gzip changelog, `DEBIAN/md5sums`). Do not call `gnome.post_install` in Meson; installed schema, desktop, and icon caches are dpkg triggers.

Ship under `/usr`: binary `/usr/bin/example-app`, schema under `share/glib-2.0/schemas`, desktop under `share/applications`, metainfo under `share/metainfo`, icons in hicolor.
