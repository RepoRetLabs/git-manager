#!/usr/bin/env python3
"""Counts and exit status for density.py. The cases do not need a git repo."""

from __future__ import annotations

import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


def _load_density():
    path = Path(__file__).resolve().with_name("density.py")
    spec = importlib.util.spec_from_file_location("git_manager_density", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


DENSITY = _load_density()
SCRIPT = Path(__file__).resolve().with_name("density.py")

_INLINE = """\
fn live() {
    let n = 1;
}

#[cfg(test)]
mod tests {
    fn check() {
        let n = 2;
    }
}

fn after() {}
"""

_DECLARED = """\
fn live() {}

#[cfg(test)]
#[path = "build/schema_tool.rs"]
mod schema_tool;

fn after() {}
"""


class DensityCountTests(unittest.TestCase):
    """Line split and report words. The process status stays 0."""

    def test_inline_cfg_test_module_splits_lines(self) -> None:
        product, test, has_doc = DENSITY.count_lines(_INLINE, "sample.rs")
        self.assertEqual((product, test, has_doc), (6, 6, False))
        product, test, has_doc = DENSITY.count_lines(_DECLARED, "sample.rs")
        self.assertEqual((product, test, has_doc), (4, 3, False))
        product, test, _has_doc = DENSITY.count_lines("fn a() {}\n", "pane_tests.rs")
        self.assertEqual((product, test), (0, 1))

    def test_over_soft_product_exits_zero(self) -> None:
        body = "//! counted\n" + ("let _n = 1;\n" * 800)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "wide.rs"
            path.write_text(body, encoding="utf-8")
            proc = _run(path)
            self.assertFalse((Path(tmp) / "density-baseline.txt").exists())
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("product 801", proc.stdout)
        self.assertIn("over soft", proc.stdout)
        self.assertNotIn("over hard", proc.stdout)

    def test_missing_module_doc_exits_zero(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "plain.rs"
            path.write_text("fn live() {}\n", encoding="utf-8")
            proc = _run(path)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("//! no", proc.stdout)
        self.assertIn("within", proc.stdout)


def _run(path: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(SCRIPT), str(path)],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )


if __name__ == "__main__":
    unittest.main()
