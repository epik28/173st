"""Strict runner for the NET-002 server-side probe (C02).

Probe contract, frozen by NET-002-C01 and implemented by NET-002-A01
(`crates/beta-protocol/examples/server_probe.rs`):

- ``server_probe loopback`` prints exactly ``tests/fixtures/network_server/loopback.tsv``:
  the fixed serverbound sequence, the dispatch order without the no-op ``lz``
  and the ``hg`` wrong-side disconnect.
- ``server_probe chunk`` prints exactly ``tests/fixtures/network_server/chunk_apply.tsv``:
  payload SHA-256 and pinned readbacks for the full column, the offset section
  and the no-``se`` control.

Every document is executed twice and compared byte-for-byte against the pinned
C01 fixture; there is no tolerance or normalization. The configured original
client JAR is hashed and its guard classes are bound to the committed
provenance, and the provenance/audit are re-validated before a run can pass.
A missing probe is honestly ``not_implemented`` and ``--strict`` is nonzero;
``error`` is never a pass either.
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

try:
    from run import ROOT, artifacts_root, exit_code, run_process, sha256
except ImportError:  # imported as tools.parity.network_server_run
    from tools.parity.run import ROOT, artifacts_root, exit_code, run_process, sha256

sys.path.insert(0, str(ROOT / "tools/oracle"))
import network_server_corpus as nsc  # noqa: E402

FIXTURE_DIR = Path("tests/fixtures/network_server")
FIXTURE_FILES = ("dispatch.tsv", "loopback.tsv", "chunk_apply.tsv",
                 "provenance.json", "audit.json")
DOCUMENTS = {"loopback": "loopback.tsv", "chunk": "chunk_apply.tsv"}
PROBE = Path("crates/beta-protocol/examples/server_probe.rs")
EXAMPLE = "server_probe"
SCENARIO = "NET-002-C02"
ARTIFACTS = Path("artifacts/parity/network-server")
COMPARISON_POLICY = ("exact ordered bytes of each native TSV document; no tolerance "
                     "or normalization")
SOURCES = (
    Path("Cargo.toml"),
    Path("Cargo.lock"),
    Path("rust-toolchain.toml"),
    Path("config/local.toml"),
    Path("crates/beta-protocol/Cargo.toml"),
    Path("crates/beta-protocol/src/lib.rs"),
    Path("crates/beta-protocol/src/server.rs"),
    Path("crates/beta-protocol/src/connection.rs"),
    Path("crates/beta-protocol/src/codec.rs"),
    Path("crates/beta-protocol/src/packet.rs"),
    Path("crates/beta-protocol/src/registry.rs"),
    Path("crates/beta-protocol/examples/server_probe.rs"),
    Path("crates/beta-protocol/tests/server_loop.rs"),
    Path("tools/oracle/network_server_corpus.py"),
    Path("tools/oracle/src/NetworkServerOracle.java"),
    Path("tools/parity/run.py"),
    Path("tools/parity/verify_report.py"),
    Path("tools/parity/network_server_run.py"),
    Path("tools/parity/network_server_review.py"),
    Path("tests/fixtures/network_server/dispatch.tsv"),
    Path("tests/fixtures/network_server/loopback.tsv"),
    Path("tests/fixtures/network_server/chunk_apply.tsv"),
    Path("tests/fixtures/network_server/provenance.json"),
    Path("tests/fixtures/network_server/audit.json"),
)


class NetworkServerRunError(ValueError):
    """Raised when the native identity, fixture or probe cannot be trusted."""


def source_snapshot(root: Path = ROOT) -> dict[str, str | None]:
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in SOURCES}


def configured_jar() -> Path:
    """Configured pinned client JAR (env override or config/local.toml)."""
    try:
        return nsc.configured_jar()
    except (OSError, ValueError) as error:
        raise NetworkServerRunError("client JAR not configured: " + str(error)) from error


def jar_reference(root: Path = ROOT) -> dict:
    """Hash the configured JAR and bind every guard class to the provenance."""
    jar = configured_jar()
    digest = sha256(jar.read_bytes())
    if digest != nsc.JAR_SHA:
        raise NetworkServerRunError(
            f"configured client JAR SHA-256 mismatch: {digest}; expected {nsc.JAR_SHA}")
    classes = nsc.class_hashes_from_jar(jar)
    provenance = json.loads((root / FIXTURE_DIR / "provenance.json").read_text(encoding="utf-8"))
    if classes != provenance.get("class_sha256"):
        raise NetworkServerRunError("JAR guard class hashes differ from the committed provenance")
    return {"path": str(jar), "sha256": digest, "class_sha256": classes}


def fixture_reference(root: Path = ROOT) -> dict:
    """Re-validate the frozen C01 corpus and bind it to the bytes under ``root``."""
    checked = nsc.fixture_check()
    fixture = root / FIXTURE_DIR
    raw = {name: (fixture / name).read_bytes() for name in FIXTURE_FILES}
    pinned = {"dispatch.tsv": checked["dispatch_sha256"],
              "loopback.tsv": checked["loopback_sha256"],
              "chunk_apply.tsv": checked["chunk_apply_sha256"],
              "provenance.json": checked["provenance_sha256"],
              "audit.json": checked["audit_sha256"]}
    for name, digest in pinned.items():
        if sha256(raw[name]) != digest:
            raise NetworkServerRunError(f"{name} differs from the pinned NET-002-C01 capture")
    audit = json.loads(raw["audit.json"])
    if audit.get("jar_sha256") != nsc.JAR_SHA:
        raise NetworkServerRunError("audit.json does not bind the pinned client JAR")
    return {"counts": checked["counts"], "sha256": pinned,
            "documents": {mode: raw[name] for mode, name in DOCUMENTS.items()}}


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
    """Pure probe-availability classification (no execution)."""
    if (root / PROBE).is_file():
        return "available", "Rust server_probe source is present"
    return "not_implemented", "Rust server_probe source is absent; a strict comparison cannot be performed"


def _document_report(name: str) -> dict:
    return {
        "fixture": DOCUMENTS[name],
        "fixture_sha256": None,
        "executions": 0,
        "durations_ms": [],
        "output_sha256": None,
        "repeat_output_sha256": None,
        "mismatch_count": None,
        "first_mismatch": None,
        "log_paths": {},
    }


def _relative_artifact(directory: Path, value: str) -> str:
    try:
        return str(Path(value).resolve().relative_to(Path(directory).resolve()))
    except (OSError, ValueError):
        return value


def _rebase_paths(report: dict, directory: Path) -> None:
    """Store artifact paths relative to the report so a copied tree stays valid."""
    for process in report.get("processes", {}).values():
        for key in ("stdout", "stderr"):
            process[key] = _relative_artifact(directory, process[key])
    for key, value in list(report.get("log_paths", {}).items()):
        if isinstance(value, str):
            report["log_paths"][key] = _relative_artifact(directory, value)
        elif isinstance(value, dict):
            report["log_paths"][key] = {name: _relative_artifact(directory, item)
                                        for name, item in value.items()}
    for entry in report.get("documents", {}).values():
        for logs in entry.get("log_paths", {}).values():
            for key in ("stdout", "stderr"):
                logs[key] = _relative_artifact(directory, logs[key])


def run_network_server(root: Path = ROOT, timeout: float = 120) -> tuple[dict, Path]:
    root = Path(root).resolve()
    parent = artifacts_root(root) / "parity/network-server"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    path = directory / "report.json"
    started = time.monotonic()
    before = source_snapshot(root)
    report = {
        "schema_version": 1,
        "suite": "network-server",
        "scenario_id": SCENARIO,
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "error",
        "reason": "comparison not completed",
        "scope": "server side of the Beta 1.7.3 protocol: serverbound dispatch order, "
                 "no-op lz, wrong-side disconnect, se/ef join order and chunk payload "
                 "application; no full multiplayer, entities, world simulation or "
                 "server JAR",
        "reference_side": "Pinned Beta 1.7.3 client server-side classes "
                          "(ki/ti/pf/nb/mm/uv/fd/lm) captured by the accepted NET-002-C01 oracle",
        "reference_version": "Minecraft Beta 1.7.3 client, pinned JAR",
        "reference_jar_sha256": None,
        "reference_class_sha256": {},
        "fixture_dir": str(FIXTURE_DIR),
        "fixture_sha256": {},
        "counts": {},
        "comparison_policy": COMPARISON_POLICY,
        "probe": str(PROBE),
        "probe_present": (root / PROBE).is_file(),
        "probe_binary_sha256": None,
        "rust_revision": None,
        "rust_dirty": None,
        "build_duration_ms": None,
        "documents": {name: _document_report(name) for name in DOCUMENTS},
        "document_count": len(DOCUMENTS),
        "mismatch_count": None,
        "first_mismatch": None,
        "execution_durations_ms": [],
        "duration_ms": None,
        "platform": platform.platform(),
        "processes": {},
        "source_hashes": before,
        "source_hashes_after": None,
        "log_paths": {"report": str(path)},
    }
    jar_hash = None
    try:
        jar = jar_reference(root)
        jar_hash = jar["sha256"]
        report.update(reference_jar_sha256=jar_hash,
                      reference_class_sha256=jar["class_sha256"])
        reference = fixture_reference(root)
        report.update(fixture_sha256=reference["sha256"], counts=reference["counts"])
        for name in DOCUMENTS:
            report["documents"][name]["fixture_sha256"] = reference["sha256"][DOCUMENTS[name]]

        if not report["probe_present"]:
            report.update(
                status="not_implemented",
                reason="Rust server_probe source is absent; native fixture audited but no "
                       "comparison performed")
            return report, path

        revision = subprocess.run(["git", "rev-parse", "HEAD"], cwd=root,
                                  capture_output=True, timeout=timeout)
        if revision.returncode:
            raise NetworkServerRunError("cannot identify the Rust revision")
        report["rust_revision"] = revision.stdout.decode().strip()
        dirty = subprocess.run(["git", "status", "--porcelain"], cwd=root,
                               capture_output=True, timeout=timeout)
        report["rust_dirty"] = bool(dirty.stdout)

        build_started = time.monotonic()
        build = run_process(
            ["cargo", "build", "--quiet", "--locked", "--offline", "-p", "beta-protocol",
             "--example", EXAMPLE],
            cwd=root, directory=directory, label="build", timeout=timeout)
        report["build_duration_ms"] = round((time.monotonic() - build_started) * 1000, 3)
        report["processes"]["build"] = build
        report["log_paths"]["build_stdout"] = build["stdout"]
        report["log_paths"]["build_stderr"] = build["stderr"]
        if build["error"] or build["returncode"] != 0:
            raise NetworkServerRunError(
                "probe build failed: "
                + (build["error"] or Path(build["stderr"]).read_text(errors="replace")[-2000:]))
        binary = root / "target/debug/examples" / EXAMPLE
        if not binary.is_file():
            raise NetworkServerRunError("probe binary missing after successful build")
        report["probe_binary_sha256"] = sha256(binary.read_bytes())
        retained = directory / EXAMPLE
        shutil.copy2(binary, retained)
        report["log_paths"]["probe_binary"] = str(retained)

        documents_matched = True
        for name in DOCUMENTS:
            entry = report["documents"][name]
            outputs = []
            for repeat in ("first", "second"):
                label = f"{name}-{repeat}"
                process = run_process([str(retained), name], cwd=root, directory=directory,
                                      label=label, timeout=timeout)
                report["processes"][label] = process
                entry["log_paths"][repeat] = {"stdout": process["stdout"],
                                              "stderr": process["stderr"]}
                entry["executions"] += 1
                entry["durations_ms"].append(process["duration_ms"])
                report["execution_durations_ms"].append(process["duration_ms"])
                if process["error"] or process["returncode"] != 0:
                    raise NetworkServerRunError(
                        f"{label}: {process['error'] or 'exit ' + str(process['returncode'])}")
                outputs.append(Path(process["stdout"]).read_bytes())
            entry["output_sha256"] = sha256(outputs[0])
            entry["repeat_output_sha256"] = sha256(outputs[1])
            if outputs[0] != outputs[1]:
                raise NetworkServerRunError(f"two {name} probe executions differ")
            comparison = compare(reference["documents"][name], outputs[0])
            entry.update(comparison)
            documents_matched = documents_matched and comparison["mismatch_count"] == 0

        mismatches = sum(report["documents"][name]["mismatch_count"] for name in DOCUMENTS)
        first = next((report["documents"][name]["first_mismatch"] for name in DOCUMENTS
                      if report["documents"][name]["first_mismatch"] is not None), None)
        report.update(mismatch_count=mismatches, first_mismatch=first)
        if documents_matched:
            report.update(status="pass",
                          reason="server_probe reproduces loopback.tsv and chunk_apply.tsv "
                                 "byte-for-byte")
        else:
            report.update(status="fail",
                          reason="server_probe differs from the pinned native documents; "
                                 "the fixture was not weakened")
    except (NetworkServerRunError, OSError, ValueError, KeyError, TypeError,
            subprocess.SubprocessError, json.JSONDecodeError, tomllib.TOMLDecodeError) as error:
        report.update(status="error", reason=str(error)[:2000])
    finally:
        try:
            after = source_snapshot(root)
            report["source_hashes_after"] = after
            if after != before:
                report.update(status="error",
                              reason="tracked sources or fixtures changed during comparison")
            if jar_hash is not None and sha256(configured_jar().read_bytes()) != jar_hash:
                report.update(status="error", reason="original client JAR changed during comparison")
        except (OSError, ValueError) as error:
            report.update(status="error",
                          reason="cannot verify sources after comparison: " + str(error))
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        _rebase_paths(report, directory)
        path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n",
                        encoding="utf-8")
    return report, path


def main(argv=None):
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--strict", action="store_true",
                        help="any status other than pass is a failure")
    parser.add_argument("--timeout", type=float, default=120)
    parser.add_argument("--protocol", action="store_true",
                        help="verify the retained report and run mutation guards")
    args = parser.parse_args(argv)
    if not 0 < args.timeout < float("inf"):
        parser.error("--timeout must be finite and positive")
    report, path = run_network_server(timeout=args.timeout)
    print(f"{report['status']}: {report['reason']}\nreport: {path}")
    code = exit_code(report["status"], args.strict)
    if args.protocol:
        from network_server_review import protocol
        protocol(path)
    return code


if __name__ == "__main__":
    raise SystemExit(main())
