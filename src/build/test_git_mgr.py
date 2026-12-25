#!/usr/bin/env python3
"""Run the git-mgr suite and print n/N, failures as they happen, then a summary.

``n`` counts every finished test (passed, failed, and ignored). ``N`` is how
many this run started. Passing tests print nothing else. A failure prints its
name, panic location, assertion, and captured output when that test finishes.
The stack backtrace is left off. The last lines are the counts and the failed
names. Tests run one at a time so that output stays with the test that wrote it.
"""
from __future__ import annotations

import os
import pty
import re
import subprocess
import sys
from pathlib import Path


_RUNNING = re.compile(r"^running (\d+) tests?$")
_OPEN = re.compile(r"^test (.*?) \.\.\. ?(.*)$")
_STATUS = frozenset({"ok", "FAILED", "ignored"})
_RESULT = re.compile(
    r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored; "
    r"(\d+) measured; (\d+) filtered out; finished in ([\d.]+)s$"
)


def repo_root() -> Path:
    """Repository root. This file lives at ``src/build/``."""
    return Path(__file__).resolve().parents[2]


def counter(done: int, total: int) -> str:
    """Progress text. ``done`` is every finished test, not only failures."""
    return f"{done}/{total}"


class State:
    """Suite progress. ``loose`` holds lines from a run that never started."""

    def __init__(self) -> None:
        self.total: int | None = None
        self.done = 0
        self.passed = 0
        self.failed = 0
        self.ignored = 0
        self.started = False
        self.tail = False
        self.summarized = False
        self.name: str | None = None
        self.buf: list[str] = []
        self.failed_names: list[str] = []
        self.loose: list[str] = []


class MemorySink:
    """Records counter, failure, and summary events for a unit test."""

    def __init__(self) -> None:
        self.events: list[tuple] = []

    def count(self, text: str) -> None:
        self.events.append(("count", text))

    def detail(self, text: str) -> None:
        self.events.append(("detail", text))

    def summary(self, text: str) -> None:
        self.events.append(("summary", text))


class StreamSink:
    """A terminal rewrites one ``n/N`` line. A pipe prints it when a test fails."""

    def __init__(self, out: object) -> None:
        self.out = out
        self.last: str | None = None
        self.tty = bool(getattr(out, "isatty", lambda: False)())
        self.counter_open = False
        self.summarized = False

    def count(self, text: str) -> None:
        self.last = text
        if self.tty:
            self.out.write("\r" + text)
            self.out.flush()
            self.counter_open = True

    def detail(self, text: str) -> None:
        if self.tty and self.counter_open:
            self.out.write("\n")
            self.counter_open = False
        elif not self.tty and self.last is not None:
            self.out.write(self.last + "\n")
        self.out.write(text)
        if not text.endswith("\n"):
            self.out.write("\n")
        self.out.flush()

    def summary(self, text: str) -> None:
        line = text if text.endswith("\n") else text + "\n"
        if self.tty and self.counter_open:
            self.out.write("\r" + line)
            self.counter_open = False
        else:
            self.out.write(line)
        self.out.flush()
        self.summarized = True

    def finish(self) -> None:
        if self.summarized or self.last is None:
            return
        if self.tty and self.counter_open:
            self.out.write("\n")
        elif not self.tty:
            self.out.write(self.last + "\n")
        self.out.flush()


def _failure_text(buf: list[str]) -> str:
    """Drop the stack backtrace. Keep the panic line, the assertion, and output."""
    kept: list[str] = []
    for line in buf:
        if line.strip() == "stack backtrace:":
            break
        if line.startswith("note: run with `RUST_BACKTRACE="):
            continue
        kept.append(line)
    if kept and kept[-1].endswith("FAILED") and kept[-1].strip() != "FAILED":
        kept[-1] = kept[-1][: -len("FAILED")].rstrip()
    while kept and not kept[-1].strip():
        kept.pop()
    return "\n".join(kept).strip()


def _infer_status(buf: list[str]) -> str:
    """Status when the harness glued ``FAILED`` onto the test's last line."""
    for line in reversed(buf):
        text = line.strip()
        if not text:
            continue
        if text == "FAILED" or text.endswith("FAILED") or "panicked at " in text:
            return "FAILED"
        if text == "ignored":
            return "ignored"
        return "ok"
    return "ok"


def _close(state: State, sink: object, status: str) -> None:
    """Count one finished test. Print output only when it failed."""
    name = state.name or "(unnamed)"
    body = _failure_text(state.buf)
    state.name = None
    state.buf = []
    state.done += 1
    if status == "ok":
        state.passed += 1
    elif status == "ignored":
        state.ignored += 1
    else:
        state.failed += 1
        state.failed_names.append(name)
    if state.total is not None:
        sink.count(counter(state.done, state.total))
    if status == "FAILED":
        sink.detail(name if not body else name + "\n" + body)


def _finish_open(state: State, sink: object) -> None:
    """Close a test whose status word never landed on its own line."""
    if state.name is not None:
        _close(state, sink, _infer_status(state.buf))


def _begin(state: State, name: str, rest: str) -> None:
    state.name = name
    state.buf = []
    if rest and rest not in _STATUS:
        state.buf.append(rest)


def format_summary(state: State, match: re.Match[str]) -> str:
    """One line: finished/started, the harness counts, and the elapsed time."""
    passed, failed, ignored, measured, filtered, seconds = match.groups()
    ran = int(passed) + int(failed) + int(ignored) + int(measured)
    total = state.total if state.total is not None else ran
    parts = [f"passed {passed}", f"failed {failed}", f"ignored {ignored}"]
    if int(measured):
        parts.append(f"measured {measured}")
    if int(filtered):
        parts.append(f"filtered {filtered}")
    line = f"{ran}/{total}  " + ", ".join(parts) + f", {seconds}s"
    if state.failed_names:
        return line + "\n" + "\n".join(state.failed_names)
    return line


def fallback_summary(state: State) -> str:
    """Counts from the lines we saw, when the harness printed no result line."""
    total = state.total if state.total is not None else state.done
    line = (
        f"{state.done}/{total}  "
        f"passed {state.passed}, failed {state.failed}, ignored {state.ignored}"
    )
    if state.failed_names:
        return line + "\n" + "\n".join(state.failed_names)
    return line


def feed(state: State, line: str, sink: object) -> None:
    """Read one combined harness line."""
    raw = line.rstrip("\r\n")
    if state.tail:
        match = _RESULT.match(raw)
        if match:
            sink.summary(format_summary(state, match))
            state.summarized = True
        return
    if state.name is not None and raw in _STATUS:
        _close(state, sink, raw)
        return
    if raw == "failures:" or _RESULT.match(raw):
        _finish_open(state, sink)
        if raw == "failures:":
            state.tail = True
            return
        finished = _RESULT.match(raw)
        if finished:
            sink.summary(format_summary(state, finished))
            state.summarized = True
            state.tail = True
        return
    opened = _OPEN.match(raw)
    if opened:
        if state.name is not None:
            _finish_open(state, sink)
        name, rest = opened.group(1), opened.group(2)
        if rest in _STATUS:
            _begin(state, name, "")
            _close(state, sink, rest)
        else:
            _begin(state, name, rest)
        return
    if state.name is not None:
        state.buf.append(raw)
        return
    started = _RUNNING.match(raw)
    if started and not state.started:
        state.total = int(started.group(1))
        state.started = True
        sink.count(counter(state.done, state.total))
        return
    if not state.started and raw:
        state.loose.append(raw + "\n")


def cargo_argv(harness: list[str]) -> list[str]:
    """Quiet offline ``git-mgr`` suite. One test at a time, output captured by us."""
    extra: list[str] = []
    skip_value = False
    for arg in harness:
        if skip_value:
            skip_value = False
            continue
        if arg in ("--format", "--color", "--test-threads", "--report-time"):
            skip_value = True
            continue
        if arg in ("--nocapture", "--no-capture", "-q", "--quiet"):
            continue
        if (
            arg.startswith("--format=")
            or arg.startswith("--color=")
            or arg.startswith("--test-threads=")
        ):
            continue
        extra.append(arg)
    return [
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
        *extra,
    ]


def harness_from(argv: list[str]) -> list[str]:
    """Drop one leading ``--``. The rest are libtest arguments."""
    if argv and argv[0] == "--":
        return argv[1:]
    return list(argv)


def _child_env() -> dict[str, str]:
    env = dict(os.environ)
    env["CARGO_TERM_COLOR"] = "never"
    env.pop("RUST_BACKTRACE", None)
    return env


def _widen(fd: int) -> None:
    """Give the harness a wide terminal so a long test name stays on one line."""
    import fcntl
    import struct
    import termios

    winsize = struct.pack("HHHH", 64, 2000, 0, 0)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, winsize)


def _read_child(master: int, state: State, sink: object) -> None:
    pending = ""
    while True:
        try:
            chunk = os.read(master, 4096)
        except OSError:
            break
        if not chunk:
            break
        pending += chunk.decode("utf-8", "replace")
        while "\n" in pending:
            line, pending = pending.split("\n", 1)
            feed(state, line, sink)
    if pending:
        feed(state, pending, sink)


def run(root: Path, harness: list[str], out: object | None = None) -> int:
    """Run the suite. Return cargo's status, or 1 when a failure was parsed."""
    stream = StreamSink(sys.stdout if out is None else out)
    state = State()
    cmd = cargo_argv(harness)
    master, slave = pty.openpty()
    try:
        _widen(slave)
    except OSError:
        pass
    try:
        proc = subprocess.Popen(
            cmd,
            cwd=root,
            env=_child_env(),
            stdin=slave,
            stdout=slave,
            stderr=slave,
            close_fds=True,
        )
    except OSError as err:
        os.close(slave)
        os.close(master)
        print(f"cargo test failed: {err}", file=sys.stderr)
        return 1
    os.close(slave)
    try:
        _read_child(master, state, stream)
    finally:
        os.close(master)
    if state.name is not None:
        _close(state, stream, "FAILED")
    code = proc.wait()
    if not state.started:
        blob = "".join(state.loose)
        if blob:
            sys.stderr.write(blob)
            if not blob.endswith("\n"):
                sys.stderr.write("\n")
    elif not state.summarized:
        stream.summary(fallback_summary(state))
    stream.finish()
    if state.failed and code == 0:
        return 1
    return code


def main(argv: list[str] | None = None) -> int:
    """Report ``cargo test --bin git-mgr`` as ``n/N``, live failures, and a summary."""
    args = sys.argv[1:] if argv is None else argv
    return run(repo_root(), harness_from(args))


if __name__ == "__main__":
    sys.exit(main())
