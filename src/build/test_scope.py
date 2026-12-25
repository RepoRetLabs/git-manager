#!/usr/bin/env python3
"""List cargo test filters for Rust files under src/ that differ from HEAD.

Changed files come from density.py (``git diff --name-only HEAD`` plus
untracked ``src/**/*.rs``). One filter per line, then exit 0. ``--run``
executes each filter through ``test_git_mgr.py`` (counter and failures only).
No changed ``.rs`` files prints ``no changed rust files``.
"""
from __future__ import annotations

import argparse
import importlib.util
import sys
from pathlib import Path


def _load_density():
    path = Path(__file__).resolve().with_name("density.py")
    spec = importlib.util.spec_from_file_location("git_manager_density_for_scope", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


DENSITY = _load_density()


def rust_filter(rel: str) -> str | None:
    """Map ``src/a/b/c.rs`` to ``a::b::c``. ``c_tests.rs`` maps to ``a::b::c``.

    A trailing ``mod.rs`` is the parent module. Not a git call.
    """
    text = rel.strip().replace("\\", "/")
    if len(text) >= 2 and text[0] == '"' and text[-1] == '"':
        text = text[1:-1]
    if text.startswith("./"):
        text = text[2:]
    if not text.endswith(".rs"):
        return None
    if text != "src" and not text.startswith("src/"):
        return None
    parts = text.split("/")[1:]
    if not parts:
        return None
    last = parts[-1]
    if last == "mod.rs":
        parts = parts[:-1]
    else:
        stem = last[: -len(".rs")]
        if stem.endswith("_tests"):
            stem = stem[: -len("_tests")]
        if not stem:
            return None
        parts[-1] = stem
    if not parts:
        return None
    return "::".join(parts)


def filters_for(root: Path, files: list[Path]) -> list[str]:
    """Unique filters in path order."""
    found: list[str] = []
    seen: set[str] = set()
    for path in files:
        name = rust_filter(DENSITY._display(root, path))
        if name is None or name in seen:
            continue
        seen.add(name)
        found.append(name)
    return found


def _load_reporter():
    path = Path(__file__).resolve().with_name("test_git_mgr.py")
    spec = importlib.util.spec_from_file_location("git_manager_test_git_mgr", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main(argv: list[str] | None = None) -> int:
    """Print filters. Run cargo only when ``--run`` is set."""
    parser = argparse.ArgumentParser(
        description="List cargo test filters for Rust files under src/ that differ from HEAD."
    )
    parser.add_argument(
        "--run",
        action="store_true",
        help="Run each filter through test_git_mgr.py.",
    )
    args = parser.parse_args(argv)
    root = DENSITY.repo_root()
    files = DENSITY._changed_rs(root)
    if files is None:
        print("could not list changed rust files")
        return 0
    names = filters_for(root, files)
    if not names:
        print("no changed rust files")
        return 0
    for name in names:
        print(name)
    if not args.run:
        return 0
    reporter = _load_reporter()
    for name in names:
        code = reporter.run(root, [name])
        if code != 0:
            return code
    return 0


if __name__ == "__main__":
    sys.exit(main())
