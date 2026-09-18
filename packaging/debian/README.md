---
title: "Debian packaging"
description: How to build the vendor git-manager and git-manager-nautilus .debs; when Debian Policy applies.
version: "1.2.2"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../README.md
  - ../../docs/resources/debian-application-policy.md
  - ../../docs/resources/debian-os-policy.md
  - ../../kit/RULES.md
  - ../../certification/README.md
  - ../../src/nautilus/README.md
last_updated: "2026-09-18"
---

# Debian packaging

Vendor `.deb` for Debian 13. Files live here (`packaging/debian/`), **not** at repo-root `debian/`. The core package vendors one Rust binary (`git-mgr`) so Debian rust-crate policy does not explode. Toolkit libraries come from Debian Depends. The optional `git-manager-nautilus` package is Architecture: all and is **not** a Depends of the core package.

**Related:** [landing README](../../README.md) · [Debian application policy](../../docs/resources/debian-application-policy.md) · [Debian OS / FHS](../../docs/resources/debian-os-policy.md) · [kit/RULES.md](../../kit/RULES.md) · [certification](../../certification/README.md)

Daily tests stay uninstalled (`./src/build/run-dev.sh`). Debian Policy and FHS apply when producing an installable `.deb`. Host `lintian` is a packaging check on that recipe, not a product runtime Depends. Missing `lintian` prints a note and does not fail `build-deb.sh`. When `lintian` is present, the recipe prints its output and exits non-zero on errors (`E:`), not on warnings or info.

Do not commit `.deb` files or the Meson/staging trees. `.gitignore` lists `*.deb`, `packaging/.build/`, and `packaging/staging/`.

Do not call `gnome.post_install` in Meson; installed schema, desktop, and icon caches are dpkg triggers (glib via GTK, `hicolor-icon-theme` in Depends).

## Build

From the repo root:

```bash
./packaging/debian/build-deb.sh
```

The script configures Meson `--prefix=/usr --buildtype=release` under `packaging/.build` (reuses the builddir when it already has `build.ninja`), compiles, installs into `packaging/staging`, strips `usr/bin/git-mgr` when present, gzips an uncompressed man page if Meson installed one, copies `copyright` and `changelog.gz` (native package), writes `DEBIAN/control` (Installed-Size in disk KB) and `DEBIAN/md5sums`, then `dpkg-deb --root-owner-group --build`. `LIBGIT2_NO_VENDOR` stays set through [src/build/cargo.sh](../../src/build/cargo.sh). `src/build/certify.py --pre` runs before compile; `--post` inspects the stripped staged `git-mgr` after `dpkg-deb` (do not invent `last_certification.*` by hand).

Writes `packaging/git-manager_0.3.0_amd64.deb` on amd64 and `packaging/git-manager-nautilus_0.3.0_all.deb` (gitignored). Inspect without installing:

```bash
dpkg-deb --info packaging/git-manager_*_amd64.deb
dpkg-deb --contents packaging/git-manager_*_amd64.deb
dpkg-deb --info packaging/git-manager-nautilus_*_all.deb
```

Ship under `/usr`: binary `/usr/bin/git-mgr`, schema under `share/glib-2.0/schemas`, desktop under `share/applications`, metainfo under `share/metainfo`, icons in hicolor, docs under `share/doc/git-manager`. The Nautilus package ships `share/nautilus-python/extensions/git_manager_nautilus.py` only.

Manual Files probe after `dpkg -i` of both packages: [src/nautilus/README.md](../../src/nautilus/README.md).

## Document history

| Version | Notes |
|---------|--------|
| 1.2.2 | Deb filename 0.3.0 (2026-09-18) |
| 1.2.0 | Optional `git-manager-nautilus` package (Architecture: all) |
| 1.1.0 | Vendor `.deb` recipe notes |
