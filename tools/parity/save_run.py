#!/usr/bin/env python3
"""Strict SAVE-001 save/reload parity runner.

The original Beta 1.7.3 save handler writes a disposable copy and reloads it;
the Rust probe (when present) writes an independent copy. Comparison is
canonical: exact Level NBT hash, canonical level.dat/player projections and
logical region slots -- never compressed bytes or timestamps.
"""
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib

try:
    import run as parity
except ImportError:
    from tools.parity import run as parity

try:
    from tools.oracle import save_corpus
except ImportError:
    sys.path.insert(0, str(parity.ROOT / "tools/oracle"))
    import save_corpus

ROOT = parity.ROOT
PROBE = Path("crates/beta-viewer/examples/save_probe.rs")
LIVE = Path("tests/fixtures/save/live.tsv")
NATIVE = Path("tests/fixtures/save/native.tsv")
AUDIT = Path("tests/fixtures/save/audit.json")
PROVENANCE = Path("tests/fixtures/save/provenance.md")
ORACLE = Path("tools/oracle/src/SaveOracle.java")
VERIFY = Path("tools/oracle/src/SaveVerify.java")
CORPUS = Path("tools/oracle/save_corpus.py")


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def source_snapshot(root):
    paths = {LIVE, NATIVE, AUDIT, PROVENANCE, ORACLE, VERIFY, CORPUS,
             Path("tools/parity/run.py"), Path("tools/parity/save_run.py"),
             Path("tools/parity/save_review.py"), Path("tools/parity/verify_report.py"),
             Path("config/local.toml"), Path("Cargo.toml"), Path("Cargo.lock"),
             Path("rust-toolchain.toml"), PROBE}
    paths.update(path.relative_to(root) for path in (root / "tests/fixtures/save").glob("*"))
    paths.update(path.relative_to(root) for path in (root / "tools/parity").glob("*.py"))
    paths.update(path.relative_to(root) for path in (root / "tools/oracle").glob("*.py"))
    paths.update(path.relative_to(root) for path in (root / "tools/oracle/src").glob("*.java"))
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in sorted(paths)}


def _record(root, directory, report, label, command, timeout, input_data=None):
    stdout_path, stderr_path = directory / f"{label}.stdout", directory / f"{label}.stderr"
    started = time.monotonic()
    result = {"command": [str(part) for part in command], "cwd": str(root),
              "stdout": str(stdout_path), "stderr": str(stderr_path),
              "returncode": None, "timeout": False, "error": None}
    try:
        completed = subprocess.run(command, cwd=root, input=input_data,
                                   capture_output=True, timeout=timeout, check=False)
        stdout, stderr = completed.stdout, completed.stderr
        result["returncode"] = completed.returncode
    except subprocess.TimeoutExpired as error:
        stdout, stderr = error.stdout or b"", error.stderr or b""
        result["timeout"] = True
        result["error"] = f"timeout after {timeout}s"
    except OSError as error:
        stdout, stderr = b"", str(error).encode()
        result["error"] = str(error)
    stdout_path.write_bytes(stdout)
    stderr_path.write_bytes(stderr)
    result["stdout_sha256"] = sha256(stdout)
    result["stderr_sha256"] = sha256(stderr)
    result["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
    report["processes"][label] = result
    if result["error"] or result["returncode"] != 0:
        raise parity.RunError(f"{label}: {result['error'] or 'exit ' + str(result['returncode'])}")
    return stdout


def compare_canonical(reference, actual):
    """Exact row comparison; the Java side's reload_rust column is side-specific."""
    left = [line.split("\t") for line in reference.decode("utf-8").splitlines()]
    right = [line.split("\t") for line in actual.decode("utf-8").splitlines()]
    count, first = 0, None
    for index in range(max(len(left), len(right))):
        expected = left[index] if index < len(left) else None
        observed = right[index] if index < len(right) else None
        bad = expected is None or observed is None or len(expected) != len(save_corpus.CANON_FIELDS) \
            or len(observed) != len(save_corpus.CANON_FIELDS)
        if not bad:
            # reload_rust is produced only by the Rust side; the Java row must say "-".
            if expected[-1] != "-" or observed[-1] != "ok":
                bad = True
            bad = bad or expected[:-1] != observed[:-1]
        if bad:
            count += 1
            if first is None:
                first = {"record": index,
                         "reference": None if expected is None else "\t".join(expected),
                         "rust": None if observed is None else "\t".join(observed)}
    return {"mismatch_count": count, "first_mismatch": first}


def _probe_rows(stdout, cases, work_root, retained):
    rows = save_corpus.parse_oracle_rows(stdout, cases, work_root, retained)
    return rows


def _cross_verify(root, directory, report, jar, classes, pristine, cases, rows, corpus_bytes, timeout):
    """Native read of each Rust-written first save, then a second bounded save."""
    results = {}
    for case in cases:
        row = next(row for row in rows if row["case_id"] == case["id"])
        verify_root = directory / f"verify-{case['id']}"
        world = verify_root / "world"
        (world / "region").mkdir(parents=True)
        for name in save_corpus.INPUT_FILES:
            (world / name).write_bytes((pristine / name).read_bytes())
        (world / "level.dat").write_bytes(Path(row["first_level"]).read_bytes())
        (world / "region/r.0.0.mcr").write_bytes(Path(row["first_region"]).read_bytes())
        (world / ".save-verify-copy").write_text(save_corpus.VERIFY_MARKER)
        audit = verify_root / "audit.json"
        stdout = _record(root, directory, report, f"save-verify-{case['id']}",
                         ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
                          str(classes) + os.pathsep + str(jar), "SaveVerify", str(jar),
                          str(world), str(root / LIVE), case["id"], str(audit)],
                         timeout, corpus_bytes)
        if stdout.decode("utf-8").strip() != f"{case['id']}\tok":
            raise parity.RunError(f"SaveVerify did not accept the Rust-written copy: {case['id']}")
        results[case["id"]] = json.loads(audit.read_text())
    return results


def run_save(root=ROOT, timeout=180):
    root = Path(root)
    started = time.monotonic()
    parent = save_corpus.artifacts_root(root) / "parity/save"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    report_path = directory / "report.json"
    report = {
        "schema_version": 1, "suite": "save",
        "scenario_id": "SAVE-001-bounded-session-save-and-reload",
        "repository_root": str(root.resolve()),
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "error", "reason": "comparison not completed",
        "scope": "one target chunk + one player in one existing region; no entities, tile entities, DIM-1 or production overwrite",
        "reference_side": "Pinned Beta 1.7.3 mx/fm/ld/to/qj/gs save and reload paths on a disposable world copy",
        "reference_version": None, "reference_jar_path": None, "reference_jar_sha256": None,
        "reference_class_sha256": {}, "native_audit": {},
        "rust_revision": None, "rust_dirty": None, "rust_binary_sha256": None,
        "probe_source_sha256": None, "adapter_sha256": sha256((root / ORACLE).read_bytes()),
        "source_hashes": {}, "source_hashes_after": {},
        "source_manifest": {}, "source_manifest_after": {},
        "pristine_hashes": {}, "pristine_hashes_after": {},
        "input_sha256": sha256((root / LIVE).read_bytes()),
        "fixture_origin": f"repository {LIVE}; native C01 pin in {NATIVE}",
        "seed": "not_applicable: no RNG",
        "event_schedule": "corpus row order; fresh disposable world copy per case; first bounded save, native reload, second bounded edit+save, native reload",
        "comparison_policy": "exact canonical rows: exact Level NBT SHA-256, canonical typed level.dat/player projection, logical region slots; compressed bytes and timestamps excluded",
        "case_count": 0, "mismatch_count": None, "first_mismatch": None,
        "duration_ms": None, "reference_output_sha256": None, "rust_output_sha256": None,
        "expected_fixture_sha256": sha256((root / NATIVE).read_bytes()) if (root / NATIVE).is_file() else None,
        "canonical_rows": [], "rust_canonical_rows": [], "cross_verify": {},
        "log_paths": {"report": str(report_path)},
        "platform": platform.platform(), "runtime_versions": {}, "toolchain": {},
        "processes": {},
    }
    initial = None
    try:
        # Static pins first: wrong JAR/class/fixture/source hash is an error, never a pass.
        audit_pin, native_bytes = save_corpus.verify_only(root)
        report["reference_class_sha256"] = audit_pin["class_sha256"]
        report["source_manifest"] = audit_pin["source_manifest"]
        jar = save_corpus.pinned_jar(root / save_corpus.configuration(root)["client_jar"])
        report["reference_jar_path"] = str(jar)
        report["reference_jar_sha256"] = save_corpus.JAR_SHA
        for tool, command in (("java", ["java", "-version"]), ("javac", ["javac", "-version"]),
                              ("rustc", ["rustc", "--version"]), ("cargo", ["cargo", "--version"])):
            _record(root, directory, report, f"version-{tool}", command, min(timeout, 30))
            process = report["processes"][f"version-{tool}"]
            report["runtime_versions"][tool] = (
                Path(process["stdout"]).read_bytes() + Path(process["stderr"]).read_bytes()
            ).decode("utf-8", "replace").strip()
        report["reference_version"] = report["runtime_versions"]["java"]
        report["toolchain"] = {key: report["runtime_versions"][key] for key in ("rustc", "cargo")}
        initial = source_snapshot(root)
        report["source_hashes"] = initial

        # One real native run, compared byte-for-byte with the committed C01 pin.
        native = save_corpus.capture(root, directory / "native", timeout=timeout)
        native_rows = save_corpus.rows_text(native["canonical"])
        report["reference_output_sha256"] = sha256(native_rows)
        report["canonical_rows"] = native["canonical"]
        report["case_count"] = len(native["canonical"])
        report["native_audit"] = {
            "jar_sha256": native["audit"]["jar_sha256"],
            "class_sha256": native["class_sha256"],
            "code_sources": native["code_sources"],
            "bootstrap_stdout_length": native["audit"]["bootstrap_stdout_length"],
            "pristine_hashes": native["pristine_hashes"],
            "source_manifest": native["source_manifest"],
            "cases": {case_id: {key: detail["audit"].get(key) for key in
                                ("reload_native", "region_before", "region_after_first", "region_after_second",
                                 "written_last_played", "written_size_on_disk", "first_chunk_allocation_delta",
                                 "chunk_level_nbt_sha256", "native_dropped_player_fields", "second_edit")}
                      for case_id, detail in native["details"].items()},
        }
        report["pristine_hashes"] = native["pristine_hashes"]
        report["native_run_dir"] = native["directory"]
        report["native_first_saves"] = {
            row["case_id"]: {"level": row["first_level"], "region": row["first_region"],
                             "chunk": row["chunk_nbt"]} for row in native["rows"]}
        if native_rows != native_bytes:
            raise parity.RunError("native canonical rows differ from committed C01 fixture")
        if not (root / PROBE).is_file():
            report.update(status="not_implemented",
                          reason="Rust save_probe source is absent; native C01 oracle executed and matched its pin")
        else:
            report["rust_revision"] = _record(root, directory, report, "git-revision",
                                              ["git", "rev-parse", "HEAD"], min(timeout, 30)).decode().strip()
            dirty = _record(root, directory, report, "git-dirty", ["git", "status", "--porcelain"], min(timeout, 30))
            report["rust_dirty"] = bool(dirty.strip())
            report["probe_source_sha256"] = sha256((root / PROBE).read_bytes())
            build = _record(root, directory, report, "rust-build",
                            ["cargo", "build", "--locked", "--offline", "-p", "beta-viewer",
                             "--example", "save_probe", "--message-format=json-render-diagnostics"],
                            timeout)
            binaries = [Path(message["executable"]) for line in build.splitlines()
                        if (message := json.loads(line)).get("reason") == "compiler-artifact"
                        and message.get("target", {}).get("name") == "save_probe"
                        and message.get("executable")]
            if len(binaries) != 1:
                raise parity.RunError("cargo did not identify exactly one save_probe executable")
            binary = directory / "save_probe"
            shutil.copy2(binaries[0], binary)
            report["rust_binary_sha256"] = sha256(binary.read_bytes())
            report["log_paths"]["rust_binary"] = str(binary)

            rust_dir = directory / "rust"
            rust_dir.mkdir()
            pristine, copy_evidence = save_corpus.make_pristine(root, rust_dir / "input-pristine", "rust")
            report["pristine_hashes"]["rust"] = copy_evidence["hashes"]
            work_root = rust_dir / "work"
            work_root.mkdir()
            cases = save_corpus.parse_corpus((root / LIVE).read_bytes())
            save_corpus.make_case_copies(pristine, work_root, "rust", cases)
            retained = rust_dir / "retained"
            retained.mkdir()
            now_ms = max(row["last_played"] for row in native["rows"])
            corpus_bytes = (root / LIVE).read_bytes()
            rust_stdout = _record(root, directory, report, "rust-run",
                                  [str(binary), "--pristine", str(pristine), "--work-root", str(work_root),
                                   "--retained", str(retained), "--now-ms", str(now_ms)],
                                  timeout, corpus_bytes)
            rust_rows = _probe_rows(rust_stdout, cases, work_root, retained)
            start_ms, end_ms = int(time.time() * 1000) - 1000, int(time.time() * 1000) + 1000
            rust_canonical = []
            for case, row in zip(cases, rust_rows):
                values, _ = save_corpus.canonical_row(
                    root, case, row, {"source_last_played": native["details"][case["id"]]["audit"]["source_last_played"]},
                    start_ms, end_ms, "rust", expected_now_ms=now_ms if case["player"] else None)
                rust_canonical.append(values)
            report["cross_verify"] = _cross_verify(root, directory, report, jar,
                                                  directory / "native/classes", pristine, cases,
                                                  rust_rows, corpus_bytes, timeout)
            for values in rust_canonical:
                if values[0] in report["cross_verify"]:
                    values[8] = "ok"
            rust_bytes = save_corpus.rows_text(rust_canonical)
            report["rust_canonical_rows"] = rust_canonical
            report["rust_output_sha256"] = sha256(rust_bytes)
            comparison = compare_canonical(native_rows, rust_bytes)
            report.update(comparison)
            report.update(status="pass" if comparison["mismatch_count"] == 0 else "fail",
                          reason="all canonical save rows match" if comparison["mismatch_count"] == 0
                          else "canonical save row mismatch")
            if save_corpus.input_copy_hashes(pristine) != copy_evidence["hashes"]:
                raise parity.RunError("Rust pristine input copy changed during the run")
    except (parity.RunError, save_corpus.SaveError, OSError, ValueError, KeyError, TypeError,
            json.JSONDecodeError, subprocess.SubprocessError, RuntimeError) as error:
        report.update(status="error", reason=str(error))
    finally:
        try:
            _, manifest_after = save_corpus.source_manifest(root)
            report["source_manifest_after"] = manifest_after
            if report["source_manifest"] and manifest_after != report["source_manifest"]:
                raise ValueError("source world manifest changed during the save parity run")
            if initial is not None:
                after = source_snapshot(root)
                report["source_hashes_after"] = after
                if after != initial:
                    report.update(status="error", reason="tracked inputs/sources changed during the save parity run")
        except (OSError, ValueError, save_corpus.SaveError) as error:
            report.update(status="error", reason=f"source verification failed: {error}")
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    return report, report_path


def main(argv=None):
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--timeout", type=float, default=180)
    parser.add_argument("--protocol", action="store_true", help="verify the retained report after execution")
    args = parser.parse_args(argv)
    if not 0 < args.timeout < float("inf"):
        parser.error("--timeout must be finite and positive")
    report, path = run_save(timeout=args.timeout)
    print(f"{report['status']}: {report['reason']}\nreport: {path}")
    if args.protocol:
        try:
            from save_review import verify_save
        except ImportError:
            from tools.parity.save_review import verify_save
        verify_save(path, report)
        print("saved save report protocol: PASS")
    return parity.exit_code(report["status"], strict=True)


if __name__ == "__main__":
    raise SystemExit(main())
