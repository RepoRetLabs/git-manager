#!/bin/sh
# Symlink data/icons/Adwaita sources into the layouts Meson installs.
# Bytes stay in the noun folders. build/ is gitignored.
set -eu

root=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
src_icons=$root/data/icons
dest=$root/build/share/icons
app_id=$(sed -n "s/^application_id = '\\([^']*\\)'/\\1/p" "$root/meson.build")
if [ -z "$app_id" ]; then
    echo "link-dev-icons: application_id missing in meson.build" >&2
    exit 1
fi

python3 - "$root/data/meson.build" "$src_icons" "$dest" "$app_id" << 'PY'
import pathlib, re, sys
meson, icons, dest, app_id = sys.argv[1:]
text = pathlib.Path(meson).read_text()
icons = pathlib.Path(icons)
dest = pathlib.Path(dest)
chunk = []
depth = 0
started = False
for line in text.splitlines():
    if not started:
        if line.startswith("install_data("):
            started = True
            depth = line.count("(") - line.count(")")
            chunk = [line]
            if depth == 0:
                started = False
        continue
    chunk.append(line)
    depth += line.count("(") - line.count(")")
    if depth > 0:
        continue
    block = "\n".join(chunk)
    started = False
    if "icons" not in block:
        continue
    install = block.split("install_dir:", 1)[1]
    quoted = re.findall(r"'([^']+)'", install)
    rel = [token for token in quoted if token not in ("datadir", "icons")]
    # rel begins with the theme name, then size and context.
    if not rel or rel[0] not in ("hicolor", "git-manager"):
        raise SystemExit(f"link-dev-icons: unexpected install_dir in:\n{block}")
    out_dir = dest.joinpath(*rel)
    out_dir.mkdir(parents=True, exist_ok=True)
    for raw in block.split("install_dir:")[0].splitlines():
        raw = raw.strip().rstrip(",")
        if "application_id" in raw and "icons/Adwaita/app" in raw:
            suffix = ".svg"
            if "-busy-symbolic" in raw:
                suffix = "-busy-symbolic.svg"
            elif "-symbolic" in raw:
                suffix = "-symbolic.svg"
            src = icons / "Adwaita" / "app" / f"{app_id}{suffix}"
            name = src.name
        elif raw.startswith("'icons/Adwaita/") or raw.startswith("'icons/git-manager/"):
            rel_src = raw.strip("'")[len("icons/"):]
            src = icons / rel_src
            name = src.name
        else:
            continue
        if not src.is_file():
            raise SystemExit(f"link-dev-icons: missing {src}")
        link = out_dir / name
        if link.is_symlink() or link.exists():
            link.unlink()
        link.symlink_to(src)
PY
