#!/usr/bin/env python3
"""Offline contract for certify's cargo-audit invocation."""

from __future__ import annotations

import importlib.util
import unittest
from pathlib import Path


def _load_certify():
    path = Path(__file__).resolve().with_name("certify.py")
    spec = importlib.util.spec_from_file_location("git_manager_certify", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CERTIFY = _load_certify()

_FETCH_FAILURE = """\
Fetching advisory database from `https://github.com/RustSec/advisory-db.git`
error: couldn't fetch advisory database: git operation failed: failed to prepare fetch
Caused by:
  -> An IO error occurred when talking to the server
  -> error sending request for url (https://github.com/RustSec/advisory-db.git/info/refs?service=git-upload-pack)
"""


class CertifyOfflineTests(unittest.TestCase):
    """cargo audit in certify must not fetch."""

    def test_argv_is_local_only(self) -> None:
        argv = CERTIFY.cargo_audit_argv()
        self.assertEqual(argv, ["cargo", "audit", "--no-fetch"])
        self.assertNotIn("--url", argv)
        self.assertNotIn("https://github.com/RustSec/advisory-db.git", argv)

    def test_fetch_failure_is_recognized(self) -> None:
        self.assertTrue(CERTIFY.advisory_fetch_refused(_FETCH_FAILURE))
        self.assertFalse(
            CERTIFY.advisory_fetch_refused("warning: 5 allowed warnings found\n")
        )

    def test_missing_database_is_recognized(self) -> None:
        self.assertTrue(
            CERTIFY.advisory_db_unreadable(
                "error: error loading advisory database: failed to open repository"
            )
        )
        self.assertTrue(
            CERTIFY.advisory_db_unreadable(
                "error: No such file or directory (os error 2) advisory-db"
            )
        )
        self.assertFalse(
            CERTIFY.advisory_db_unreadable("warning: 5 allowed warnings found\n")
        )

    def test_cargo_env_defaults_offline(self) -> None:
        import os

        saved = os.environ.pop("CARGO_NET_OFFLINE", None)
        try:
            env = CERTIFY.cargo_env(CERTIFY.repo_root())
            self.assertEqual(env.get("CARGO_NET_OFFLINE"), "true")
        finally:
            if saved is not None:
                os.environ["CARGO_NET_OFFLINE"] = saved

    def test_audit_command_stays_on_the_local_database(self) -> None:
        import os
        import subprocess

        saved = os.environ.pop("CARGO_NET_OFFLINE", None)
        try:
            env = CERTIFY.cargo_env(CERTIFY.repo_root())
        finally:
            if saved is not None:
                os.environ["CARGO_NET_OFFLINE"] = saved
        proc = subprocess.run(
            CERTIFY.cargo_audit_argv(),
            cwd=CERTIFY.repo_root(),
            env=env,
            text=True,
            encoding="utf-8",
            errors="replace",
            capture_output=True,
            check=False,
        )
        output = (proc.stdout or "") + (proc.stderr or "")
        self.assertNotIn("Fetching advisory database", output)
        self.assertNotIn("git-upload-pack", output)
        self.assertNotIn("Updating crates.io index", output)
        self.assertEqual(proc.returncode, 0, output[-1500:])

    def test_harness_source_has_no_fetching_audit(self) -> None:
        source = Path(__file__).resolve().with_name("certify.py").read_text(encoding="utf-8")
        self.assertIn("run_cargo_audit(", source)
        self.assertNotIn('["cargo", "audit"]', source)
        self.assertNotIn("advisory-db.git", source)


if __name__ == "__main__":
    unittest.main()
