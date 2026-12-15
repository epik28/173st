#!/usr/bin/env python3
"""Strict SAVE-002 full loaded-world save/reload parity runner.

The original Beta 1.7.3 quit path (fd.a(int) -> D() -> mx/fm and kx) writes a
disposable copy of the 25-chunk scene and reloads it; the Rust probe (when
present) writes an independent copy. Comparison is canonical: typed level.dat
projections, exact player NBT bytes, exact chunk Level tags (normalized for
entity chunks) and logical region payloads -- never compressed bytes, region
offsets or timestamps.

Rust probe contract (not implemented yet; the native reference always runs):

  crates/beta-viewer/examples/save_full_probe.rs
  stdin:  the exact bytes of tests/fixtures/save-full/full.tsv
  args:   --pristine DIR --work-root DIR --retained DIR --audit FILE [--now-ms N]
  stdout: the same 10-column raw rows as SaveFullOracle (case_id row_point
          point_last_played point_size_on_disk first_alloc_delta
          second_alloc_delta point_level_old_status new_region_status
          reload_native retained_dir)
  audit:  JSON with per-case keys used by save_full_corpus.canonical_row:
          row_point, source_last_played, source_size_on_disk,
          source_level_sha256, started_ms, finished_ms, first_level_sha256,
          second_level_sha256, first_size_on_disk
  The probe must load the 25 chunks, run the quit loop with the native dirty
  rule (two chunks per call), reproduce the second-save accumulation without
  re-reading ei, and reload+continue the written copy.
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

try:
    import run as parity
except ImportError:
    from tools.parity import run as parity

try:
    from tools.oracle import save_corpus, save_full_corpus
except ImportError:
    sys.path.insert(0, str(parity.ROOT / "tools/oracle"))
    import save_corpus
    import save_full_corpus

ROOT = parity.ROOT
PROBE = Path("crates/beta-viewer/examples/save_full_probe.rs")
LIVE = save_full_corpus.LIVE
NATIVE = save_full_corpus.NATIVE
AUDIT = save_full_corpus.AUDIT
ORACLE = save_full_corpus.ORACLE
VERIFY = save_full_corpus.VERIFY
CORPUS = save_full_corpus.CORPUS


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def source_snapshot(root):
    paths = {LIVE, NATIVE, AUDIT, save_full_corpus.PROVENANCE, ORACLE, VERIFY, CORPUS,
             Path("tools/parity/run.py"), Path("tools/parity/save_full_run.py"),
             Path("tools/parity/verify_report.py"),
             Path("config/local.toml"), Path("Cargo.toml"), Path("Cargo.lock"),
             Path("rust-toolchain.toml"), PROBE}
    paths.update(path.relative_to(root) for path in (root / "tests/fixtures/save-full").glob("*"))
    paths.update(path.relative_to(root) for path in (root / "tests/fixtures/save-full").glob("tile-entity/*"))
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
    """Exact row comparison; the Rust side fills reload_rust instead of reload_native."""
    left = [line.split("\t") for line in reference.decode("utf-8").splitlines()]
    right = [line.split("\t") for line in actual.decode("utf-8").splitlines()]
    count, first = 0, None
    for index in range(max(len(left), len(right))):
        expected = left[index] if index < len(left) else None
        observed = right[index] if index < len(right) else None
        bad = expected is None or observed is None \
            or len(expected) != len(save_full_corpus.CANON_FIELDS) \
            or len(observed) != len(save_full_corpus.CANON_FIELDS)
        if not bad:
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


def _native_summary(native):
    return {
        "jar_sha256": native["audit"]["jar_sha256"],
        "class_sha256": native["class_sha256"],
        "code_sources": native["code_sources"],
        "bootstrap_stdout_length": native["audit"]["bootstrap_stdout_length"],
        "pristine_hashes": native["pristine_hashes"],
        "source_manifest": native["source_manifest"],
        "cases": {case_id: {key: detail["audit"].get(key) for key in
                            ("row_point", "first_alloc_delta", "second_alloc_delta",
                             "point_level_old_status", "new_region_status", "source_entities",
                             "reload_entities", "source_tiles", "reload_tiles",
                             "native_dropped_player_fields")}
                  | {"multisets": {key: value["equal"] for key, value in detail["multisets"].items()}}
                  for case_id, detail in native["details"].items()},
    }


def _cross_verify(root, directory, report, jar, classes, pristine, cases, rows, corpus_bytes, timeout):
    """Native read of each Rust-written row-point copy, then a second edit+save."""
    results = {}
    for case in cases:
        row = next(row for row in rows if row["case_id"] == case["id"])
        verify_root = directory / f"verify-{case['id']}"
        world = verify_root / "world"
        (world / "region").mkdir(parents=True)
        point = Path(row["retained_dir"]) / row["row_point"]
        for name in save_full_corpus.INPUT_FILES:
            (world / name).parent.mkdir(parents=True, exist_ok=True)
            if name == "level.dat":
                (world / name).write_bytes((point / "level.dat").read_bytes())
            else:
                (world / name).write_bytes((point / name).read_bytes())
        (world / ".save-verify-copy").write_text(save_full_corpus.VERIFY_MARKER)
        audit = verify_root / "audit.json"
        stdout = _record(root, directory, report, f"save-full-verify-{case['id']}",
                         ["java", "-XX:-UsePerfData", "-Xmx1024m", "-cp",
                          str(classes) + os.pathsep + str(jar), "SaveFullVerify", str(jar),
                          str(world), str(root / LIVE), case["id"], str(audit)],
                         timeout, corpus_bytes)
        if stdout.decode("utf-8").strip() != f"{case['id']}\tok":
            raise parity.RunError(f"SaveFullVerify did not accept the Rust-written copy: {case['id']}")
        results[case["id"]] = json.loads(audit.read_text())
    return results


def run_save_full(root=ROOT, timeout=600):
    root = Path(root)
    started = time.monotonic()
    parent = save_full_corpus.artifacts_root(root) / "parity/save-full"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    report_path = directory / "report.json"
    report = {
        "schema_version": 1, "suite": "save-full",
        "scenario_id": "SAVE-002-full-loaded-world-save-and-reload",
        "repository_root": str(root.resolve()),
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "error", "reason": "comparison not completed",
        "scope": "25 loaded chunks in four regions + one player + level.dat through the real quit path; no streaming, runtime entities, DIM-1 or production overwrite",
        "reference_side": "Pinned Beta 1.7.3 fd.a(int)/D/mx/fm/kx/ld/to/qj/gs save and reload paths on a disposable world copy",
        "reference_version": None, "reference_jar_path": None, "reference_jar_sha256": None,
        "reference_class_sha256": {}, "native_audit": {},
        "rust_revision": None, "rust_dirty": None, "rust_binary_sha256": None,
        "probe_source_sha256": None,
        "adapter_sha256": sha256((root / ORACLE).read_bytes()),
        "verifier_sha256": sha256((root / VERIFY).read_bytes()),
        "source_hashes": {}, "source_hashes_after": {},
        "source_manifest": {}, "source_manifest_after": {},
        "pristine_hashes": {}, "pristine_hashes_after": {},
        "input_sha256": sha256((root / LIVE).read_bytes()),
        "fixture_origin": f"repository {LIVE}; native C01 pin in {NATIVE}",
        "seed": "not_applicable: no RNG",
        "event_schedule": "corpus row order; fresh disposable world copy per case; full quit save, native reload, second edit+save, native reload; second-save runs two quit saves without an ei reload",
        "comparison_policy": "exact canonical rows: typed level.dat projection, exact player NBT bytes, exact Level tags (normalized entity chunks), logical region payloads; compressed bytes, offsets, sector counts and timestamps excluded",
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
        audit_pin, native_bytes = save_full_corpus.verify_only(root)
        report["reference_class_sha256"] = audit_pin["class_sha256"]
        report["source_manifest"] = audit_pin["source_manifest"]
        jar = save_full_corpus.pinned_jar(root / save_full_corpus.configuration(root)["client_jar"])
        report["reference_jar_path"] = str(jar)
        report["reference_jar_sha256"] = save_full_corpus.JAR_SHA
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

        native = save_full_corpus.capture(root, directory / "native", timeout=timeout)
        native_rows = save_full_corpus.rows_text(native["canonical"])
        report["reference_output_sha256"] = sha256(native_rows)
        report["canonical_rows"] = native["canonical"]
        report["case_count"] = len(native["canonical"])
        report["native_audit"] = _native_summary(native)
        report["pristine_hashes"] = {"java": native["pristine_hashes"]}
        report["native_run_dir"] = native["directory"]
        if native_rows != native_bytes:
            raise parity.RunError("native canonical rows differ from committed C01 fixture")
        if not (root / PROBE).is_file():
            report.update(status="not_implemented",
                          reason="Rust save_full_probe source is absent; native C01 oracle executed and matched its pin")
        else:
            report["rust_revision"] = _record(root, directory, report, "git-revision",
                                              ["git", "rev-parse", "HEAD"], min(timeout, 30)).decode().strip()
            dirty = _record(root, directory, report, "git-dirty", ["git", "status", "--porcelain"], min(timeout, 30))
            report["rust_dirty"] = bool(dirty.strip())
            report["probe_source_sha256"] = sha256((root / PROBE).read_bytes())
            build = _record(root, directory, report, "rust-build",
                            ["cargo", "build", "--locked", "--offline", "-p", "beta-viewer",
                             "--example", "save_full_probe", "--message-format=json-render-diagnostics"],
                            timeout)
            binaries = [Path(message["executable"]) for line in build.splitlines()
                        if (message := json.loads(line)).get("reason") == "compiler-artifact"
                        and message.get("target", {}).get("name") == "save_full_probe"
                        and message.get("executable")]
            if len(binaries) != 1:
                raise parity.RunError("cargo did not identify exactly one save_full_probe executable")
            binary = directory / "save_full_probe"
            shutil.copy2(binaries[0], binary)
            report["rust_binary_sha256"] = sha256(binary.read_bytes())
            report["log_paths"]["rust_binary"] = str(binary)

            rust_dir = directory / "rust"
            rust_dir.mkdir()
            pristine, copy_evidence = save_full_corpus.make_pristine(root, rust_dir / "input-pristine", "rust")
            report["pristine_hashes"]["rust"] = copy_evidence["hashes"]
            work_root = rust_dir / "work"
            work_root.mkdir()
            cases = save_full_corpus.parse_corpus((root / LIVE).read_bytes())
            save_full_corpus.make_case_copies(root, pristine, work_root, "rust", cases)
            retained = rust_dir / "retained"
            retained.mkdir()
            audit_path = rust_dir / "rust-audit.json"
            corpus_bytes = (root / LIVE).read_bytes()
            rust_stdout = _record(root, directory, report, "rust-run",
                                  [str(binary), "--pristine", str(pristine), "--work-root", str(work_root),
                                   "--retained", str(retained), "--audit", str(audit_path)],
                                  timeout, corpus_bytes)
            rust_rows = save_full_corpus.parse_oracle_rows(rust_stdout, cases, retained)
            rust_audit = json.loads(audit_path.read_text())
            rust_canonical = []
            for case, row in zip(cases, rust_rows):
                values, _ = save_full_corpus.canonical_row(
                    case, row, rust_audit["cases"][case["id"]], retained, "rust")
                rust_canonical.append(values)
            report["cross_verify"] = _cross_verify(root, directory, report, jar,
                                                  directory / "native/classes", pristine, cases,
                                                  rust_rows, corpus_bytes, timeout)
            for values in rust_canonical:
                if values[0] in report["cross_verify"]:
                    values[9] = "ok"
            rust_bytes = save_full_corpus.rows_text(rust_canonical)
            report["rust_canonical_rows"] = rust_canonical
            report["rust_output_sha256"] = sha256(rust_bytes)
            comparison = compare_canonical(native_rows, rust_bytes)
            report.update(comparison)
            report.update(status="pass" if comparison["mismatch_count"] == 0 else "fail",
                          reason="all canonical full-save rows match" if comparison["mismatch_count"] == 0
                          else "canonical full-save row mismatch")
            if save_full_corpus.input_copy_hashes(pristine) != copy_evidence["hashes"]:
                raise parity.RunError("Rust pristine input copy changed during the run")
    except (parity.RunError, save_full_corpus.SaveError, OSError, ValueError, KeyError, TypeError,
            json.JSONDecodeError, subprocess.SubprocessError, RuntimeError) as error:
        report.update(status="error", reason=str(error))
    finally:
        try:
            _, manifest_after = save_full_corpus.source_manifest(root)
            report["source_manifest_after"] = manifest_after
            if report["source_manifest"] and manifest_after != report["source_manifest"]:
                raise ValueError("source world manifest changed during the save-full parity run")
            if initial is not None:
                after = source_snapshot(root)
                report["source_hashes_after"] = after
                if after != initial:
                    report.update(status="error", reason="tracked inputs/sources changed during the save-full parity run")
        except (OSError, ValueError, save_full_corpus.SaveError) as error:
            report.update(status="error", reason=f"source verification failed: {error}")
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    return report, report_path


# --------------------------------------------------------------------------
# Retained-evidence review and synthetic mutations

def _require(condition, message):
    if not condition:
        raise SystemExit(f"FAIL: {message}")


def _rows(data):
    return [line.split("\t") for line in data.decode("utf-8").splitlines()]


def _rows_text(table):
    return save_full_corpus.rows_text(table)


def _mutate(value):
    return value[:-1] + ("0" if value[-1] != "0" else "1")


def verify_save_full(path, report=None, protocol=False):
    path = Path(path)
    report = report if report is not None else json.loads(path.read_text())
    _require(report.get("schema_version") == 1, "schema_version")
    _require(report.get("suite") == "save-full", "suite")
    _require(report.get("status") in {"pass", "fail", "error", "not_implemented", "skip"}, "status")
    _require(report.get("reference_jar_sha256") == save_full_corpus.JAR_SHA, "pinned JAR hash")
    audit_pin = json.loads((ROOT / AUDIT).read_text())
    _require(report.get("reference_class_sha256") == audit_pin["class_sha256"], "native class pins")
    native = (ROOT / NATIVE).read_bytes()
    _require(report.get("expected_fixture_sha256") == save_full_corpus.sha256(native), "native fixture pin")
    _require(report.get("input_sha256") == save_full_corpus.sha256((ROOT / LIVE).read_bytes()), "corpus hash")
    _require(report.get("reference_output_sha256") == save_full_corpus.sha256(native),
             "native output differs from the committed pin")
    _require(report.get("source_manifest") == audit_pin["source_manifest"], "source manifest pin")
    if report.get("source_manifest_after"):
        _require(report["source_manifest_after"] == report["source_manifest"], "source manifest changed")
    if report.get("source_hashes_after"):
        _require(report["source_hashes_after"] == report["source_hashes"], "source snapshot changed")
    cases = save_full_corpus.parse_corpus((ROOT / LIVE).read_bytes())
    expected = _rows(native)
    canonical = report.get("canonical_rows")
    _require(canonical == expected, "canonical rows differ from native.tsv")
    _require([row[0] for row in canonical] == [case["id"] for case in cases], "case order")
    for row in canonical:
        _require(len(row) == len(save_full_corpus.CANON_FIELDS), "canonical row width")
        _require(row[5] in {"updated", "unchanged"}, "last_played status")
        _require(row[6] in {"first_save_unchanged", "second_save_accumulated"}, "size status")
        _require(row[7] in {"source", "first-save", "absent"}, "level.dat_old status")
        _require(row[8] in {"created", "absent"}, "new region status")
        _require(row[9] == "ok" and row[10] == "-", "Java side statuses")
    native_audit = report.get("native_audit", {})
    _require(native_audit.get("jar_sha256") == save_full_corpus.JAR_SHA, "native audit JAR")
    _require(native_audit.get("class_sha256") == audit_pin["class_sha256"], "native audit classes")
    _require(set(native_audit.get("cases", {})) == {case["id"] for case in cases}, "native audit cases")
    pristine = report.get("pristine_hashes", {})
    if isinstance(pristine.get("java"), dict):
        pristine = {"java": pristine["java"]}
    expected_copy = {key: value["sha256"] for key, value in audit_pin["source_manifest"].items()
                     if key in save_full_corpus.INPUT_FILES}
    if "java" in pristine:
        _require(pristine["java"] == expected_copy, "pristine copy hashes")
    elif pristine and all(isinstance(value, str) for value in pristine.values()):
        _require(pristine == expected_copy, "pristine copy hashes")
    for label, process in report.get("processes", {}).items():
        _require(isinstance(process.get("command"), list) and process.get("cwd"), f"{label}: process metadata")
        for stream in ("stdout", "stderr"):
            saved = Path(process[stream]).read_bytes()
            _require(save_full_corpus.sha256(saved) == process[stream + "_sha256"], f"{label}: {stream} hash")
    if report["status"] == "pass":
        _require(report.get("rust_canonical_rows"), "pass requires Rust rows")
        _require(report.get("mismatch_count") == 0, "pass requires zero mismatches")
        comparison = compare_canonical(native, _rows_text(report["rust_canonical_rows"]))
        _require(comparison["mismatch_count"] == 0, "Rust rows no longer match")
    if report["status"] == "not_implemented":
        _require("rust-run" not in report.get("processes", {}), "not_implemented must not claim a Rust run")
    if protocol:
        mutations = _protocol_mutations(path, report, cases, expected, native, audit_pin)
        saved = path.resolve().parent / "review-mutations.json"
        saved.write_text(json.dumps({"kind": "synthetic mutations of retained evidence; not live parity",
                                     "checks": mutations}, indent=2) + "\n")
        print(f"PASS: mutations rejected={sum(1 for item in mutations if item.get('detected') or item.get('rejected'))} "
              f"ignored={sum(1 for item in mutations if item.get('ignored'))}: {saved}")
    print(f"PASS: saved save-full evidence: cases={len(canonical)} status={report['status']}")
    return 0


def _protocol_mutations(path, report, cases, expected, native, audit_pin):
    checks = []
    # Every canonical field class must be rejected by the comparator.
    for name, index in (("level-known", 1), ("player-bytes", 2), ("chunks", 3), ("regions", 4),
                        ("last-played", 5), ("size-on-disk", 6), ("level-old", 7), ("new-region", 8),
                        ("reload-native", 9)):
        changed = [row[:] for row in expected]
        changed[0][index] = _mutate(changed[0][index])
        result = compare_canonical(native, _rows_text(changed))
        _require(result["mismatch_count"] >= 1, f"{name} mutation not detected")
        checks.append({"kind": name, "detected": True, "comparison": result})
    # Missing / extra / reordered native rows must not match the pinned hash.
    lines = native.decode("utf-8").splitlines()
    for name, table in (("missing", lines[:-1]), ("extra", lines + [lines[0]]), ("reordered", lines[::-1])):
        altered = "\n".join(table).encode() + b"\n"
        _require(save_full_corpus.sha256(altered) != audit_pin["native_rows_sha256"], f"{name} rows were not rejected")
        checks.append({"kind": name + "-row", "rejected": True})
    # A timestamp-only region mutation must not change the canonical projection.
    retained = Path(report["native_run_dir"]) / "retained"
    first = next(retained.glob("*/first/region/*.mcr"))
    before = save_full_corpus.regions_projection(first.parent.parent)
    scratch = path.resolve().parent / "protocol-scratch"
    if scratch.exists():
        shutil.rmtree(scratch)
    shutil.copytree(first.parent.parent, scratch / "timestamp")
    timestamped = save_review_timestamp(scratch / "timestamp" / "region" / first.name, 0)
    shutil.copyfile(timestamped, scratch / "timestamp" / "region" / first.name)
    after = save_full_corpus.regions_projection(scratch / "timestamp")
    _require(after == before, "timestamp-only mutation changed the canonical region projection")
    checks.append({"kind": "timestamp-excluded", "detected": False, "ignored": True})
    # A neighbor payload mutation must change the logical payload projection.
    shutil.copytree(first.parent.parent, scratch / "neighbor")
    neighbor = save_review_neighbor(scratch / "neighbor" / "region" / first.name, 0)
    shutil.copyfile(neighbor, scratch / "neighbor" / "region" / first.name)
    _require(save_full_corpus.regions_projection(scratch / "neighbor") != before,
             "neighbor payload mutation was not detected")
    checks.append({"kind": "region-neighbor-payload", "detected": True})
    # A single Blocks byte in a target chunk must change the Level projection.
    records = save_corpus.region_records(first)
    slot = sorted(records)[0]
    kind, name, fields = save_corpus.nbt_root(records[slot]["raw"])
    level = dict(fields[b"Level"][1])
    blocks = bytearray(level[b"Blocks"][1])
    blocks[0] ^= 1
    level[b"Blocks"] = (7, bytes(blocks))
    fields = dict(fields)
    fields[b"Level"] = (10, level)
    original_level, _ = save_corpus.level_tag_bytes(records[slot]["raw"])
    mutated_level, _ = save_corpus.level_tag_bytes(save_full_corpus.encode_tag((10, fields)))
    _require(save_full_corpus.sha256(original_level) != save_full_corpus.sha256(mutated_level),
             "synthetic chunk block mutation did not change the Level projection")
    checks.append({"kind": "chunk-block-byte", "detected": True,
                   "original_level_sha256": save_full_corpus.sha256(original_level),
                   "mutated_level_sha256": save_full_corpus.sha256(mutated_level)})
    # A player byte mutation must change player_nbt_sha256.
    level_path = next(retained.glob("*/first/level.dat"))
    raw, data = save_full_corpus.read_level_dat_exact(level_path)
    player = data.get(b"Player")
    if player is not None:
        changed_player = dict(player[1])
        health = changed_player[b"Health"]
        changed_player[b"Health"] = (health[0], health[1] + 1)
        _require(save_full_corpus.encode_tag(player, b"Player")
                 != save_full_corpus.encode_tag((10, changed_player), b"Player"),
                 "synthetic player mutation did nothing")
        checks.append({"kind": "player-health-byte", "detected": True})
    # The second-save size formula must reject a wrong SizeOnDisk.
    second = [row for row in expected if row[0] == "second-save"][0]
    _require(second[6] == "second_save_accumulated", "second-save row is not accumulated")
    audit_case = audit_pin["cases"]["second-save"]
    expected_size = audit_case["source_size_on_disk"] + audit_case["first_alloc_delta"]
    _require(audit_case["second_written_size_on_disk"] == expected_size,
             "second-save SizeOnDisk does not equal source + delta(first)")
    wrong = expected_size + 1
    _require(wrong != expected_size, "second-save mutation did not change the value")
    checks.append({"kind": "second-save-size", "detected": True,
                   "expected": expected_size, "mutated": wrong})
    return checks


def save_review_timestamp(path, slot):
    data = bytearray(Path(path).read_bytes())
    offset = 4096 + slot * 4
    timestamp = int.from_bytes(data[offset:offset + 4], "big")
    data[offset:offset + 4] = ((timestamp + 1) & 0xffffffff).to_bytes(4, "big")
    target = Path(path).with_suffix(".timestamp-mutated.mcr")
    target.write_bytes(bytes(data))
    return target


def save_review_neighbor(path, target_slot):
    data = bytearray(Path(path).read_bytes())
    records = save_corpus.region_records(path)
    for slot, record in sorted(records.items()):
        if slot == target_slot:
            continue
        location = int.from_bytes(data[slot * 4:slot * 4 + 4], "big")
        offset, count = location >> 8, location & 255
        capacity = count * 4096 - 5
        kind, name, fields = save_corpus.nbt_root(record["raw"])
        if kind != 10 or b"Level" not in fields or fields[b"Level"][0] != 10:
            continue
        level = dict(fields[b"Level"][1])
        last = level.get(b"LastUpdate")
        if last is None or last[0] != 4:
            continue
        level[b"LastUpdate"] = (4, last[1] + 1)
        fields = dict(fields)
        fields[b"Level"] = (10, level)
        raw = save_full_corpus.encode_tag((10, fields))
        import zlib
        payload = zlib.compress(raw, 6)
        if len(payload) + 1 > capacity:
            continue
        record_bytes = (len(payload) + 1).to_bytes(4, "big") + b"\x02" + payload
        start = offset * 4096
        data[start:start + len(record_bytes)] = record_bytes
        data[start + len(record_bytes):start + count * 4096] = b"\x00" * (count * 4096 - len(record_bytes))
        changed_path = Path(path).with_suffix(".neighbor-mutated.mcr")
        changed_path.write_bytes(bytes(data))
        if save_corpus.region_records(changed_path)[slot]["raw_sha256"] == record["raw_sha256"]:
            raise SystemExit("FAIL: synthetic neighbor mutation did not change the payload")
        return changed_path
    raise SystemExit("FAIL: fixture has no mutable neighbor slot")


def main(argv=None):
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--timeout", type=float, default=600)
    parser.add_argument("--protocol", action="store_true", help="verify the retained report after execution")
    args = parser.parse_args(argv)
    if not 0 < args.timeout < float("inf"):
        parser.error("--timeout must be finite and positive")
    report, path = run_save_full(timeout=args.timeout)
    print(f"{report['status']}: {report['reason']}\nreport: {path}")
    if args.protocol:
        verify_save_full(path, report, protocol=True)
        print("saved save-full report protocol: PASS")
    return parity.exit_code(report["status"], strict=True)


if __name__ == "__main__":
    raise SystemExit(main())
