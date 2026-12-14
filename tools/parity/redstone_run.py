"""Strict Rust/native comparison for the REDSTONE-001 bounded redstone corpora.

Probe protocol (frozen by REDSTONE-001-C01, implemented by A01/A02):
  input  : tests/fixtures/redstone/input.tsv (core) or
           tests/fixtures/redstone_extended/input.tsv (extended) on stdin.
  output : the complete native stream byte-for-byte -- the pinned header and
           setup/methods/bounds provenance, then per case the setup rows, every
           step's act rows and its ordered event/power/state/tiles/queue/
           identities/summary snapshots, #case_end rows and the #totals trailer.
Comparison is exact ordered byte equality of the whole stream; there is no
tolerance or normalization. Without crates/beta-core/examples/redstone_probe.rs
the status is honestly not_implemented and --strict is non-zero, never pass.
"""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.oracle import redstone_corpus

ROOT = redstone_corpus.ROOT
SUITES = {
    "core": Path("tests/fixtures/redstone"),
    "extended": Path("tests/fixtures/redstone_extended"),
}
PROBE = Path("crates/beta-core/examples/redstone_probe.rs")
COMPARISON_POLICY = "exact ordered bytes of the complete native stream; no tolerance or normalization"
SOURCES = (
    Path("Cargo.toml"),
    Path("Cargo.lock"),
    Path("config/local.toml"),
    Path("crates/beta-core/src/lib.rs"),
    Path("crates/beta-core/src/tick_queue.rs"),
    Path("crates/beta-core/src/redstone.rs"),
    Path("crates/beta-core/src/redstone_piston.rs"),
    Path("crates/beta-core/src/redstone_dispenser.rs"),
    PROBE,
    Path("crates/beta-core/tests/redstone_fixture.rs"),
    Path("crates/beta-core/tests/redstone_piston_fixture.rs"),
    Path("crates/beta-core/tests/redstone_dispenser_fixture.rs"),
    Path("tools/oracle/redstone_corpus.py"),
    Path("tools/oracle/src/RedstoneOracle.java"),
    Path("tools/parity/run.py"),
    Path("tools/parity/redstone_run.py"),
    Path("tools/parity/redstone_review.py"),
    Path("tests/fixtures/redstone/input.tsv"),
    Path("tests/fixtures/redstone/native.tsv"),
    Path("tests/fixtures/redstone/audit.json"),
    Path("tests/fixtures/redstone/provenance.md"),
    Path("tests/fixtures/redstone_extended/input.tsv"),
    Path("tests/fixtures/redstone_extended/native.tsv"),
    Path("tests/fixtures/redstone_extended/audit.json"),
    Path("tests/fixtures/redstone_extended/provenance.md"),
)


class RedstoneRunError(ValueError):
    pass


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def source_snapshot(root: Path = ROOT) -> dict[str, str | None]:
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in SOURCES}


def fixture_reference(suite: str, root: Path = ROOT) -> dict:
    """Validate the frozen C01 fixture and bind it to the bytes under `root`."""
    if suite not in SUITES:
        raise RedstoneRunError("unknown redstone suite: " + str(suite))
    reference = redstone_corpus.fixture_check(suite)
    fixture = root / SUITES[suite]
    native = (fixture / "native.tsv").read_bytes()
    inputs = (fixture / "input.tsv").read_bytes()
    audit_bytes = (fixture / "audit.json").read_bytes()
    if sha256(native) != reference["native_sha256"]:
        raise RedstoneRunError(f"{suite}: native.tsv differs from the pinned C01 capture")
    if sha256(inputs) != reference["input_sha256"]:
        raise RedstoneRunError(f"{suite}: input.tsv differs from the pinned C01 setup matrix")
    audit = json.loads(audit_bytes)
    if audit.get("native_sha256") != reference["native_sha256"] \
            or audit.get("input_sha256") != reference["input_sha256"]:
        raise RedstoneRunError(f"{suite}: audit.json does not bind the pinned C01 bytes")
    reference["audit_sha256"] = sha256(audit_bytes)
    return reference


def expected_probe_bytes(suite: str, root: Path = ROOT) -> bytes:
    """The complete native stream the Rust probe must reproduce exactly."""
    raw = (root / SUITES[suite] / "native.tsv").read_bytes()
    redstone_corpus.parse_native(raw, redstone_corpus.SUITES[suite][0])
    return raw


def compare(expected: bytes, actual: bytes) -> dict:
    """Exact ordered byte comparison with the first differing line and offset."""
    if expected == actual:
        return {"mismatch_count": 0, "first_mismatch": None}
    left, right = expected.split(b"\n"), actual.split(b"\n")
    limit = min(len(expected), len(actual))
    offset = next((index for index in range(limit) if expected[index] != actual[index]), limit)
    first = None
    mismatches = 0
    for index in range(max(len(left), len(right))):
        native = left[index] if index < len(left) else None
        rust = right[index] if index < len(right) else None
        if native == rust:
            continue
        mismatches += 1
        if first is None:
            first = {
                "line": index,
                "native": None if native is None else native.decode("ascii", "backslashreplace"),
                "rust": None if rust is None else rust.decode("ascii", "backslashreplace"),
                "byte_offset": offset,
            }
    return {"mismatch_count": mismatches, "first_mismatch": first}


def probe_status(root: Path = ROOT) -> tuple[str, str]:
    """Pure probe-availability classification (no native execution required)."""
    if (root / PROBE).is_file():
        return "available", "Rust redstone_probe source is present"
    return "not_implemented", "Rust redstone_probe source is absent; a strict comparison cannot be performed"


def exit_code(reports, strict: bool) -> int:
    statuses = [report["status"] for report in reports]
    if any(status in {"fail", "error"} for status in statuses):
        return 1
    if strict and any(status != "pass" for status in statuses):
        return 1
    return 0


def run_suite(suite: str, root: Path, run_dir: Path, timeout: float) -> dict:
    reference = fixture_reference(suite, root)
    directory = run_dir / suite
    directory.mkdir(parents=True, exist_ok=True)
    report_path = directory / "report.json"
    input_bytes = (root / SUITES[suite] / "input.tsv").read_bytes()
    expected = expected_probe_bytes(suite, root)
    (directory / "input.tsv").write_bytes(input_bytes)
    (directory / "expected.tsv").write_bytes(expected)
    before = source_snapshot(root)
    report = {
        "schema_version": 1,
        "suite": "redstone",
        "fixture_suite": suite,
        "scenario_id": "REDSTONE-001-C02",
        "scope": "bounded native redstone circuits (wire, torch, repeater, piston, dispenser, "
                 "plates, buttons, levers, doors) on synthetic in-memory chunks and the accepted "
                 "scheduled-tick queue; no viewer or full-world integration",
        "reference_side": "Original Beta 1.7.3 client redstone block classes and scheduled-tick queue",
        "reference_jar_sha256": redstone_corpus.JAR_SHA,
        "fixture_dir": str(SUITES[suite]),
        "probe": str(PROBE),
        "probe_present": (root / PROBE).is_file(),
        "fixture_native_sha256": reference["native_sha256"],
        "fixture_input_sha256": reference["input_sha256"],
        "fixture_audit_sha256": reference["audit_sha256"],
        "native_sha256": reference["native_sha256"],
        "native_input_sha256": reference["input_sha256"],
        "input_fixture_sha256": sha256(input_bytes),
        "case_count": reference["case_count"],
        "step_count": reference["step_count"],
        "event_count": reference["event_count"],
        "case_names": [case["name"] for case in reference["cases"]],
        "event_counts_by_kind": reference["counts_by_kind"],
        "comparison_policy": COMPARISON_POLICY,
        "source_hashes": before,
        "source_hashes_after": None,
        "status": "error",
        "reason": "comparison not completed",
        "rust_revision": None,
        "rust_dirty": None,
        "rust_binary_sha256": None,
        "reference_output_sha256": sha256(expected),
        "rust_output_sha256": None,
        "rust_repeat_output_sha256": None,
        "mismatch_count": None,
        "first_mismatch": None,
        "executions": 0,
        "duration_ms": None,
        "log_paths": {
            "report": "report.json",
            "input": "input.tsv",
            "expected": "expected.tsv",
        },
    }
    started = time.monotonic()
    try:
        if not report["probe_present"]:
            report.update(status="not_implemented",
                          reason="Rust redstone_probe source is absent; native fixture audited but no comparison performed")
            return report

        logs = directory / "logs"
        logs.mkdir()
        revision = subprocess.run(["git", "rev-parse", "HEAD"], cwd=root,
                                  capture_output=True, timeout=timeout)
        if revision.returncode:
            raise RedstoneRunError("cannot identify the Rust revision")
        report["rust_revision"] = revision.stdout.decode().strip()
        dirty = subprocess.run(["git", "status", "--porcelain"], cwd=root,
                               capture_output=True, timeout=timeout)
        report["rust_dirty"] = bool(dirty.stdout)
        build = subprocess.run(
            ["cargo", "build", "--quiet", "--locked", "--offline", "-p", "beta-core",
             "--example", "redstone_probe"],
            cwd=root, capture_output=True, timeout=timeout)
        (logs / "build.stdout").write_bytes(build.stdout)
        (logs / "build.stderr").write_bytes(build.stderr)
        if build.returncode or build.stderr:
            raise RedstoneRunError("probe build failed: " + build.stderr.decode(errors="replace")[-2000:])
        binary = root / "target/debug/examples/redstone_probe"
        if not binary.is_file():
            raise RedstoneRunError("probe binary missing after successful build")
        report["rust_binary_sha256"] = sha256(binary.read_bytes())
        retained = logs / "redstone_probe"
        shutil.copyfile(binary, retained)
        retained.chmod(0o700)
        report["log_paths"]["probe_binary"] = "logs/redstone_probe"
        outputs = []
        for repeat in ("first", "second"):
            completed = subprocess.run([str(binary)], cwd=root, input=input_bytes,
                                       capture_output=True, timeout=timeout)
            (logs / (repeat + ".stdout")).write_bytes(completed.stdout)
            (logs / (repeat + ".stderr")).write_bytes(completed.stderr)
            report["log_paths"][repeat + "_stdout"] = "logs/" + repeat + ".stdout"
            report["log_paths"][repeat + "_stderr"] = "logs/" + repeat + ".stderr"
            report["executions"] += 1
            outputs.append(completed.stdout)
            if completed.returncode or completed.stderr:
                raise RedstoneRunError(repeat + " probe execution failed/noisy")
        report["rust_output_sha256"] = sha256(outputs[0])
        report["rust_repeat_output_sha256"] = sha256(outputs[1])
        if outputs[0] != outputs[1]:
            raise RedstoneRunError("two Rust probe executions differ")
        comparison = compare(expected, outputs[0])
        if comparison["mismatch_count"] == 0:
            report.update(status="pass", reason="the Rust probe reproduces the complete native stream exactly",
                          mismatch_count=0, first_mismatch=None)
        else:
            report.update(status="fail", reason="Rust probe output differs from the frozen native stream",
                          mismatch_count=comparison["mismatch_count"],
                          first_mismatch=comparison["first_mismatch"])
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        report.update(status="error", reason=str(error))
    finally:
        try:
            after = source_snapshot(root)
            report["source_hashes_after"] = after
            if after != before:
                report.update(status="error", reason="sources or pinned fixtures changed during comparison")
        except OSError as error:
            report.update(status="error", reason="cannot verify sources after comparison: " + str(error))
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        report_path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return report


def run_redstone(root: Path = ROOT, suites=("core", "extended"),
                 timeout: float = 120) -> tuple[dict[str, dict], Path]:
    root = root.resolve()
    selected = tuple(suites)
    if not selected or len(set(selected)) != len(selected) or set(selected) - set(SUITES):
        raise RedstoneRunError("invalid redstone suite selection")
    parent = root / "artifacts/parity/redstone"
    parent.mkdir(parents=True, exist_ok=True)
    run_dir = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    reports = {suite: run_suite(suite, root, run_dir, timeout) for suite in selected}
    summary = {
        "schema_version": 1,
        "suite": "redstone",
        "scenario_id": "REDSTONE-001-C02",
        "comparison_policy": COMPARISON_POLICY,
        "suites": {suite: {"status": report["status"],
                           "reason": report["reason"],
                           "report": f"{suite}/report.json",
                           "duration_ms": report["duration_ms"]}
                   for suite, report in reports.items()},
    }
    (run_dir / "run.json").write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n",
                                      encoding="utf-8")
    return reports, run_dir


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--suite", choices=("core", "extended", "all"), default="all")
    parser.add_argument("--strict", action="store_true",
                        help="any status other than pass is a failure")
    parser.add_argument("--timeout", type=float, default=120)
    args = parser.parse_args()
    selected = ("core", "extended") if args.suite == "all" else (args.suite,)
    reports, run_dir = run_redstone(suites=selected, timeout=args.timeout)
    for suite, report in reports.items():
        print(f"{suite}: {report['status']}: {report['reason']}")
        print(f"report: {run_dir / suite / 'report.json'}")
    code = exit_code(reports.values(), args.strict)
    if code:
        print("FAIL: " + ("strict requires every redstone suite to pass"
                          if args.strict else "a redstone suite failed or errored"))
    elif all(report["status"] == "pass" for report in reports.values()):
        print(f"PASS: all {len(reports)} redstone suites reproduce the native stream exactly")
    else:
        print(f"OK: no failures in {len(reports)} redstone suites (non-strict; see statuses above)")
    raise SystemExit(code)
