"""Strict Rust/native comparison for the bounded Beta 1.7.3 random-tick corpus.

Probe protocol (frozen for the future Rust implementation):
  input  : tests/fixtures/ticks_random/input.tsv on stdin.
  output : for every case, exactly the native rows from `selection` through
           `state`, in native order, without headers or setup echo.
Comparison is exact ordered byte equality; there is no tolerance or normalization.
Without crates/beta-core/examples/ticks_random_probe.rs the status is honestly
not_implemented and a strict group run is non-zero, never `pass`.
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

from tools.oracle import ticks_random_corpus

ROOT = ticks_random_corpus.ROOT
PROBE = Path("crates/beta-core/examples/ticks_random_probe.rs")
SOURCES = (
    Path("crates/beta-core/src/lib.rs"),
    Path("crates/beta-core/src/random_tick.rs"),
    Path("crates/beta-core/src/random_block_runtime.rs"),
    Path("crates/beta-core/src/java_random.rs"),
    PROBE,
    Path("crates/beta-core/tests/ticks_random_fixture.rs"),
    Path("tools/parity/ticks_random_run.py"),
    Path("tools/parity/ticks_random_review.py"),
    Path("tools/parity/run.py"),
    Path("Cargo.toml"),
    Path("Cargo.lock"),
    Path("config/local.toml"),
    Path("tools/oracle/ticks_random_corpus.py"),
    Path("tools/oracle/src/TicksRandomOracle.java"),
    Path("tests/fixtures/ticks_random/native.tsv"),
    Path("tests/fixtures/ticks_random/input.tsv"),
    Path("tests/fixtures/ticks_random/audit.json"),
)


class TicksRandomRunError(ValueError):
    pass


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def source_snapshot(root: Path) -> dict[str, str | None]:
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in SOURCES}


def expected_probe_bytes(reference: dict) -> bytes:
    """The native-only record stream the Rust probe must reproduce exactly."""
    raw = (ROOT / "tests/fixtures/ticks_random/native.tsv").read_bytes()
    ticks_random_corpus.parse_native(raw)
    kept = [line for line in raw.decode("ascii").splitlines()
            if line.startswith(("selection\t", "draw\t", "callback\t", "edit\t",
                                "query\t", "spawn\t", "state\t"))]
    return ("\n".join(kept) + "\n").encode("ascii")


def probe_status(root: Path = ROOT) -> tuple[str, str]:
    """Pure probe-availability classification (no native execution required)."""
    if (root / PROBE).is_file():
        return "available", "Rust ticks_random_probe source is present"
    return "not_implemented", "Rust ticks_random_probe source is absent; a strict comparison cannot be performed"


def run_ticks_random(root: Path = ROOT, timeout: int = 120) -> tuple[dict, Path]:
    root = root.resolve()
    reference = ticks_random_corpus.fixture_check()
    before = source_snapshot(root)
    parent = root / "artifacts/parity/ticks-random"
    parent.mkdir(parents=True, exist_ok=True)
    run_dir = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    report_path = run_dir / "report.json"
    input_bytes = (root / "tests/fixtures/ticks_random/input.tsv").read_bytes()
    report = {
        "schema_version": 1,
        "suite": "ticks-random",
        "scenario_id": "TICKS-001-C01-R",
        "scope": "bounded native fd.n() random block ticks on one active synthetic chunk; no Rust engine integration",
        "reference_side": "Original Beta 1.7.3 client fd.n()",
        "reference_jar_sha256": ticks_random_corpus.JAR_SHA,
        "native_fixture_sha256": reference["native_sha256"],
        "native_input_sha256": reference["input_sha256"],
        "input_fixture_sha256": sha256(input_bytes),
        "case_count": reference["case_count"],
        "selection_count": reference["selection_count"],
        "draw_count": reference["draw_count"],
        "callback_count": reference["callback_count"],
        "comparison_policy": "exact ordered bytes; no tolerance or normalization",
        "source_hashes": before,
        "source_hashes_after": None,
        "probe_present": (root / PROBE).is_file(),
        "status": "error",
        "reason": "comparison not completed",
        "rust_revision": None,
        "rust_dirty": None,
        "rust_binary_sha256": None,
        "reference_output_sha256": None,
        "rust_output_sha256": None,
        "rust_repeat_output_sha256": None,
        "mismatch_count": None,
        "first_mismatch": None,
        "executions": 0,
        "duration_ms": None,
        "log_paths": {"report": str(report_path), "input": str(run_dir / "input.tsv")},
    }
    started = time.monotonic()
    try:
        (run_dir / "input.tsv").write_bytes(input_bytes)
        expected = expected_probe_bytes(reference)
        report["reference_output_sha256"] = sha256(expected)
        if not report["probe_present"]:
            report.update(status="not_implemented",
                          reason="Rust ticks_random_probe source is absent; native fixture audited but no comparison performed")
            return report, report_path

        logs = run_dir / "logs"
        logs.mkdir()
        revision = subprocess.run(["git", "rev-parse", "HEAD"], cwd=root,
                                  capture_output=True, timeout=timeout)
        if revision.returncode:
            raise TicksRandomRunError("cannot identify the Rust revision")
        report["rust_revision"] = revision.stdout.decode().strip()
        dirty = subprocess.run(["git", "status", "--porcelain"], cwd=root,
                               capture_output=True, timeout=timeout)
        report["rust_dirty"] = bool(dirty.stdout)
        build = subprocess.run(
            ["cargo", "build", "--quiet", "--locked", "--offline", "-p", "beta-core",
             "--example", "ticks_random_probe"],
            cwd=root, capture_output=True, timeout=timeout)
        (logs / "build.stdout").write_bytes(build.stdout)
        (logs / "build.stderr").write_bytes(build.stderr)
        if build.returncode or build.stderr:
            raise TicksRandomRunError("probe build failed: " + build.stderr.decode(errors="replace")[-2000:])
        binary = root / "target/debug/examples/ticks_random_probe"
        if not binary.is_file():
            raise TicksRandomRunError("probe binary missing after successful build")
        report["rust_binary_sha256"] = sha256(binary.read_bytes())
        retained = logs / "ticks_random_probe"
        shutil.copyfile(binary, retained)
        retained.chmod(0o700)
        report["log_paths"]["probe_binary"] = "logs/ticks_random_probe"
        outputs = []
        for repeat in ("first", "second"):
            completed = subprocess.run([str(binary)], cwd=root, input=input_bytes,
                                       capture_output=True, timeout=timeout)
            (logs / (repeat + ".stdout")).write_bytes(completed.stdout)
            (logs / (repeat + ".stderr")).write_bytes(completed.stderr)
            report["executions"] += 1
            outputs.append(completed.stdout)
            if completed.returncode or completed.stderr:
                raise TicksRandomRunError(repeat + " probe execution failed/noisy")
        report["rust_output_sha256"] = sha256(outputs[0])
        report["rust_repeat_output_sha256"] = sha256(outputs[1])
        if outputs[0] != outputs[1]:
            raise TicksRandomRunError("two Rust probe executions differ")
        if outputs[0] == expected:
            report.update(status="pass", reason="all native random-tick records match the Rust probe exactly",
                          mismatch_count=0)
        else:
            left, right = expected.splitlines(), outputs[0].splitlines()
            index = next((i for i in range(max(len(left), len(right)))
                          if (left[i] if i < len(left) else None)
                          != (right[i] if i < len(right) else None)), 0)
            report.update(status="fail", reason="Rust probe output differs from the frozen native records",
                          mismatch_count=sum(1 for i in range(max(len(left), len(right)))
                                             if (left[i] if i < len(left) else None)
                                             != (right[i] if i < len(right) else None)),
                          first_mismatch={"record": index,
                                          "native": left[index] if index < len(left) else None,
                                          "rust": right[index] if index < len(right) else None})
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
    if report["status"] in {"fail", "error"}:
        raise TicksRandomRunError(report["reason"] + "; inspect " + str(report_path))
    return report, report_path


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--timeout", type=float, default=120)
    args = parser.parse_args()
    report, path = run_ticks_random(timeout=args.timeout)
    print("%s: %s\nreport: %s" % (report["status"], report["reason"], path))
    raise SystemExit(int(report["status"] != "pass"))
