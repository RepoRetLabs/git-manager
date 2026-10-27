#!/bin/sh
# Extracted from markdown-editor build-aux/run-dev.sh (uninstalled developer run).
# Compile (optional) and launch without meson install or dpkg.
# Certify wraps compile; --no-build skips it.
#
#   ./src/build/run-dev.sh
#   ./src/build/run-dev.sh --no-build
#
# This is the uninstalled developer command. GitHub Sign in lives in the
# primary menu; set the public Client ID there (or Preferences → Library).
# Remaining arguments are passed to the binary.

set -eu

root=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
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
# Certify and meson compile stay on the local crate and advisory caches.
# GitHub network is an in-app action, not part of this launch.
export CARGO_NET_OFFLINE="${CARGO_NET_OFFLINE:-true}"

# Build needs .pc files (headers + link flags). A runtime .so is not enough.
# --no-build only launches an already-linked binary.
if [ "$do_build" = 1 ]; then
    missing_pc=
    missing_deb=
    check_pc() {
        if ! pkg-config --exists "$1" 2>/dev/null; then
            missing_pc="${missing_pc} $1"
            missing_deb="${missing_deb} $2"
        fi
    }
    check_pc gtk4 libgtk-4-dev
    check_pc libadwaita-1 libadwaita-1-dev
    check_pc vte-2.91-gtk4 libvte-2.91-gtk4-dev
    check_pc libgit2 libgit2-dev
    check_pc gtksourceview-5 libgtksourceview-5-dev
    check_pc libsoup-3.0 libsoup-3.0-dev
    check_pc libsecret-1 libsecret-1-dev
    if [ -n "$missing_pc" ]; then
        echo "git-manager: pkg-config cannot find:${missing_pc}" >&2
        echo "Install:${missing_deb}" >&2
        case " ${missing_pc} " in
            *" libgit2 "*)
                echo "libgit2.so (runtime) does not provide libgit2.pc; install libgit2-dev." >&2
                ;;
        esac
        case " ${missing_pc} " in
            *" gtksourceview-5 "*)
                echo "libgtksourceview-5.so (runtime) does not provide gtksourceview-5.pc; install libgtksourceview-5-dev." >&2
                ;;
        esac
        case " ${missing_pc} " in
            *" vte-2.91-gtk4 "*)
                echo "libvte-2.91-gtk4.so (runtime) does not provide vte-2.91-gtk4.pc; install libvte-2.91-gtk4-dev." >&2
                ;;
        esac
        case " ${missing_pc} " in
            *" libsoup-3.0 "*)
                echo "libsoup-3.0-0 (runtime SONAME) does not provide libsoup-3.0.pc; install libsoup-3.0-dev." >&2
                ;;
        esac
        case " ${missing_pc} " in
            *" libsecret-1 "*)
                echo "libsecret-1-0 (runtime SONAME) does not provide libsecret-1.pc; install libsecret-1-dev." >&2
                ;;
        esac
        exit 1
    fi
fi

meson_bin=$(command -v meson) || {
    echo "git-manager: meson not on PATH." >&2
    exit 1
}

if [ "$do_build" = 1 ]; then
    command -v python3 >/dev/null || {
        echo "git-manager: python3 not on PATH (required to certify)." >&2
        exit 1
    }
    python3 "$root/src/build/certify.py" --pre
    if [ ! -f "$root/build/build.ninja" ]; then
        "$meson_bin" setup "$root/build"
    fi
    "$meson_bin" compile -C "$root/build"
    python3 "$root/src/build/certify.py" --post --binary "$root/build/git-mgr"
fi

bin=$root/build/git-mgr
if [ ! -x "$bin" ]; then
    echo "git-mgr: missing $bin (omit --no-build, or run: meson compile -C build)." >&2
    exit 1
fi

# Noun-folder SVGs stay the only source. This links them into the hicolor
# layout GTK searches. System shares stay after it so Adwaita still resolves.
sh "$root/src/build/link-dev-icons.sh"
export XDG_DATA_DIRS="$root/build/share:$root/data:/usr/local/share:/usr/share${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"

# A different application id from the installed git-mgr, so both can stay
# open. Settings, the icon, and the secret schema stay on
# io.github.gitmanager.GitManager. The window title is "Git Manager (dev)".

schema_dir=$root/build/data
mkdir -p "$schema_dir"
if command -v glib-compile-schemas >/dev/null 2>&1; then
    glib-compile-schemas "$root/data" --targetdir "$schema_dir"
    export GSETTINGS_SCHEMA_DIR=$schema_dir
fi

exec env GIT_MGR_DEVEL=1 "$bin" "$@"
