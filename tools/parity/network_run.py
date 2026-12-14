"""Strict Rust/native comparison for the NET-001 packet codec corpus.

Probe protocol (frozen by NET-001-C01, implemented by NET-001-A01):
  input  : tests/fixtures/network/input.tsv on stdin.
  output : exactly tests/fixtures/network/native.tsv -- the header plus the
           codec, stream and reject/truncated rows in native order.
Comparison is exact ordered byte equality of the whole TSV; there is no
tolerance or normalization. The pinned client JAR is hashed before and after
the run, and the frozen fixtures are re-validated against their provenance and
audit. Without crates/beta-protocol/examples/network_probe.rs the status is
honestly not_implemented and --strict is non-zero, never pass.
"""
from __future__ import annotations

from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.oracle import network_codec_corpus

ROOT = network_codec_corpus.ROOT
FIXTURE = Path("tests/fixtures/network")
PROBE = Path("crates/beta-protocol/examples/network_probe.rs")
JAR_SHA = network_codec_corpus.JAR_SHA
SCENARIO = "NET-001-C02"
COMPARISON_POLICY = "exact ordered bytes of native.tsv rows; no tolerance or normalization"
ARTIFACTS = Path("artifacts/parity/network")
SOURCES = (
    Path("Cargo.toml"),
    Path("Cargo.lock"),
    Path("config/local.toml"),
    Path("crates/beta-protocol/Cargo.toml"),
    Path("crates/beta-protocol/src/lib.rs"),
    Path("crates/beta-protocol/src/packet.rs"),
    Path("crates/beta-protocol/src/registry.rs"),
    Path("crates/beta-protocol/src/codec.rs"),
    Path("crates/beta-protocol/src/connection.rs"),
    Path("crates/beta-protocol/examples/network_probe.rs"),
    Path("crates/beta-protocol/tests/connection_loop.rs"),
    Path("tools/oracle/network_codec_corpus.py"),
    Path("tools/oracle/src/NetworkCodecOracle.java"),
    Path("tools/parity/run.py"),
    Path("tools/parity/network_run.py"),
    Path("tools/parity/network_review.py"),
    Path("tests/fixtures/network/input.tsv"),
    Path("tests/fixtures/network/native.tsv"),
    Path("tests/fixtures/network/registry.tsv"),
    Path("tests/fixtures/network/provenance.json"),
    Path("tests/fixtures/network/audit.json"),
)


class NetworkRunError(ValueError):
    pass


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def source_snapshot(root: Path = ROOT) -> dict[str, str | None]:
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in SOURCES}


def configured_jar(root: Path = ROOT) -> Path:
    config = root / "config/local.toml"
    if not config.is_file():
        raise NetworkRunError("client JAR not configured (config/local.toml)")
    value = tomllib.loads(config.read_text()).get("paths", {}).get("client_jar")
    if not value:
        raise NetworkRunError("paths.client_jar is not configured")
    path = root / value
    if not path.is_file():
        raise NetworkRunError("configured client JAR is absent: " + str(value))
    return path.resolve()


def jar_reference(root: Path = ROOT) -> dict:
    """Hash the configured original client JAR and bind it to the pinned SHA."""
    jar = configured_jar(root)
    digest = sha256(jar.read_bytes())
    if digest != JAR_SHA:
        raise NetworkRunError(
            f"configured client JAR SHA-256 mismatch: {digest}; expected {JAR_SHA}")
    return {"path": str(jar), "sha256": digest}


def fixture_reference(root: Path = ROOT) -> dict:
    """Validate the frozen C01 fixture and bind it to the bytes under `root`."""
    reference = network_codec_corpus.fixture_check()
    fixture = root / FIXTURE
    raw = {name: (fixture / name).read_bytes() for name in
           ("input.tsv", "native.tsv", "registry.tsv", "provenance.json", "audit.json")}
    pinned = {"input.tsv": reference["input_sha256"],
              "native.tsv": reference["native_sha256"],
              "registry.tsv": reference["registry_sha256"],
              "provenance.json": reference["provenance_sha256"],
              "audit.json": reference["audit_sha256"]}
    for name, digest in pinned.items():
        if sha256(raw[name]) != digest:
            raise NetworkRunError(f"{name} differs from the pinned NET-001-C01 capture")
    audit = json.loads(raw["audit.json"])
    if audit.get("native_sha256") != reference["native_sha256"] \
            or audit.get("input_sha256") != reference["input_sha256"] \
            or audit.get("jar_sha256") != JAR_SHA:
        raise NetworkRunError("audit.json does not bind the pinned native/input bytes and JAR")
    reference["fixture_sha256"] = {name: sha256(data) for name, data in raw.items()}
    reference["input_bytes"] = raw["input.tsv"]
    reference["native_bytes"] = raw["native.tsv"]
    return reference


def expected_probe_bytes(reference: dict) -> bytes:
    """The complete native TSV the Rust probe must reproduce exactly."""
    network_codec_corpus.parse_native(reference["native_bytes"], reference["input_cases"])
    return reference["native_bytes"]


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
        return "available", "Rust network_probe source is present"
    return "not_implemented", "Rust network_probe source is absent; a strict comparison cannot be performed"


def exit_code(reports, strict: bool) -> int:
    statuses = [report["status"] for report in reports]
    if any(status in {"fail", "error"} for status in statuses):
        return 1
    if strict and any(status != "pass" for status in statuses):
        return 1
    return 0


def run_network(root: Path = ROOT, timeout: float = 120) -> tuple[dict, Path]:
    root = root.resolve()
    parent = root / ARTIFACTS
    parent.mkdir(parents=True, exist_ok=True)
    run_dir = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    report_path = run_dir / "report.json"
    started = time.monotonic()
    before = source_snapshot(root)
    report = {
        "schema_version": 1,
        "suite": "network",
        "scenario_id": SCENARIO,
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "error",
        "reason": "comparison not completed",
        "scope": "21 in-scope Beta 1.7.3 packets over the frozen native codec corpus "
                 "(codec, stream, reject, truncated); no sockets, encryption, server JAR "
                 "or full multiplayer",
        "reference_side": "Original Beta 1.7.3 client packet classes via the pinned "
                          "NET-001-C01 native capture",
        "reference_version": "Minecraft Beta 1.7.3 client, pinned JAR",
        "reference_jar_sha256": None,
        "fixture_dir": str(FIXTURE),
        "fixture_input_sha256": None,
        "fixture_native_sha256": None,
        "fixture_registry_sha256": None,
        "fixture_provenance_sha256": None,
        "fixture_audit_sha256": None,
        "input_sha256": None,
        "reference_output_sha256": None,
        "case_count": 0,
        "case_kinds": {},
        "registry_rows": 0,
        "registry_directions": {},
        "comparison_policy": COMPARISON_POLICY,
        "probe": str(PROBE),
        "probe_present": (root / PROBE).is_file(),
        "probe_binary_sha256": None,
        "rust_revision": None,
        "rust_dirty": None,
        "executions": 0,
        "rust_output_sha256": None,
        "rust_repeat_output_sha256": None,
        "mismatch_count": None,
        "first_mismatch": None,
        "build_duration_ms": None,
        "execution_durations_ms": [],
        "duration_ms": None,
        "platform": platform.platform(),
        "source_hashes": before,
        "source_hashes_after": None,
        "log_paths": {
            "report": "report.json",
            "input": "input.tsv",
            "expected": "expected.tsv",
        },
    }
    jar_hash = None
    try:
        reference = fixture_reference(root)
        input_bytes = reference["input_bytes"]
        expected = expected_probe_bytes(reference)
        (run_dir / "input.tsv").write_bytes(input_bytes)
        (run_dir / "expected.tsv").write_bytes(expected)
        report.update(
            fixture_input_sha256=reference["fixture_sha256"]["input.tsv"],
            fixture_native_sha256=reference["fixture_sha256"]["native.tsv"],
            fixture_registry_sha256=reference["fixture_sha256"]["registry.tsv"],
            fixture_provenance_sha256=reference["fixture_sha256"]["provenance.json"],
            fixture_audit_sha256=reference["fixture_sha256"]["audit.json"],
            input_sha256=sha256(input_bytes),
            reference_output_sha256=sha256(expected),
            case_count=reference["counts"]["input_cases"],
            case_kinds={kind: reference["counts"][kind]
                        for kind in ("codec", "stream", "reject", "truncated")},
            registry_rows=reference["counts"]["registry_rows"],
            registry_directions={kind: reference["counts"][kind]
                                 for kind in ("clientbound_only", "serverbound_only",
                                              "bidirectional")},
        )
        jar = jar_reference(root)
        jar_hash = jar["sha256"]
        report["reference_jar_sha256"] = jar_hash
        if not report["probe_present"]:
            report.update(
                status="not_implemented",
                reason="Rust network_probe source is absent; native fixture audited but "
                       "no comparison performed")
            return report, report_path

        logs = run_dir / "logs"
        logs.mkdir()
        revision = subprocess.run(["git", "rev-parse", "HEAD"], cwd=root,
                                  capture_output=True, timeout=timeout)
        if revision.returncode:
            raise NetworkRunError("cannot identify the Rust revision")
        report["rust_revision"] = revision.stdout.decode().strip()
        dirty = subprocess.run(["git", "status", "--porcelain"], cwd=root,
                               capture_output=True, timeout=timeout)
        report["rust_dirty"] = bool(dirty.stdout)

        build_started = time.monotonic()
        build = subprocess.run(
            ["cargo", "build", "--quiet", "--locked", "--offline", "-p", "beta-protocol",
             "--example", "network_probe"],
            cwd=root, capture_output=True, timeout=timeout)
        report["build_duration_ms"] = round((time.monotonic() - build_started) * 1000, 3)
        (logs / "build.stdout").write_bytes(build.stdout)
        (logs / "build.stderr").write_bytes(build.stderr)
        report["log_paths"]["build_stdout"] = "logs/build.stdout"
        report["log_paths"]["build_stderr"] = "logs/build.stderr"
        if build.returncode or build.stderr:
            raise NetworkRunError(
                "probe build failed: " + build.stderr.decode(errors="replace")[-2000:])
        binary = root / "target/debug/examples/network_probe"
        if not binary.is_file():
            raise NetworkRunError("probe binary missing after successful build")
        report["probe_binary_sha256"] = sha256(binary.read_bytes())
        retained = logs / "network_probe"
        shutil.copyfile(binary, retained)
        retained.chmod(0o700)
        report["log_paths"]["probe_binary"] = "logs/network_probe"

        outputs = []
        for repeat in ("first", "second"):
            execution_started = time.monotonic()
            completed = subprocess.run([str(binary)], cwd=root, input=input_bytes,
                                       capture_output=True, timeout=timeout)
            report["execution_durations_ms"].append(
                round((time.monotonic() - execution_started) * 1000, 3))
            (logs / (repeat + ".stdout")).write_bytes(completed.stdout)
            (logs / (repeat + ".stderr")).write_bytes(completed.stderr)
            report["log_paths"][repeat + "_stdout"] = "logs/" + repeat + ".stdout"
            report["log_paths"][repeat + "_stderr"] = "logs/" + repeat + ".stderr"
            report["executions"] += 1
            outputs.append(completed.stdout)
            if completed.returncode or completed.stderr:
                raise NetworkRunError(repeat + " probe execution failed/noisy")
        report["rust_output_sha256"] = sha256(outputs[0])
        report["rust_repeat_output_sha256"] = sha256(outputs[1])
        if outputs[0] != outputs[1]:
            raise NetworkRunError("two Rust probe executions differ")
        comparison = compare(expected, outputs[0])
        report.update(comparison)
        if comparison["mismatch_count"] == 0:
            report.update(status="pass",
                          reason="the Rust probe reproduces every native row byte-for-byte")
        else:
            report.update(status="fail",
                          reason="blocked: Rust probe output differs from the pinned "
                                 "native rows; the fixture was not weakened")
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        report.update(status="error", reason=str(error))
    finally:
        try:
            after = source_snapshot(root)
            report["source_hashes_after"] = after
            if after != before:
                report.update(status="error",
                              reason="sources or pinned fixtures changed during comparison")
            if jar_hash is not None and sha256(configured_jar(root).read_bytes()) != jar_hash:
                report.update(status="error",
                              reason="original client JAR changed during comparison")
        except (OSError, ValueError) as error:
            report.update(status="error",
                          reason="cannot verify sources after comparison: " + str(error))
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        report_path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n",
                               encoding="utf-8")
    return report, report_path


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--strict", action="store_true",
                        help="any status other than pass is a failure")
    parser.add_argument("--timeout", type=float, default=120)
    args = parser.parse_args()
    if not 0 < args.timeout < float("inf"):
        parser.error("--timeout must be finite and positive")
    report, path = run_network(timeout=args.timeout)
    print(f"{report['status']}: {report['reason']}\nreport: {path}")
    code = exit_code([report], args.strict)
    if code:
        print("FAIL: " + ("strict requires the network parity run to pass" if args.strict
                          else "the network parity run failed or errored"))
    elif report["status"] == "pass":
        print("PASS: the Rust probe reproduces the native network rows exactly")
    raise SystemExit(code)
