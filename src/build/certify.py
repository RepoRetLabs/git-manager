#!/usr/bin/env python3
"""Pre/post compile self-attestation for Git Manager (kit Domain A/B).

Writes tracked certification/last_certification.pre.* then the canonical
last_certification.* pair. On failure, writes certification/logs/ and exits 1.
Pre clears logs/. Python helper only — not a language-inventory surface.

Usage:
  python3 src/build/certify.py --pre
  python3 src/build/certify.py --post
  python3 src/build/certify.py --post --binary build/git-mgr

``--binary`` defaults to ``build/git-mgr``, or ``build/git-mgr.exe`` when
``os.name == "nt"``. ``--post`` reads that binary as bytes and records
``strip-check``. The check fails when any name in ``STRIP_MARKERS`` is
present. The same list is the inventory block in ``src/build/README.md``.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

# Domain A. ``--no-fetch`` skips the RustSec git fetch and the crates.io
# index update. A missing local ~/.cargo/advisory-db fails the check.
CARGO_AUDIT = ["cargo", "audit", "--no-fetch"]
_NO_FETCH_NOTE = "local advisory database (no fetch)"
_OFFLINE_PREFIX = (
    "certify does not fetch the RustSec advisory database or the crates.io index; "
    "a local ~/.cargo/advisory-db is required"
)
_FETCH_MARKERS = (
    "couldn't fetch advisory database",
    "failed to prepare fetch",
    "error sending request for url",
    "git-upload-pack",
    "couldn't update crates.io index",
    "network is unreachable",
    "temporary failure in name resolution",
    "could not resolve host",
    "connection refused",
    "failed to lookup address",
    "operation timed out",
)


def cargo_audit_argv() -> list[str]:
    """Audit argv. Never fetches RustSec or updates the crates.io index."""
    return list(CARGO_AUDIT)


def advisory_fetch_refused(output: str) -> bool:
    """True when cargo-audit tried to reach the network and failed."""
    text = output.lower()
    return any(marker in text for marker in _FETCH_MARKERS)


def advisory_db_unreadable(output: str) -> bool:
    """True when the local advisory database cannot be opened."""
    text = output.lower()
    if "error loading advisory database" in text:
        return True
    if "failed to open repository" in text:
        return True
    return "advisory-db" in text and "no such file" in text


CLIPPY = [
    "cargo",
    "clippy",
    "--all-targets",
    "--",
    "-D",
    "clippy::correctness",
    "-D",
    "clippy::suspicious",
    "-D",
    "clippy::style",
    "-A",
    "clippy::complexity",
]
DISCLAIMER = (
    "Developer self-attestation of automated Domain A (security/SAST) and "
    "Domain B (code validation) checks, plus post-compile ELF hardening and a "
    "release byte scan for test-only and debug-only names when Phase is post. Not a "
    "third-party audit, SOC 2, or ISO seal. Not a product launcher."
)
# Names that must stay out of the release binary. Order matches the
# inventory fence in src/build/README.md. certify_tests.py compares them.
STRIP_MARKERS = (
    "test_support",
    "schema_tool",
    "picker_size",
    "card_shots",
    "pane_tests",
    "GM_TEST_SCHEMA_DIR",
    "GM_VISUAL",
    "run_enter_hits",
    "GIT_MGR_PICKER_DEBUG",
)
CHECK_FIELDS = (
    "Name",
    "Domain",
    "Language",
    "Passed",
    "Severity",
    "Detail",
    "DurationMs",
)
ELF_CHECKS = (
    "elf-gnu-relro",
    "elf-bind-now",
    "elf-pie",
)


def default_binary(os_name: str = os.name) -> str:
    """Release binary ``--post`` inspects when ``--binary`` is omitted."""
    if os_name == "nt":
        return "build/git-mgr.exe"
    return "build/git-mgr"


def repo_root() -> Path:
    return Path(__file__).resolve().parent.parent.parent


def cert_dir(root: Path) -> Path:
    return root / "certification"


def logs_dir(root: Path) -> Path:
    return cert_dir(root) / "logs"


def utc_now() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def bool_txt(value: bool) -> str:
    return "true" if value else "false"


def display_path(root: Path, path: Path) -> str:
    try:
        return str(path.resolve().relative_to(root.resolve()))
    except ValueError:
        return str(path)


def git_meta(root: Path) -> dict:
    def git(*args: str) -> str:
        try:
            return subprocess.check_output(
                ["git", *args],
                cwd=root,
                text=True,
                encoding="utf-8",
                errors="replace",
                stderr=subprocess.DEVNULL,
            ).strip()
        except (subprocess.CalledProcessError, FileNotFoundError, OSError):
            return ""

    return {
        "GitCommit": git("rev-parse", "HEAD") or None,
        "GitBranch": git("rev-parse", "--abbrev-ref", "HEAD") or None,
        "GitDirty": bool(git("status", "--porcelain")),
    }


def tool_env() -> dict[str, str]:
    env = os.environ.copy()
    cargo_bin = Path.home() / ".cargo" / "bin"
    if cargo_bin.is_dir():
        env["PATH"] = str(cargo_bin) + os.pathsep + env.get("PATH", "")
    return env


def cargo_env(root: Path) -> dict[str, str]:
    """Reuse Meson's Cargo dir so clippy does not rebuild a second target/.

    Cargo's own network stays off unless the caller already set
    ``CARGO_NET_OFFLINE``. ``cargo audit`` still needs ``--no-fetch``:
    its advisory git client does not read that variable.
    """
    env = tool_env()
    meson_target = root / "build" / "target"
    if meson_target.is_dir():
        env.setdefault("CARGO_TARGET_DIR", str(meson_target))
    env.setdefault("CARGO_NET_OFFLINE", "true")
    return env


def which(name: str, env: dict[str, str] | None = None) -> str | None:
    path = (env or os.environ).get("PATH")
    return shutil.which(name, path=path)


def tool_version(cmd: list[str], env: dict[str, str] | None = None) -> str | None:
    try:
        proc = subprocess.run(
            cmd,
            env=env or tool_env(),
            text=True,
            encoding="utf-8",
            errors="replace",
            capture_output=True,
            check=False,
        )
    except (FileNotFoundError, OSError):
        return None
    out = ((proc.stdout or "") + (proc.stderr or "")).strip()
    if not out:
        return None
    return out.splitlines()[0][:200]


def find_readelf(env: dict[str, str] | None = None) -> str | None:
    return which("readelf", env) or which("eu-readelf", env)


def normalize_check(check: dict) -> dict:
    out = {}
    for key in CHECK_FIELDS:
        if key in check:
            out[key] = check[key]
    out.setdefault("Name", "unknown")
    out.setdefault("Domain", "CodeValidation")
    out.setdefault("Language", "Rust")
    out.setdefault("Passed", False)
    out["Severity"] = "critical"
    out.setdefault("Detail", "")
    out.setdefault("DurationMs", 0)
    out["Passed"] = bool(out["Passed"])
    out["DurationMs"] = int(out["DurationMs"])
    return out


def write_log(log_path: Path, body: str) -> None:
    log_path.parent.mkdir(parents=True, exist_ok=True)
    log_path.write_text(body, encoding="utf-8")


def make_check(
    name: str,
    domain: str,
    passed: bool,
    detail: str,
    duration_ms: int,
    language: str = "Rust",
) -> dict:
    return {
        "Name": name,
        "Domain": domain,
        "Language": language,
        "Passed": bool(passed),
        "Severity": "critical",
        "Detail": detail,
        "DurationMs": int(duration_ms),
    }


def missing_python_module(mod: str, env: dict[str, str] | None = None) -> str | None:
    try:
        proc = subprocess.run(
            [sys.executable, "-m", mod, "--version"],
            env=env or tool_env(),
            text=True,
            encoding="utf-8",
            errors="replace",
            capture_output=True,
            check=False,
        )
    except FileNotFoundError:
        return f"missing tool: {sys.executable}"
    err = ((proc.stdout or "") + (proc.stderr or "")).lower()
    if proc.returncode == 0:
        return None
    if "no module named" in err:
        return f"missing tool: {mod}"
    return f"missing tool: {mod}"


def missing_cargo_component(
    env: dict[str, str], component: str, probe: list[str]
) -> str | None:
    if which("cargo", env) is None:
        return "missing tool: cargo"
    try:
        proc = subprocess.run(
            probe,
            env=env,
            text=True,
            encoding="utf-8",
            errors="replace",
            capture_output=True,
            check=False,
        )
    except FileNotFoundError:
        return "missing tool: cargo"
    except OSError as exc:
        return f"missing tool: {component} ({exc})"
    out = ((proc.stdout or "") + (proc.stderr or "")).lower()
    if proc.returncode == 0:
        return None
    if (
        "no such command" in out
        or "is not installed" in out
        or "not a command" in out
        or "could not execute" in out
    ):
        return f"missing tool: {component}"
    return f"missing tool: {component}"


def run_logged(
    name: str,
    domain: str,
    cmd: list[str],
    cwd: Path,
    log_path: Path,
    env: dict[str, str],
    language: str = "Rust",
) -> dict:
    start = time.monotonic()
    print(f"certify: {name}...", flush=True)
    try:
        proc = subprocess.run(
            cmd,
            cwd=cwd,
            env=env,
            text=True,
            encoding="utf-8",
            errors="replace",
            capture_output=True,
            check=False,
        )
        output = (proc.stdout or "") + (proc.stderr or "")
        passed = proc.returncode == 0
        detail = f"exit {proc.returncode}"
        if name == "cargo-audit" and passed:
            match = re.search(
                r"(\d+)\s+allowed warnings?", output, flags=re.IGNORECASE
            )
            if match or "allowed warnings" in output.lower():
                count = match.group(1) if match else None
                if count:
                    detail = f"exit 0; {count} allowed warnings"
                else:
                    detail = "exit 0; allowed warnings"
        write_log(log_path, f"$ {' '.join(cmd)}\n{output}")
        if not passed:
            rel = display_path(cwd, log_path)
            detail = f"exit {proc.returncode}; see {rel}"
            tail = "\n".join(output.strip().splitlines()[-20:])
            if tail:
                detail += f"\n{tail[:1500]}"
    except FileNotFoundError:
        passed = False
        detail = f"missing tool: {cmd[0]}"
        write_log(log_path, f"missing tool: {cmd[0]}\n$ {' '.join(cmd)}\n")
    duration_ms = int((time.monotonic() - start) * 1000)
    return make_check(name, domain, passed, detail, duration_ms, language=language)


def run_cargo_audit(root: Path, log_path: Path, env: dict[str, str]) -> dict:
    """Domain A audit against the local advisory database only."""
    check = run_logged(
        "cargo-audit",
        "Security",
        cargo_audit_argv(),
        root,
        log_path,
        env,
    )
    if check["Passed"]:
        if _NO_FETCH_NOTE not in check["Detail"]:
            check["Detail"] = f"{check['Detail']}; {_NO_FETCH_NOTE}"
        return check
    log_body = ""
    if log_path.is_file():
        log_body = log_path.read_text(encoding="utf-8", errors="replace")
    if advisory_fetch_refused(log_body) or advisory_db_unreadable(log_body):
        if _OFFLINE_PREFIX not in check["Detail"]:
            check["Detail"] = f"{_OFFLINE_PREFIX}; {check['Detail']}"
    return check


def skip_missing(
    name: str,
    domain: str,
    detail: str,
    log_path: Path,
    duration_ms: int = 0,
    language: str = "Rust",
) -> dict:
    write_log(log_path, f"{detail}\n")
    print(f"certify: {name}... missing", flush=True)
    return make_check(name, domain, False, detail, duration_ms, language=language)


def domain_pass(checks: list[dict], domain: str) -> bool:
    subset = [c for c in checks if c.get("Domain") == domain]
    if not subset:
        return True
    return all(bool(c.get("Passed")) for c in subset)


def collect_tool_versions(
    env: dict[str, str], readelf_bin: str | None = None
) -> dict[str, str]:
    versions = {
        "rustc": tool_version(["rustc", "--version"], env),
        "cargo": tool_version(["cargo", "--version"], env),
        "rustfmt": tool_version(["cargo", "fmt", "--version"], env),
        "clippy": tool_version(["cargo", "clippy", "--version"], env),
        "cargo-audit": tool_version(["cargo", "audit", "--version"], env),
        "pylint": tool_version([sys.executable, "-m", "pylint", "--version"], env),
        "bandit": tool_version([sys.executable, "-m", "bandit", "--version"], env),
    }
    if readelf_bin:
        versions["readelf"] = tool_version(
            [readelf_bin, "--version"], env
        ) or tool_version([readelf_bin, "-v"], env)
    return {key: value for key, value in versions.items() if value}


def build_doc(
    root: Path,
    phase: str,
    checks: list[dict],
    env: dict[str, str],
    readelf_bin: str | None = None,
) -> dict:
    checks = [normalize_check(c) for c in checks]
    sec = domain_pass(checks, "Security")
    code = domain_pass(checks, "CodeValidation")
    hard = domain_pass(checks, "Hardening")
    overall = bool(checks) and all(bool(c["Passed"]) for c in checks) and sec and code and hard
    pass_criteria = {
        "DomainB": (
            "cargo fmt --check; kit clippy flags exit 0; "
            "pylint src/nautilus score 10.00/10"
        ),
        "DomainA": (
            "cargo audit --no-fetch exit 0 (local advisory database; no RustSec or "
            "crates.io fetch; allowed warnings, including git2 unsound, still pass); "
            "bandit -r src/nautilus exit 0"
        ),
    }
    domains = {
        "Security": {"OverallPass": sec, "CriticalFailed": not sec},
        "CodeValidation": {"OverallPass": code, "CriticalFailed": not code},
    }
    if phase == "post" or any(c.get("Domain") == "Hardening" for c in checks):
        pass_criteria["Hardening"] = (
            "GNU_RELRO in program headers; BIND_NOW or FLAGS BIND_NOW in "
            "dynamic section; ELF Type DYN (PIE); strip-check finds no "
            "test-only marker bytes"
        )
        domains["Hardening"] = {"OverallPass": hard, "CriticalFailed": not hard}
    return {
        "CertificateType": "SecurityAndCodeValidationCertification",
        "Phase": phase,
        "OverallPass": overall,
        "Success": overall,
        "GeneratedAt": utc_now(),
        "RepoRoot": ".",
        **git_meta(root),
        "LanguageSurfaces": ["Rust", "Python"],
        "ToolVersions": collect_tool_versions(env, readelf_bin),
        "PassCriteria": pass_criteria,
        "Domains": domains,
        "Checks": checks,
        "Disclaimer": DISCLAIMER,
        "Message": (
            "OverallPass"
            if overall
            else "One or more critical checks failed; see certification/logs/"
        ),
    }


def write_pair(path_json: Path, path_txt: Path, doc: dict) -> None:
    path_json.parent.mkdir(parents=True, exist_ok=True)
    path_json.write_text(
        json.dumps(doc, indent=2, sort_keys=False) + "\n", encoding="utf-8"
    )
    lines = [
        "Git Manager — Security and code-validation certification",
        f"Phase: {doc.get('Phase')}",
        f"OverallPass: {bool_txt(bool(doc.get('OverallPass')))}",
        f"GitCommit: {doc.get('GitCommit')}",
        f"GitBranch: {doc.get('GitBranch')}",
        f"GeneratedAt: {doc.get('GeneratedAt')}",
        "",
        "== Security ==",
        f"OverallPass: {bool_txt(bool(doc['Domains']['Security']['OverallPass']))}",
        f"CriticalFailed: {bool_txt(bool(doc['Domains']['Security']['CriticalFailed']))}",
        "",
        "== Code validation ==",
        f"OverallPass: {bool_txt(bool(doc['Domains']['CodeValidation']['OverallPass']))}",
        (
            "CriticalFailed: "
            f"{bool_txt(bool(doc['Domains']['CodeValidation']['CriticalFailed']))}"
        ),
    ]
    if "Hardening" in doc["Domains"]:
        lines.extend(
            [
                "",
                "== Hardening ==",
                f"OverallPass: {bool_txt(bool(doc['Domains']['Hardening']['OverallPass']))}",
                (
                    "CriticalFailed: "
                    f"{bool_txt(bool(doc['Domains']['Hardening']['CriticalFailed']))}"
                ),
            ]
        )
    lines.extend(["", "== Checks =="])
    for check in doc.get("Checks", []):
        mark = "PASS" if check["Passed"] else "FAIL"
        detail = check.get("Detail", "")
        first = str(detail).splitlines()[0] if detail else ""
        lines.append(f"- [{mark}] {check['Name']} ({check['Domain']}) {first}")
    lines.extend(["", "== Disclaimer ==", DISCLAIMER, ""])
    path_txt.write_text("\n".join(lines), encoding="utf-8")


def fail_summary(root: Path, checks: list[dict]) -> None:
    failed = [c for c in checks if not c["Passed"]]
    log = logs_dir(root) / "fail.log"
    lines = ["certify: failed checks", ""]
    for check in failed:
        lines.append(f"- {check['Name']}: {check.get('Detail', '')}")
    lines.append("")
    write_log(log, "\n".join(lines))
    print(log.read_text(encoding="utf-8"), end="", file=sys.stderr)


def finish(root: Path, doc: dict, checks: list[dict], pre_snapshot: bool) -> int:
    cdir = cert_dir(root)
    if pre_snapshot:
        pre_json = cdir / "last_certification.pre.json"
        pre_txt = cdir / "last_certification.pre.txt"
        write_pair(pre_json, pre_txt, doc)
        shutil.copyfile(pre_json, cdir / "last_certification.json")
        shutil.copyfile(pre_txt, cdir / "last_certification.txt")
    else:
        write_pair(cdir / "last_certification.json", cdir / "last_certification.txt", doc)
    if not doc["OverallPass"]:
        fail_summary(root, checks)
        return 1
    print(f"certify: {doc['Phase']} OverallPass=true")
    return 0


def phase_pre(root: Path) -> int:
    logs = logs_dir(root)
    if logs.exists():
        shutil.rmtree(logs)
    logs.mkdir(parents=True, exist_ok=True)

    env = cargo_env(root)
    checks: list[dict] = []

    fmt_missing = missing_cargo_component(
        env, "rustfmt (cargo fmt)", ["cargo", "fmt", "--version"]
    )
    if fmt_missing:
        checks.append(
            skip_missing("cargo-fmt", "CodeValidation", fmt_missing, logs / "cargo-fmt.log")
        )
    else:
        checks.append(
            run_logged(
                "cargo-fmt",
                "CodeValidation",
                ["cargo", "fmt", "--check"],
                root,
                logs / "cargo-fmt.log",
                env,
            )
        )

    clippy_missing = missing_cargo_component(
        env, "clippy", ["cargo", "clippy", "--version"]
    )
    if clippy_missing:
        checks.append(
            skip_missing(
                "cargo-clippy",
                "CodeValidation",
                clippy_missing,
                logs / "cargo-clippy.log",
            )
        )
    else:
        checks.append(
            run_logged(
                "cargo-clippy",
                "CodeValidation",
                CLIPPY,
                root,
                logs / "cargo-clippy.log",
                env,
            )
        )

    audit_missing = missing_cargo_component(
        env, "cargo-audit", ["cargo", "audit", "--version"]
    )
    if audit_missing:
        checks.append(
            skip_missing(
                "cargo-audit", "Security", audit_missing, logs / "cargo-audit.log"
            )
        )
    else:
        checks.append(run_cargo_audit(root, logs / "cargo-audit.log", env))

    pylint_cmd = [
        sys.executable,
        "-m",
        "pylint",
        "--rcfile=.pylintrc",
        "src/nautilus/git_manager_nautilus.py",
    ]
    pylint_missing = missing_python_module("pylint", env)
    if pylint_missing:
        checks.append(
            skip_missing(
                "pylint",
                "CodeValidation",
                pylint_missing,
                logs / "pylint.log",
                language="Python",
            )
        )
    else:
        checks.append(
            run_logged(
                "pylint",
                "CodeValidation",
                pylint_cmd,
                root,
                logs / "pylint.log",
                env,
                language="Python",
            )
        )

    bandit_cmd = [
        sys.executable,
        "-m",
        "bandit",
        "-r",
        "src/nautilus",
    ]
    bandit_missing = missing_python_module("bandit", env)
    if bandit_missing:
        checks.append(
            skip_missing(
                "bandit",
                "Security",
                bandit_missing,
                logs / "bandit.log",
                language="Python",
            )
        )
    else:
        checks.append(
            run_logged(
                "bandit",
                "Security",
                bandit_cmd,
                root,
                logs / "bandit.log",
                env,
                language="Python",
            )
        )

    doc = build_doc(root, "pre", checks, env)
    return finish(root, doc, checks, pre_snapshot=True)


def run_readelf(
    tool: str, binary: Path, log_path: Path, *flags: str
) -> tuple[list[str], int, str, bool]:
    cmd = [tool, *flags, str(binary)]
    try:
        proc = subprocess.run(
            cmd,
            text=True,
            encoding="utf-8",
            errors="replace",
            capture_output=True,
            check=False,
        )
    except FileNotFoundError:
        write_log(log_path, f"missing tool: {tool}\n$ {' '.join(cmd)}\n")
        return cmd, 0, f"missing tool: {tool}", False
    output = (proc.stdout or "") + (proc.stderr or "")
    write_log(log_path, f"$ {' '.join(cmd)}\n{output}")
    return cmd, int((proc.returncode == 0)), output, proc.returncode == 0


def program_headers(tool: str, binary: Path, log_path: Path) -> tuple[str, bool]:
    """Prefer wide program headers (`-W -l`), then `-l`."""
    for flags in (("-W", "-l"), ("-l",)):
        _cmd, _ok_unused, output, ok = run_readelf(tool, binary, log_path, *flags)
        if ok or "GNU_RELRO" in output:
            return output, True
        if "unrecognized" in output.lower() or "invalid option" in output.lower():
            continue
        return output, ok
    return "", False


def has_elf_type_dyn(text: str) -> bool:
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped.lower().startswith("type:"):
            continue
        rest = stripped.split(":", 1)[1]
        tokens = re.split(r"\s+", rest.strip())
        return any(token == "DYN" or token.startswith("DYN") for token in tokens)
    return False


def markers_present(data: bytes) -> list[str]:
    """Marker names that occur as raw bytes in ``data``, in inventory order."""
    return [name for name in STRIP_MARKERS if name.encode("ascii") in data]


def strip_check(root: Path, binary: Path, log_path: Path) -> dict:
    """Fail when the release binary contains a listed strip marker.

    Reads the file as bytes. Does not call ``strings``, ``readelf``, or ``nm``.
    """
    start = time.monotonic()
    print("certify: strip-check...", flush=True)
    display = display_path(root, binary)
    if not binary.is_file():
        detail = f"missing binary: {display}"
        write_log(log_path, f"{detail}\n")
        duration_ms = int((time.monotonic() - start) * 1000)
        return make_check(
            "strip-check",
            "Hardening",
            False,
            detail,
            duration_ms,
            language="Python",
        )
    data = binary.read_bytes()
    found = markers_present(data)
    if found:
        detail = "found " + ", ".join(found)
    else:
        detail = f"no test markers in {display}"
    listed = ", ".join(STRIP_MARKERS)
    write_log(
        log_path,
        f"binary: {display}\nbytes: {len(data)}\nmarkers: {listed}\n{detail}\n",
    )
    duration_ms = int((time.monotonic() - start) * 1000)
    return make_check(
        "strip-check",
        "Hardening",
        not found,
        detail,
        duration_ms,
        language="Python",
    )


def has_bind_now(text: str) -> bool:
    if "BIND_NOW" in text:
        return True
    for line in text.splitlines():
        upper = line.upper()
        if "FLAGS" in upper and re.search(r"\bNOW\b", upper):
            return True
    return False


def phase_post(root: Path, binary_arg: str) -> int:
    logs = logs_dir(root)
    logs.mkdir(parents=True, exist_ok=True)
    env = tool_env()
    checks: list[dict] = []

    pre_path = cert_dir(root) / "last_certification.pre.json"
    if pre_path.is_file():
        try:
            pre_doc = json.loads(pre_path.read_text(encoding="utf-8"))
            for item in pre_doc.get("Checks") or []:
                if isinstance(item, dict) and item.get("Name"):
                    checks.append(normalize_check(item))
        except (json.JSONDecodeError, OSError):
            pass

    binary = Path(binary_arg)
    if not binary.is_absolute():
        binary = root / binary
    binary_display = display_path(root, binary)
    readelf_bin = find_readelf(env)

    if not binary.is_file():
        detail = f"missing binary: {binary_display}"
        for name in ELF_CHECKS:
            checks.append(
                skip_missing(name, "Hardening", detail, logs / f"{name}.log")
            )
    elif readelf_bin is None:
        detail = "missing tool: readelf (or eu-readelf)"
        for name in ELF_CHECKS:
            checks.append(
                skip_missing(name, "Hardening", detail, logs / f"{name}.log")
            )
    else:
        print("certify: elf-gnu-relro...", flush=True)
        start = time.monotonic()
        phdr, phdr_ok = program_headers(
            readelf_bin, binary, logs / "elf-gnu-relro.log"
        )
        relro = phdr_ok and "GNU_RELRO" in phdr
        checks.append(
            make_check(
                "elf-gnu-relro",
                "Hardening",
                relro,
                "GNU_RELRO present" if relro else "GNU_RELRO not found in program headers",
                int((time.monotonic() - start) * 1000),
            )
        )

        print("certify: elf-bind-now...", flush=True)
        start = time.monotonic()
        _cmd, _flag, dyn, dyn_ok = run_readelf(
            readelf_bin, binary, logs / "elf-bind-now.log", "-d"
        )
        bind = dyn_ok and has_bind_now(dyn)
        checks.append(
            make_check(
                "elf-bind-now",
                "Hardening",
                bind,
                "BIND_NOW present" if bind else "BIND_NOW not found in dynamic section",
                int((time.monotonic() - start) * 1000),
            )
        )

        print("certify: elf-pie...", flush=True)
        start = time.monotonic()
        _cmd, _flag, hdr, hdr_ok = run_readelf(
            readelf_bin, binary, logs / "elf-pie.log", "-h"
        )
        pie = hdr_ok and has_elf_type_dyn(hdr)
        checks.append(
            make_check(
                "elf-pie",
                "Hardening",
                pie,
                "ELF Type DYN (PIE)" if pie else "ELF Type is not DYN",
                int((time.monotonic() - start) * 1000),
            )
        )

    checks.append(strip_check(root, binary, logs / "strip-check.log"))

    doc = build_doc(root, "post", checks, env, readelf_bin)
    return finish(root, doc, checks, pre_snapshot=False)


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    phase = parser.add_mutually_exclusive_group(required=True)
    phase.add_argument(
        "--pre",
        action="store_true",
        help="Domain B then Domain A; write last_certification.pre.* and copy to last_certification.*",
    )
    phase.add_argument(
        "--post",
        action="store_true",
        help="Post-compile ELF hardening and strip-check on --binary; write canonical last_certification.*",
    )
    parser.add_argument(
        "--binary",
        default=default_binary(os_name=os.name),
        help=(
            "Binary to inspect for --post "
            "(default: build/git-mgr.exe on Windows, otherwise build/git-mgr)"
        ),
    )
    args = parser.parse_args()
    root = repo_root()
    os.environ["PATH"] = tool_env()["PATH"]
    if args.pre:
        return phase_pre(root)
    return phase_post(root, args.binary)


if __name__ == "__main__":
    sys.exit(main())
