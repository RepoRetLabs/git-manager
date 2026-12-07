#!/bin/sh
# Extracted from markdown-editor build-aux/cargo.sh.
# Meson cargo wrapper. Meson command: is not a shell — keep all steps here.
# Usage: cargo.sh BUILD_ROOT SOURCE_ROOT OUTPUT BUILDTYPE CARGO_BIN
set -eu

build_root=$1
source_root=$2
output=$3
buildtype=${4:-debugoptimized}
cargo_bin=${5:-cargo}

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$build_root/target}"
# Fail the build instead of statically linking a vendored libgit2.
export LIBGIT2_NO_VENDOR="${LIBGIT2_NO_VENDOR:-1}"
export OPENSSL_NO_VENDOR="${OPENSSL_NO_VENDOR:-1}"
export LIBSSH2_SYS_USE_PKG_CONFIG="${LIBSSH2_SYS_USE_PKG_CONFIG:-1}"
# Compile uses the local crate cache. Unset or set false only for an
# explicit `cargo fetch`. GitHub network stays in the running app.
export CARGO_NET_OFFLINE="${CARGO_NET_OFFLINE:-true}"
# Public OAuth App client ID (may be empty). Empty keeps the built-in ID. rustc reads option_env!.
export GIT_MANAGER_GITHUB_CLIENT_ID="${GIT_MANAGER_GITHUB_CLIENT_ID:-}"

# Rename --bin when the Cargo [[bin]] name changes.
case "$buildtype" in
  debug)
    cargo_profile=debug
    "$cargo_bin" build --manifest-path "$source_root/Cargo.toml" --bin git-mgr
    ;;
  *)
    cargo_profile=release
    "$cargo_bin" build --manifest-path "$source_root/Cargo.toml" --bin git-mgr --release
    ;;
esac

# mv over a running git-mgr (Linux keeps the old inode). In-place cp hits ETXTBSY.
src="$CARGO_TARGET_DIR/$cargo_profile/git-mgr"
tmp="$output.tmp.$$"
cp "$src" "$tmp"
chmod +x "$tmp"
mv -f "$tmp" "$output"
