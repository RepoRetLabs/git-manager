#!/usr/bin/env python3
"""Report Rust line budgets under src/. Always exits 0.

Default: ``.rs`` files under ``src/`` that differ from HEAD (``git diff
--name-only HEAD`` plus untracked ``src/**/*.rs``). ``--all`` lists every
``src/**/*.rs`` file. Positional paths skip git. This does not write
``density-baseline.txt`` and it is not a certify gate.

A ``*_tests.rs`` file is all test lines. An inline ``#[cfg(test)]`` mod is
test lines until its closing brace. Any other line is a product line,
including a ``#[cfg(test)]`` function. The brace count is approximate.
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

PRODUCT_SOFT = 800
PRODUCT_HARD = 1500
TEST_SOFT = 1500
TEST_HARD = 2500

_CFG = r"#\[\s*cfg\s*\(\s*test\s*\)\s*\]"
_CFG_ONLY = re.compile(rf"^\s*{_CFG}\s*$")
_CFG_AND_MOD = re.compile(rf"^\s*{_CFG}\s*(?:pub(?:\s*\([^)]*\))?\s+)?mod\b")
_MOD = re.compile(r"^\s*(?:pub(?:\s*\([^)]*\))?\s+)?mod\b")


def repo_root() -> Path:
    """Repo root: this file lives at src/build/density.py."""
    return Path(__file__).resolve().parent.parent.parent


def count_lines(text: str, file_name: str) -> tuple[int, int, bool]:
    """Return product lines, test lines, and whether the first non-empty line is ``//!``."""
    lines = text.splitlines()
    has_doc = _has_module_doc(lines)
    if file_name.endswith("_tests.rs"):
        return 0, len(lines), has_doc
    product = 0
    test = 0
    index = 0
    total = len(lines)
    while index < total:
        mod_at = _cfg_test_mod_at(lines, index)
        if mod_at is None:
            product += 1
            index += 1
            continue
        end = _test_region_end(lines, mod_at)
        if end <= index:
            product += 1
            index += 1
            continue
        test += end - index
        index = end
    return product, test, has_doc


def budget_note(product: int, test: int) -> str:
    """Word for the report. Not a process status."""
    if product > PRODUCT_HARD or test > TEST_HARD:
        return "over hard"
    if product > PRODUCT_SOFT or test > TEST_SOFT:
        return "over soft"
    return "within"


def format_report(label: str, text: str, file_name: str) -> str:
    """One report line: counts, both budgets, module-doc flag, and budget word."""
    product, test, has_doc = count_lines(text, file_name)
    doc = "yes" if has_doc else "no"
    return (
        f"{label}  product {product}  test {test}  "
        f"soft product {PRODUCT_SOFT} test {TEST_SOFT}  "
        f"hard product {PRODUCT_HARD} test {TEST_HARD}  "
        f"//! {doc}  {budget_note(product, test)}"
    )


def main(argv: list[str] | None = None) -> int:
    """Print the report and return 0."""
    parser = argparse.ArgumentParser(
        description="Report Rust line budgets under src/. Always exits 0."
    )
    parser.add_argument(
        "--all",
        action="store_true",
        help="Report every src/**/*.rs file instead of files that differ from HEAD.",
    )
    parser.add_argument(
        "paths",
        nargs="*",
        help="Report these files and skip git.",
    )
    args = parser.parse_args(argv)
    if args.paths:
        for raw in args.paths:
            path = Path(raw)
            text = _read_text(path)
            if text is None:
                print(f"{raw}  not read")
                continue
            print(format_report(raw, text, path.name))
        return 0
    root = repo_root()
    if args.all:
        files = _all_rs(root)
        if not files:
            print("No .rs files under src/.")
            return 0
    else:
        files = _changed_rs(root)
        if files is None:
            print("Could not list .rs files under src/ that differ from HEAD.")
            return 0
        if not files:
            print("No .rs files under src/ differ from HEAD.")
            return 0
    for path in files:
        label = _display(root, path)
        text = _read_text(path)
        if text is None:
            print(f"{label}  not read")
            continue
        print(format_report(label, text, path.name))
    return 0


def _has_module_doc(lines: list[str]) -> bool:
    for line in lines:
        stripped = line.strip()
        if stripped:
            return stripped.startswith("//!")
    return False


def _cfg_test_mod_at(lines: list[str], index: int) -> int | None:
    """Line index of a mod that this ``#[cfg(test)]`` introduces, if any."""
    line = lines[index]
    if _CFG_AND_MOD.match(line):
        return index
    if not _CFG_ONLY.match(line):
        return None
    cursor = index + 1
    while cursor < len(lines):
        stripped = lines[cursor].strip()
        if stripped == "" or stripped.startswith("#["):
            cursor += 1
            continue
        if _MOD.match(lines[cursor]):
            return cursor
        return None
    return None


def _test_region_end(lines: list[str], mod_at: int) -> int:
    """Index after the cfg(test) mod. A semicolon mod does not swallow the file."""
    depth = 0
    seen_open = False
    for index in range(mod_at, len(lines)):
        for event in _events(lines[index]):
            if event == "open":
                seen_open = True
                depth += 1
            elif event == "close" and seen_open:
                depth -= 1
                if depth <= 0:
                    return index + 1
            elif event == "semi" and not seen_open:
                return index + 1
    return len(lines)


def _events(line: str) -> list[str]:
    """Brace and semicolon events, skipping // comments and plain strings."""
    events: list[str] = []
    index = 0
    limit = len(line)
    in_string = False
    while index < limit:
        char = line[index]
        if in_string:
            if char == "\\" and index + 1 < limit:
                index += 2
                continue
            if char == '"':
                in_string = False
            index += 1
            continue
        if char == "/" and index + 1 < limit and line[index + 1] == "/":
            break
        if char == '"':
            in_string = True
            index += 1
            continue
        if char == "{":
            events.append("open")
        elif char == "}":
            events.append("close")
        elif char == ";":
            events.append("semi")
        index += 1
    return events


def _read_text(path: Path) -> str | None:
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None


def _git_output(root: Path, argv: list[str]) -> str | None:
    try:
        proc = subprocess.run(
            argv,
            cwd=root,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            check=False,
        )
    except OSError:
        return None
    if proc.returncode != 0:
        return None
    return proc.stdout


def _under_src_rs(root: Path, raw: str) -> Path | None:
    rel = raw.strip().replace("\\", "/")
    if len(rel) >= 2 and rel[0] == '"' and rel[-1] == '"':
        rel = rel[1:-1]
    if rel.startswith("./"):
        rel = rel[2:]
    if not rel.endswith(".rs"):
        return None
    if rel != "src" and not rel.startswith("src/"):
        return None
    path = (root / rel).resolve()
    src = (root / "src").resolve()
    try:
        path.relative_to(src)
    except ValueError:
        return None
    if not path.is_file():
        return None
    return path


def _changed_rs(root: Path) -> list[Path] | None:
    diff = _git_output(root, ["git", "diff", "--name-only", "HEAD", "--", "src"])
    others = _git_output(
        root,
        ["git", "ls-files", "--others", "--exclude-standard", "--", "src"],
    )
    if diff is None or others is None:
        return None
    found: list[Path] = []
    seen: set[str] = set()
    for raw in diff.splitlines() + others.splitlines():
        path = _under_src_rs(root, raw)
        if path is None:
            continue
        key = path.as_posix()
        if key in seen:
            continue
        seen.add(key)
        found.append(path)
    found.sort(key=lambda item: item.as_posix())
    return found


def _all_rs(root: Path) -> list[Path]:
    src = root / "src"
    if not src.is_dir():
        return []
    files = [path for path in src.rglob("*.rs") if path.is_file()]
    files.sort(key=lambda item: item.as_posix())
    return files


def _display(root: Path, path: Path) -> str:
    try:
        return path.resolve().relative_to(root.resolve()).as_posix()
    except ValueError:
        return path.as_posix()


if __name__ == "__main__":
    sys.exit(main())
