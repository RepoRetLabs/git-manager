#!/bin/sh
# Extracted from markdown-editor build-aux/run-dev.sh (uninstalled developer run).
# Compile (optional) and launch without meson install or dpkg.
#
#   ./build-aux/run-dev.sh
#   ./build-aux/run-dev.sh --no-build
#
# Remaining arguments are passed to the binary.

set -eu

root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$root"

do_build=1
if [ "${1:-}" = "--no-build" ]; then
    do_build=0
    shift
fi

if [ -f "$HOME/.cargo/env" ]; then
    # shellcheck disable=SC1091
    . "$HOME/.cargo/env"
fi
PATH="$HOME/.cargo/bin:$PATH"
export PATH

if ! pkg-config --exists gtk4 libadwaita-1 libgit2 2>/dev/null; then
    echo "git-manager: GTK 4 / Libadwaita / libgit2 pkg-config files not found." >&2
    echo "Install libgtk-4-dev libadwaita-1-dev libgit2-dev" >&2
    exit 1
fi

meson_bin=$(command -v meson) || {
    echo "git-manager: meson not on PATH." >&2
    exit 1
}

if [ "$do_build" = 1 ]; then
    if [ ! -f "$root/build/build.ninja" ]; then
        "$meson_bin" setup "$root/build"
    fi
    "$meson_bin" compile -C "$root/build"
fi

bin=$root/build/git-mgr
if [ ! -x "$bin" ]; then
    echo "git-mgr: missing $bin (omit --no-build, or run: meson compile -C build)." >&2
    exit 1
fi

# Keep system shares after prepend so Adwaita icons still resolve.
export XDG_DATA_DIRS="$root/data:/usr/local/share:/usr/share${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"

schema_dir=$root/build/data
mkdir -p "$schema_dir"
if command -v glib-compile-schemas >/dev/null 2>&1; then
    glib-compile-schemas "$root/data" --targetdir "$schema_dir"
    export GSETTINGS_SCHEMA_DIR=$schema_dir
fi

exec "$bin" "$@"
