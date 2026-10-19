#!/usr/bin/env python3
"""Mapper for test_scope.py. The case does not need a git repo."""

from __future__ import annotations

import importlib.util
import unittest
from pathlib import Path


def _load_scope():
    path = Path(__file__).resolve().with_name("test_scope.py")
    spec = importlib.util.spec_from_file_location("git_manager_test_scope", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SCOPE = _load_scope()


class TestScopeMapTests(unittest.TestCase):
    """File path to cargo filter. No git and no cargo."""

    def test_excludes_maps_without_git(self) -> None:
        self.assertEqual(SCOPE.rust_filter("src/worktree/excludes.rs"), "worktree::excludes")


if __name__ == "__main__":
    unittest.main()
