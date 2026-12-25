#!/bin/sh
# Build vendor .debs: core git-mgr binary plus optional Nautilus extension.
# Usage: packaging/linux/debian/deb13/build-deb.sh
# Output: packaging/git-manager_<version>_<arch>.deb and
# packaging/git-manager-nautilus_<version>_all.deb (gitignored).
set -eu
umask 022

root=$(CDPATH= cd -- "$(dirname "$0")/../../../.." && pwd)
packaging="$root/packaging"
debian="$packaging/linux/debian/deb13"
builddir="$packaging/.build"
staging="$packaging/staging"
nstaging="$packaging/staging-nautilus"

cd "$root"

if [ -f "$HOME/.cargo/env" ]; then
    # shellcheck disable=SC1091
    . "$HOME/.cargo/env"
fi
PATH="$HOME/.cargo/bin:$PATH"
export PATH

# Distro libgit2; cargo.sh also exports this. Do not vendor libgit2.
export LIBGIT2_NO_VENDOR="${LIBGIT2_NO_VENDOR:-1}"
export OPENSSL_NO_VENDOR="${OPENSSL_NO_VENDOR:-1}"
export LIBSSH2_SYS_USE_PKG_CONFIG="${LIBSSH2_SYS_USE_PKG_CONFIG:-1}"

for tool in meson cargo dpkg-deb python3 gzip md5sum; do
    command -v "$tool" >/dev/null || {
        echo "$tool not on PATH" >&2
        exit 1
    }
done

pkg_name=$(sed -n "s/^Package: //p" "$debian/control" | head -n 1)
version=$(sed -n "s/^Version: //p" "$debian/control" | head -n 1)
arch=$(dpkg --print-architecture 2>/dev/null || true)
if [ -z "$arch" ]; then
    arch=$(sed -n "s/^Architecture: //p" "$debian/control" | head -n 1)
fi
if [ -z "$pkg_name" ] || [ -z "$version" ] || [ -z "$arch" ]; then
    echo "packaging/linux/debian/deb13/control is missing Package, Version, or Architecture" >&2
    exit 1
fi
cargo_version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)
meson_version=$(sed -n "s/^  version: '\\([^']*\\)'.*/\\1/p" "$root/meson.build" | head -n 1)
nautilus_version=$(sed -n 's/^Version: //p' "$debian/git-manager-nautilus.control" | head -n 1)
if [ "$cargo_version" != "$version" ] || [ "$meson_version" != "$version" ] || [ "$nautilus_version" != "$version" ]; then
    echo "package version mismatch: control $version cargo ${cargo_version:-missing} meson ${meson_version:-missing} nautilus ${nautilus_version:-missing}" >&2
    exit 1
fi

python3 "$root/src/build/certify.py" --pre

rm -rf "$staging"
mkdir -p "$staging"

if [ -f "$builddir/build.ninja" ]; then
    meson setup --reconfigure "$builddir" "$root" --prefix=/usr --buildtype=release
else
    meson setup "$builddir" "$root" --prefix=/usr --buildtype=release
fi
meson compile -C "$builddir"
DESTDIR="$staging" meson install -C "$builddir"

# libgtksourceview-5-common owns this path. Shipping it makes dpkg refuse the unpack.
forbidden="$staging/usr/share/icons/hicolor/scalable/actions/lang-function-symbolic.svg"
if [ -e "$forbidden" ]; then
    echo "refusing to ship $forbidden; libgtksourceview-5-common owns it" >&2
    exit 1
fi

bin="$staging/usr/bin/git-mgr"
if [ ! -f "$bin" ]; then
    echo "meson install did not produce usr/bin/git-mgr" >&2
    exit 1
fi
if command -v strip >/dev/null 2>&1; then
    strip --strip-unneeded --remove-section=.comment --remove-section=.note "$bin"
fi

man1="$staging/usr/share/man/man1/git-mgr.1"
if [ -f "$man1" ]; then
    gzip -9n "$man1"
fi

docdir="$staging/usr/share/doc/$pkg_name"
mkdir -p "$docdir"
cp "$debian/copyright" "$docdir/copyright"
# CLI-GUIDE.md is deprecated and is not packaged. SECURITY.md is the trust document.
cp "$root/SECURITY.md" "$docdir/"
# Native package: lintian wants changelog.gz, not changelog.Debian.gz.
gzip -9n -c "$debian/changelog" >"$docdir/changelog.gz"
chmod -R u=rwX,go=rX "$docdir"

# skrifa tricky-font names match lintian's freetype signature.
override_src="$debian/${pkg_name}.lintian-overrides"
if [ -f "$override_src" ]; then
    overrides_dir="$staging/usr/share/lintian/overrides"
    mkdir -p "$overrides_dir"
    chmod 0755 "$staging/usr/share/lintian" "$overrides_dir"
    cp "$override_src" "$overrides_dir/$pkg_name"
    chmod 0644 "$overrides_dir/$pkg_name"
fi

installed_size=$(du -sk "$staging/usr" | cut -f1)

mkdir -p "$staging/DEBIAN"
# Rewrite Version/Architecture/Installed-Size. Drop Standards-Version:
# Policy 5.3 does not list it on binary DEBIAN/control (source/dsc only).
awk -v ver="$version" -v arch="$arch" -v size="$installed_size" '
    BEGIN { seen_size = 0 }
    /^Version:/ { print "Version: " ver; next }
    /^Architecture:/ { print "Architecture: " arch; next }
    /^Standards-Version:/ { next }
    /^Installed-Size:/ { print "Installed-Size: " size; seen_size = 1; next }
    /^Description:/ {
        if (!seen_size) print "Installed-Size: " size
        print
        next
    }
    { print }
' "$debian/control" >"$staging/DEBIAN/control"
chmod 0644 "$staging/DEBIAN/control"

( cd "$staging" && find usr -type f -print0 | LC_ALL=C sort -z | xargs -0 -r md5sum ) >"$staging/DEBIAN/md5sums"
chmod 0644 "$staging/DEBIAN/md5sums"

# Schema, desktop, and icon caches are dpkg triggers (Depends).

pkg="$packaging/${pkg_name}_${version}_${arch}.deb"
rm -f "$pkg"
dpkg-deb --root-owner-group --build "$staging" "$pkg"

echo "Built $pkg"
dpkg-deb --info "$pkg"

# Optional Files extension: separate package, Architecture: all.
# Core Suggests this package and does not Depends nautilus.
nautilus_src="$root/src/nautilus/git_manager_nautilus.py"
nautilus_control="$debian/git-manager-nautilus.control"
if [ -f "$nautilus_src" ] && [ -f "$nautilus_control" ]; then
    rm -rf "$nstaging"
    mkdir -p "$nstaging/usr/share/nautilus-python/extensions"
    cp "$nautilus_src" "$nstaging/usr/share/nautilus-python/extensions/git_manager_nautilus.py"
    nname=$(sed -n "s/^Package: //p" "$nautilus_control" | head -n 1)
    ndocdir="$nstaging/usr/share/doc/$nname"
    mkdir -p "$ndocdir"
    cp "$debian/copyright" "$ndocdir/copyright"
    gzip -9n -c "$debian/changelog" >"$ndocdir/changelog.gz"
    chmod -R u=rwX,go=rX "$ndocdir"
    nsize=$(du -sk "$nstaging/usr" | cut -f1)
    mkdir -p "$nstaging/DEBIAN"
    awk -v ver="$version" -v arch="all" -v size="$nsize" '
        BEGIN { seen_size = 0 }
        /^Version:/ { print "Version: " ver; next }
        /^Architecture:/ { print "Architecture: " arch; next }
        /^Standards-Version:/ { next }
        /^Installed-Size:/ { print "Installed-Size: " size; seen_size = 1; next }
        /^Description:/ {
            if (!seen_size) print "Installed-Size: " size
            print
            next
        }
        { print }
    ' "$nautilus_control" >"$nstaging/DEBIAN/control"
    chmod 0644 "$nstaging/DEBIAN/control"
    ( cd "$nstaging" && find usr -type f -print0 | LC_ALL=C sort -z | xargs -0 -r md5sum ) >"$nstaging/DEBIAN/md5sums"
    chmod 0644 "$nstaging/DEBIAN/md5sums"
    chmod -R u=rwX,go=rX "$nstaging/usr"
    npkg="$packaging/${nname}_${version}_all.deb"
    rm -f "$npkg"
    dpkg-deb --root-owner-group --build "$nstaging" "$npkg"
    echo "Built $npkg"
    dpkg-deb --info "$npkg"
fi

python3 "$root/src/build/certify.py" --post --binary "$bin"

if command -v lintian >/dev/null 2>&1; then
    lintian --fail-on error "$pkg" || {
        echo "lintian reported errors (E:)" >&2
        exit 1
    }
    if [ -n "${npkg:-}" ] && [ -f "${npkg:-}" ]; then
        lintian --fail-on error "$npkg" || {
            echo "lintian reported errors (E:) on $npkg" >&2
            exit 1
        }
    fi
else
    echo "note: lintian not on PATH; skipping host check (not a runtime Depends)."
fi

echo "Install (needs root): dpkg -i $pkg"
if [ -n "${npkg:-}" ] && [ -f "${npkg:-}" ]; then
    echo "Optional Files extension: dpkg -i $npkg"
fi
echo "Do not commit .deb files."
