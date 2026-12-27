---
title: "Debian packaging"
description: How to build the vendor git-manager and git-manager-nautilus .debs; when Debian Policy applies.
version: "1.2.20"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../../../README.md
  - ../../../../docs/resources/debian-application-policy.md
  - ../../../../docs/resources/debian-os-policy.md
  - ../../../../kit/RULES.md
  - ../../../../certification/README.md
  - ../../../../src/nautilus/README.md
last_updated: "2026-12-27"
---

# Debian packaging

Vendor `.deb` for Debian 13. Files live here (`packaging/linux/debian/deb13/`), **not** at repo-root `debian/`. The core package vendors one Rust binary (`git-mgr`) so Debian rust-crate policy does not explode. Toolkit libraries come from Debian Depends. The optional `git-manager-nautilus` package is Architecture: all and is **not** a Depends of the core package.

**Related:** [landing README](../../../../README.md) · [Debian application policy](../../../../docs/resources/debian-application-policy.md) · [Debian OS / FHS](../../../../docs/resources/debian-os-policy.md) · [kit/RULES.md](../../../../kit/RULES.md) · [certification](../../../../certification/README.md)

Daily tests stay uninstalled (`./src/build/run-dev.sh`). Debian Policy and FHS apply when producing an installable `.deb`. Host `lintian` is a packaging check on that recipe, not a product runtime Depends. Missing `lintian` prints a note and does not fail `build-deb.sh`. When `lintian` is present, the recipe prints its output and exits non-zero on errors (`E:`), not on warnings or info.

`git-mgr` contains skrifa's tricky-font family names (`HuaTianSongTi?` and the rest of that list). Lintian reads that string as embedded FreeType. [git-manager.lintian-overrides](./git-manager.lintian-overrides) records the match. libfreetype stays the distro shared library pulled in by GTK. The 0.3.0 changelog trailer is Friday 18 Sep 2026. AppStream still warns `url-homepage-missing`: this tree has no published project URL (working application id; no git remote). The component id stays `io.github.gitmanager.GitManager`.

Do not commit `.deb` files or the Meson/staging trees. `.gitignore` lists `*.deb`, `packaging/.build/`, and `packaging/staging/`.

Do not call `gnome.post_install` in Meson; installed schema, desktop, and icon caches are dpkg triggers (glib via GTK, `hicolor-icon-theme` in Depends).

## Files

| File | Function |
|------|----------|
| [build-deb.sh](./build-deb.sh) | Meson release install, stage both packages, certify, and lintian |
| [changelog](./changelog) | Native Debian changelog installed as `changelog.gz` |
| [control](./control) | Binary control fields for `git-manager` |
| [copyright](./copyright) | DEP-5 copyright installed for both packages |
| [git-manager-nautilus.control](./git-manager-nautilus.control) | Binary control fields for the Architecture: all Files extension |
| [git-manager.lintian-overrides](./git-manager.lintian-overrides) | Installed override for the skrifa FreeType name-list match |

## Build

From the repo root:

```bash
./packaging/linux/debian/deb13/build-deb.sh
```

The script configures Meson `--prefix=/usr --buildtype=release` under `packaging/.build` (reuses the builddir when it already has `build.ninja`), compiles, installs into `packaging/staging`, strips `usr/bin/git-mgr` when present, gzips an uncompressed man page if Meson installed one, copies `copyright`, `SECURITY.md`, `changelog.gz` (native package), and `usr/share/lintian/overrides/git-manager`, writes `DEBIAN/control` (Installed-Size in disk KB) and `DEBIAN/md5sums`, then `dpkg-deb --root-owner-group --build`. `CLI-GUIDE.md` is not installed. `LIBGIT2_NO_VENDOR` stays set through [src/build/cargo.sh](../../../../src/build/cargo.sh). `src/build/certify.py --pre` runs before compile; `--post` inspects the stripped staged `git-mgr` after `dpkg-deb` (do not invent `last_certification.*` by hand).

Writes `packaging/git-manager_0.7.7_amd64.deb` on amd64 and `packaging/git-manager-nautilus_0.7.7_all.deb` (gitignored). Inspect without installing:

```bash
dpkg-deb --info packaging/git-manager_*_amd64.deb
dpkg-deb --contents packaging/git-manager_*_amd64.deb
dpkg-deb --info packaging/git-manager-nautilus_*_all.deb
```

Ship under `/usr`: binary `/usr/bin/git-mgr`, schema under `share/glib-2.0/schemas`, desktop under `share/applications`, metainfo under `share/metainfo`, in-app icons in `share/icons/git-manager/`, the application icon in hicolor, docs under `share/doc/git-manager`. Do not ship `hicolor/scalable/actions/lang-function-symbolic.svg`. Debian `libgtksourceview-5-common` already owns that file, and dpkg refuses the unpack. The Nautilus package ships `share/nautilus-python/extensions/git_manager_nautilus.py` only.

Manual Files probe after `dpkg -i` of both packages: [src/nautilus/README.md](../../../../src/nautilus/README.md).

## Document history

| Version | Notes |
|---------|--------|
| 1.2.20 | Deb filename 0.7.7 (2026-12-27) |
| 1.2.19 | The package ships `SECURITY.md` and does not install `CLI-GUIDE.md` (2026-12-25) |
| 1.2.18 | Deb filename 0.7.6 (2026-12-25) |
| 1.2.17 | Deb filename 0.7.5 (2026-12-19) |
| 1.2.16 | Deb filename 0.7.4 (2026-12-19) |
| 1.2.15 | Deb filename 0.7.3 (2026-12-19) |
| 1.2.14 | Deb filename 0.7.2 (2026-12-19) |
| 1.2.13 | Deb filename 0.7.1 (2026-12-13) |
| 1.2.12 | Deb filename 0.7.0 (2026-12-13) |
| 1.2.11 | Deb filename 0.6.6 (2026-12-07) |
| 1.2.10 | Deb filename 0.6.5 (2026-12-06) |
| 1.2.9 | In-app icons ship in the `git-manager` theme. Hicolor keeps the application icon (2026-10-28) |
| 1.2.8 | Omit `lang-function-symbolic.svg`; `libgtksourceview-5-common` owns it (2026-10-28) |
| 1.2.7 | Deb filename 0.6.0 (2026-10-28) |
| 1.2.6 | Recipe path is `packaging/linux/debian/deb13/` (2026-10-24) |
| 1.2.5 | Deb filename 0.5.0 (2026-10-19) |
| 1.2.4 | Deb filename 0.4.0 (2026-10-08) |
| 1.2.3 | Lintian override for the skrifa FreeType name list; 0.3.0 changelog weekday is Friday (2026-09-27) |
| 1.2.2 | Deb filename 0.3.0 (2026-09-18) |
| 1.2.0 | Optional `git-manager-nautilus` package (Architecture: all) |
| 1.1.0 | Vendor `.deb` recipe notes |
