#!/usr/bin/env python3
"""Counter and failure report for test_git_mgr.py. No cargo run."""

from __future__ import annotations

import importlib.util
import unittest
from pathlib import Path


def _load():
    path = Path(__file__).resolve().with_name("test_git_mgr.py")
    spec = importlib.util.spec_from_file_location("git_manager_test_git_mgr", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


REPORT = _load()


def _play(lines: list[str]):
    state = REPORT.State()
    sink = REPORT.MemorySink()
    for line in lines:
        REPORT.feed(state, line, sink)
    return state, sink


_FAIL_RUN = [
    "running 3 tests",
    "test tests::fails ... FAIL-NOISE",
    "FAIL-ERR",
    "",
    "thread 'tests::fails' (1) panicked at src/main.rs:10:9:",
    "assertion `left == right` failed: counts differ",
    "  left: 1",
    " right: 2",
    "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
    "stack backtrace:",
    "   0: __rustc::rust_begin_unwind",
    "   4: gm_report::tests::fails",
    "             at ./src/main.rs:10:9",
    "note: Some details are omitted, run with `RUST_BACKTRACE=full` for a verbose backtrace.",
    "FAILED",
    "test tests::passes ... PASS-NOISE",
    "PASS-ERR",
    "ok",
    "test tests::skipped ... ignored",
    "",
    "failures:",
    "",
    "failures:",
    "    tests::fails",
    "",
    "test result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s",
    "error: test failed, to rerun pass `--bin gm-report`",
]


class ReportTests(unittest.TestCase):
    def test_counter_counts_every_finished_test(self) -> None:
        self.assertEqual(REPORT.counter(2, 3), "2/3")
        self.assertNotIn("{", REPORT.counter(2, 3))

    def test_passes_emit_only_the_counter(self) -> None:
        state, sink = _play(
            [
                "running 2 tests",
                "test alpha ... ok",
                "test beta ... ok",
                "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s",
            ]
        )
        self.assertEqual(state.passed, 2)
        self.assertEqual(state.failed, 0)
        self.assertEqual(
            [item for item in sink.events if item[0] != "summary"],
            [("count", "0/2"), ("count", "1/2"), ("count", "2/2")],
        )
        self.assertEqual(sink.events[-1], ("summary", "2/2  passed 2, failed 0, ignored 0, 0.01s"))

    def test_failure_prints_during_the_run_and_hides_the_pass(self) -> None:
        state, sink = _play(_FAIL_RUN)
        self.assertEqual(state.done, 3)
        self.assertEqual(state.failed, 1)
        details = [item[1] for item in sink.events if item[0] == "detail"]
        self.assertEqual(len(details), 1)
        text = details[0]
        self.assertTrue(text.startswith("tests::fails\n"))
        self.assertIn("src/main.rs:10:9", text)
        self.assertIn("counts differ", text)
        self.assertIn("left: 1", text)
        self.assertIn("right: 2", text)
        self.assertIn("FAIL-NOISE", text)
        self.assertNotIn("note: run with `RUST_BACKTRACE=", text)
        self.assertNotIn("stack backtrace:", text)
        self.assertNotIn("rust_begin_unwind", text)
        self.assertNotIn("PASS-NOISE", text)
        self.assertNotIn("PASS-ERR", text)
        self.assertNotIn("test result:", text)
        kinds = [item[0] for item in sink.events]
        self.assertLess(kinds.index("detail"), kinds.index("summary"))
        self.assertEqual(
            sink.events[-1][1],
            "3/3  passed 1, failed 1, ignored 1, 0.00s\ntests::fails",
        )
        counts = [item[1] for item in sink.events if item[0] == "count"]
        self.assertEqual(counts, ["0/3", "1/3", "2/3", "3/3"])

    def test_a_status_stuck_to_output_still_counts_the_next_test(self) -> None:
        state, sink = _play(
            [
                "running 2 tests",
                "test alpha ... hellook",
                "test beta ... ok",
                "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
            ]
        )
        self.assertEqual(state.done, 2)
        self.assertEqual(state.failed, 0)
        self.assertFalse(any(item[0] == "detail" for item in sink.events))
        counts = [item[1] for item in sink.events if item[0] == "count"]
        self.assertEqual(counts, ["0/2", "1/2", "2/2"])

    def test_ignored_counts_toward_the_total(self) -> None:
        state, sink = _play(
            [
                "running 1 test",
                "test card_shots ... ignored",
            ]
        )
        self.assertEqual(state.done, 1)
        self.assertEqual(state.ignored, 1)
        self.assertEqual(state.failed, 0)
        self.assertEqual(
            [item for item in sink.events if item[0] == "count"],
            [("count", "0/1"), ("count", "1/1")],
        )

    def test_compile_text_is_kept_when_the_suite_never_starts(self) -> None:
        state, sink = _play(["error[E0425]: cannot find value `missing` in this scope"])
        self.assertFalse(state.started)
        self.assertEqual(sink.events, [])
        self.assertIn("cannot find value", "".join(state.loose))

    def test_harness_keeps_one_test_at_a_time_and_pretty_output(self) -> None:
        argv = REPORT.cargo_argv(
            ["worktree::workdir", "--format", "json", "--test-threads=8", "--quiet"]
        )
        self.assertEqual(
            argv,
            [
                "cargo",
                "test",
                "--offline",
                "--quiet",
                "--bin",
                "git-mgr",
                "--",
                "--test-threads=1",
                "--format",
                "pretty",
                "--color",
                "never",
                "--nocapture",
                "worktree::workdir",
            ],
        )


if __name__ == "__main__":
    unittest.main()
