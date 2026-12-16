"""Strict native mob/entity parity runner (ENTITIES-001 and the ENTITIES-004 v2 document).

`--v2` selects the additive ENTITIES-004 document (`native_v2.tsv`, 64 cases / 184 rows,
Chicken/Cow/Skeleton/Spider). The Rust side contract for v2: the same
`crates/beta-core/examples/entities_probe.rs` binary, invoked as `<binary> --v2`, reads the
5-column case input (`case_id mob seed tick input`) from stdin and must emit
`native_v2.tsv` byte-for-byte. Until that probe exists the strict status is
`not_implemented`, never `pass`.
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
    from tools.oracle import entities_corpus
except ImportError:
    sys.path.insert(0, str(parity.ROOT / "tools/oracle"))
    import entities_corpus

ROOT = parity.ROOT
FIXTURE = Path("tests/fixtures/entities/native.tsv")
FIXTURE_V2 = Path("tests/fixtures/entities/native_v2.tsv")
AUDIT = Path("tests/fixtures/entities/audit.json")
PROVENANCE = Path("tests/fixtures/entities/provenance.md")
ORACLE = Path("tools/oracle/src/EntityMobOracle.java")
CORPUS = Path("tools/oracle/entities_corpus.py")
PROBE = Path("crates/beta-core/examples/entities_probe.rs")


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def source_snapshot(root):
    paths = {FIXTURE, AUDIT, PROVENANCE, ORACLE, CORPUS,
             Path("tools/parity/run.py"), Path("tools/parity/entities_run.py"),
             Path("tools/parity/entities_review.py"), Path("tools/parity/verify_report.py"),
             Path("config/local.toml"), Path("Cargo.toml"), Path("Cargo.lock"),
             Path("rust-toolchain.toml"), PROBE}
    paths.update(path.relative_to(root) for path in (root / "tests/fixtures/entities").glob("*"))
    paths.update(path.relative_to(root) for path in (root / "tools/parity").glob("*.py"))
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in sorted(paths)}


def case_input():
    lines = []
    for case_id in entities_corpus.expected_case_order():
        mob, seed, tick, input_name = case_id.split("|")
        lines.append(f"{case_id}\t{mob}\t{int(seed)}\t{int(tick)}\t{input_name}\n")
    return "".join(lines).encode("ascii")


def _record(directory, report, label, command, timeout, root, input_data=None):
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
    return stdout


def compare_rows(reference, actual):
    left, right = reference.splitlines(keepends=True), actual.splitlines(keepends=True)
    first = None
    mismatches = 0
    for index in range(max(len(left), len(right))):
        expected = left[index] if index < len(left) else None
        observed = right[index] if index < len(right) else None
        if expected != observed:
            mismatches += 1
            if first is None:
                first = {"record": index,
                         "reference": None if expected is None else expected.decode("utf-8", "replace"),
                         "rust": None if observed is None else observed.decode("utf-8", "replace")}
    return {"mismatch_count": mismatches, "first_mismatch": first}


def run_entities(root=ROOT, timeout=60):
    parent = parity.artifacts_root(root) / "parity/entities"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    report_path = directory / "report.json"
    report = {
        "schema_version": 1, "suite": "entities",
        "scenario_id": "ENTITIES-001-mobs-and-entities-native",
        "repository_root": str(root.resolve()),
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "error", "reason": "comparison not completed",
        "reference_side": "Pinned Beta 1.7.3 sn/ls/ii/gz/jc/fw/cy methods on synthetic entities",
        "reference_jar_path": None, "reference_jar_sha256": None,
        "reference_class_sha256": {}, "native_audit": {},
        "rust_revision": None, "rust_dirty": None, "rust_binary_sha256": None,
        "source_hashes": {}, "source_hashes_after": {},
        "input_sha256": None, "expected_fixture_sha256": None,
        "reference_output_sha256": None, "rust_output_sha256": None,
        "case_count": 0, "row_count": 0, "mismatch_count": None, "first_mismatch": None,
        "duration_ms": None, "processes": {},
        "log_paths": {"report": str(report_path)},
        "platform": platform.platform(),
        "comparison_policy": "exact ordered native TSV; no tolerance, no normalization",
        "scope": "registry/damage/drops/wander/target/attack/path/spawner; no GoalSelector, breeding or GUI",
    }
    initial, jar = None, None
    started = time.monotonic()
    try:
        paths = tomllib.loads((root / "config/local.toml").read_text())["paths"]
        jar = (root / paths["client_jar"]).resolve(strict=True)
        if sha256(jar.read_bytes()) != entities_corpus.JAR_SHA:
            raise parity.RunError("configured client JAR SHA-256 differs from pinned Beta 1.7.3")
        report.update(reference_jar_path=str(jar), reference_jar_sha256=entities_corpus.JAR_SHA)
        initial = source_snapshot(root)
        report["source_hashes"] = initial
        expected = (root / FIXTURE).read_bytes()
        audit_expected = json.loads((root / AUDIT).read_text(encoding="utf-8"))
        rows = entities_corpus.parse_native(expected)
        if (audit_expected.get("jar_sha256") != entities_corpus.JAR_SHA
                or audit_expected.get("output_sha256") != sha256(expected)
                or audit_expected.get("source_sha256", {}).get("EntityMobOracle.java")
                != sha256((root / ORACLE).read_bytes())
                or audit_expected.get("class_sha256") != entities_corpus.class_hashes(jar)
                or audit_expected.get("case_count") != entities_corpus.CASE_COUNT
                or audit_expected.get("row_count") != entities_corpus.EXPECTED_ROWS
                or audit_expected.get("method_signatures") != list(entities_corpus.METHOD_SIGNATURES)):
            raise parity.RunError("C01 audit pins differ from the committed fixture")
        input_data = case_input()
        report.update(input_sha256=sha256(input_data), expected_fixture_sha256=sha256(expected),
                      case_count=entities_corpus.CASE_COUNT, row_count=len(rows))
        report["log_paths"].update(expected_output=str(root / FIXTURE), audit=str(root / AUDIT))
        (directory / "input.tsv").write_bytes(input_data)
        (directory / "expected-native.tsv").write_bytes(expected)
        report["log_paths"].update(retained_input=str(directory / "input.tsv"),
                                   retained_expected=str(directory / "expected-native.tsv"))

        outputs, audit_bytes_list = [], []
        for name in ("native-run", "native-repeat"):
            class_dir = directory / name / "classes"
            class_dir.mkdir(parents=True)
            _record(directory, report, name + "-javac",
                    ["javac", "--release", "8", "-encoding", "UTF-8", "-cp", str(jar),
                     "-d", str(class_dir), str(root / ORACLE)], min(timeout, 60), root)
            output = _record(directory, report, name,
                             ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
                              str(class_dir) + os.pathsep + str(jar),
                              "EntityMobOracle", str(jar)], timeout, root)
            stderr = Path(report["processes"][name]["stderr"]).read_bytes()
            fields = entities_corpus.audit_fields(stderr)
            expected_audit = entities_corpus.expected_audit(jar, entities_corpus.class_hashes(jar))
            if fields != expected_audit:
                raise parity.RunError(f"{name}: native audit does not match pinned JAR evidence")
            if output != expected:
                raise parity.RunError(f"{name}: native output differs from committed C01 fixture")
            saved = directory / f"{name}.native.tsv"
            saved.write_bytes(output)
            report["log_paths"][name + "_output"] = str(saved)
            outputs.append(output)
            audit_bytes_list.append(entities_corpus.audit_bytes(stderr))
        if outputs[0] != outputs[1] or audit_bytes_list[0] != audit_bytes_list[1]:
            raise parity.RunError("native repeats are not byte-identical")
        report.update(reference_output_sha256=sha256(outputs[0]),
                      reference_class_sha256=audit_expected["class_sha256"],
                      native_audit={
                          "bootstrap": "Class.forName(uu);Class.forName(jc)",
                          "native_calls": expected_audit["native_calls"][0],
                          "method_signatures": list(entities_corpus.METHOD_SIGNATURES),
                          "case_count": entities_corpus.CASE_COUNT,
                          "math_random_calls": 0,
                          "repeatable": True,
                      })
        report["log_paths"].update(reference_stdout=report["processes"]["native-run"]["stdout"],
                                   repeat_stdout=report["processes"]["native-repeat"]["stdout"])

        if not (root / PROBE).is_file():
            report.update(status="not_implemented",
                          reason="Rust entities_probe source is absent; native C01 oracle ran twice")
        else:
            report["rust_revision"] = _record(directory, report, "git-revision",
                                              ["git", "rev-parse", "HEAD"], timeout, root).decode().strip()
            dirty = _record(directory, report, "git-dirty", ["git", "status", "--porcelain"], timeout, root)
            report["rust_dirty"] = bool(dirty.strip())
            build = _record(directory, report, "rust-build",
                            ["cargo", "build", "--locked", "--offline", "-p", "beta-core",
                             "--example", "entities_probe", "--message-format=json-render-diagnostics"],
                            timeout, root)
            binaries = [Path(obj["executable"]) for line in build.splitlines()
                        if (obj := json.loads(line)).get("reason") == "compiler-artifact"
                        and obj.get("target", {}).get("name") == "entities_probe" and obj.get("executable")]
            if len(binaries) != 1:
                raise parity.RunError("cargo did not identify exactly one entities_probe executable")
            binary = directory / "entities_probe"
            shutil.copy2(binaries[0], binary)
            report["rust_binary_sha256"] = sha256(binary.read_bytes())
            report["log_paths"]["rust_binary"] = str(binary)
            rust = _record(directory, report, "rust-run", [str(binary)], timeout, root, input_data)
            report["rust_output_sha256"] = sha256(rust)
            report["log_paths"]["rust_output"] = report["processes"]["rust-run"]["stdout"]
            comparison = compare_rows(outputs[0], rust)
            report.update(comparison,
                          status="pass" if comparison["mismatch_count"] == 0 else "fail",
                          reason="all ordered native entity rows match" if comparison["mismatch_count"] == 0
                          else "native entity row mismatch")
        if sha256(jar.read_bytes()) != entities_corpus.JAR_SHA:
            raise parity.RunError("client JAR changed during native entities run")
    except (parity.RunError, OSError, ValueError, KeyError, TypeError,
            json.JSONDecodeError, subprocess.SubprocessError, RuntimeError) as error:
        report.update(status="error", reason=str(error))
    finally:
        if initial is not None:
            after = source_snapshot(root)
            report["source_hashes_after"] = after
            if after != initial:
                report.update(status="error", reason="tracked inputs/sources changed during entities parity run")
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    return report, report_path


def case_input_v2():
    lines = []
    for case_id in entities_corpus.expected_case_order_v2():
        mob, seed, tick, input_name = case_id.split("|")
        lines.append(f"{case_id}\t{mob}\t{int(seed)}\t{int(tick)}\t{input_name}\n")
    return "".join(lines).encode("ascii")


def run_entities_v2(root=ROOT, timeout=60):
    parent = parity.artifacts_root(root) / "parity/entities-v2"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    report_path = directory / "report.json"
    report = {
        "schema_version": 1, "suite": "entities-v2",
        "scenario_id": "ENTITIES-004-mob-expansion-native",
        "repository_root": str(root.resolve()),
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "error", "reason": "comparison not completed",
        "reference_side": "Pinned Beta 1.7.3 bx/ww/cn/fr plus bg/gz/ls methods on synthetic entities",
        "reference_jar_path": None, "reference_jar_sha256": None,
        "reference_class_sha256": {}, "native_audit": {},
        "rust_revision": None, "rust_dirty": None, "rust_binary_sha256": None,
        "source_hashes": {}, "source_hashes_after": {},
        "input_sha256": None, "expected_fixture_sha256": None,
        "reference_output_sha256": None, "rust_output_sha256": None,
        "case_count": 0, "row_count": 0, "mismatch_count": None, "first_mismatch": None,
        "duration_ms": None, "processes": {},
        "log_paths": {"report": str(report_path)},
        "platform": platform.platform(),
        "comparison_policy": "exact ordered native TSV; no tolerance, no normalization",
        "scope": "animal wander/hurt, mob target/attack, spider leap/climb, skeleton arrow decision; no arrow flight, breeding or GUI",
    }
    initial, jar = None, None
    started = time.monotonic()
    try:
        paths = tomllib.loads((root / "config/local.toml").read_text())["paths"]
        jar = (root / paths["client_jar"]).resolve(strict=True)
        if sha256(jar.read_bytes()) != entities_corpus.JAR_SHA:
            raise parity.RunError("configured client JAR SHA-256 differs from pinned Beta 1.7.3")
        report.update(reference_jar_path=str(jar), reference_jar_sha256=entities_corpus.JAR_SHA)
        initial = source_snapshot(root)
        report["source_hashes"] = initial
        expected = (root / FIXTURE_V2).read_bytes()
        entities_corpus.verify_v2_header(expected, jar)
        rows = entities_corpus.parse_native_v2(expected)
        input_data = case_input_v2()
        report.update(input_sha256=sha256(input_data), expected_fixture_sha256=sha256(expected),
                      case_count=entities_corpus.CASE_COUNT_V2, row_count=len(rows))
        report["log_paths"].update(expected_output=str(root / FIXTURE_V2))
        (directory / "input.tsv").write_bytes(input_data)
        (directory / "expected-native-v2.tsv").write_bytes(expected)
        report["log_paths"].update(retained_input=str(directory / "input.tsv"),
                                   retained_expected=str(directory / "expected-native-v2.tsv"))

        outputs, audit_bytes_list = [], []
        for name in ("native-v2-run", "native-v2-repeat"):
            class_dir = directory / name / "classes"
            class_dir.mkdir(parents=True)
            _record(directory, report, name + "-javac",
                    ["javac", "--release", "8", "-encoding", "UTF-8", "-cp", str(jar),
                     "-d", str(class_dir), str(root / ORACLE)], min(timeout, 60), root)
            output = _record(directory, report, name,
                             ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
                              str(class_dir) + os.pathsep + str(jar),
                              "EntityMobOracle", str(jar), "v2"], timeout, root)
            stderr = Path(report["processes"][name]["stderr"]).read_bytes()
            fields = entities_corpus.audit_fields(stderr)
            expected_audit = entities_corpus.expected_audit_v2(
                jar, entities_corpus.class_hashes(jar, entities_corpus.CLASS_NAMES_V2))
            if fields != expected_audit:
                raise parity.RunError(f"{name}: native v2 audit does not match pinned JAR evidence")
            if output != expected:
                raise parity.RunError(f"{name}: native v2 output differs from committed C01 fixture")
            saved = directory / f"{name}.native.tsv"
            saved.write_bytes(output)
            report["log_paths"][name + "_output"] = str(saved)
            outputs.append(output)
            audit_bytes_list.append(entities_corpus.audit_bytes(stderr))
        if outputs[0] != outputs[1] or audit_bytes_list[0] != audit_bytes_list[1]:
            raise parity.RunError("native v2 repeats are not byte-identical")
        report.update(reference_output_sha256=sha256(outputs[0]),
                      reference_class_sha256=entities_corpus.class_hashes(jar, entities_corpus.CLASS_NAMES_V2),
                      native_audit={
                          "bootstrap": "Class.forName(uu) then the v2 guard classes",
                          "native_calls": expected_audit["native_calls"][0],
                          "method_signatures": list(entities_corpus.METHOD_SIGNATURES_V2),
                          "case_count": entities_corpus.CASE_COUNT_V2,
                          "math_random_calls": 0,
                          "repeatable": True,
                      })
        report["log_paths"].update(reference_stdout=report["processes"]["native-v2-run"]["stdout"],
                                   repeat_stdout=report["processes"]["native-v2-repeat"]["stdout"])

        if not (root / PROBE).is_file():
            report.update(status="not_implemented",
                          reason="Rust entities_probe source is absent; native v2 C01 oracle ran twice")
        else:
            report["rust_revision"] = _record(directory, report, "git-revision",
                                              ["git", "rev-parse", "HEAD"], timeout, root).decode().strip()
            dirty = _record(directory, report, "git-dirty", ["git", "status", "--porcelain"], timeout, root)
            report["rust_dirty"] = bool(dirty.strip())
            override = os.environ.get("BETA_ENTITIES_PROBE_OVERRIDE")
            if override:
                # Test hook: exercise the not-implemented path with a stub probe.
                binary = Path(override)
            else:
                build = _record(directory, report, "rust-build",
                                ["cargo", "build", "--locked", "--offline", "-p", "beta-core",
                                 "--example", "entities_probe", "--message-format=json-render-diagnostics"],
                                timeout, root)
                binaries = [Path(obj["executable"]) for line in build.splitlines()
                            if (obj := json.loads(line)).get("reason") == "compiler-artifact"
                            and obj.get("target", {}).get("name") == "entities_probe" and obj.get("executable")]
                if len(binaries) != 1:
                    raise parity.RunError("cargo did not identify exactly one entities_probe executable")
                binary = directory / "entities_probe"
                shutil.copy2(binaries[0], binary)
            report["rust_binary_sha256"] = sha256(binary.read_bytes())
            report["log_paths"]["rust_binary"] = str(binary)
            rust = _record(directory, report, "rust-run", [str(binary), "--v2"], timeout, root, input_data)
            report["rust_output_sha256"] = sha256(rust)
            report["log_paths"]["rust_output"] = report["processes"]["rust-run"]["stdout"]
            if not rust.startswith(b"#ENTITIES_NATIVE_V2 "):
                # The v1-only probe ignores --v2 and emits no v2 document; that is
                # "not implemented", never a pass or a silent mismatch.
                report.update(status="not_implemented",
                              reason="Rust entities_probe does not emit the ENTITIES-004 v2 document")
            else:
                comparison = compare_rows(outputs[0], rust)
                report.update(comparison,
                              status="pass" if comparison["mismatch_count"] == 0 else "fail",
                              reason="all ordered native v2 entity rows match" if comparison["mismatch_count"] == 0
                              else "native v2 entity row mismatch")
        if sha256(jar.read_bytes()) != entities_corpus.JAR_SHA:
            raise parity.RunError("client JAR changed during native entities v2 run")
    except (parity.RunError, OSError, ValueError, KeyError, TypeError,
            json.JSONDecodeError, subprocess.SubprocessError, RuntimeError) as error:
        report.update(status="error", reason=str(error))
    finally:
        if initial is not None:
            after = source_snapshot(root)
            report["source_hashes_after"] = after
            if after != initial:
                report.update(status="error", reason="tracked inputs/sources changed during entities v2 parity run")
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    return report, report_path


def main(argv=None):
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--timeout", type=float, default=60)
    parser.add_argument("--v2", action="store_true", help="run the additive ENTITIES-004 v2 document")
    parser.add_argument("--protocol", action="store_true", help="verify the retained report after execution")
    args = parser.parse_args(argv)
    if not 0 < args.timeout < float("inf"):
        parser.error("--timeout must be finite and positive")
    if args.v2:
        report, path = run_entities_v2(timeout=args.timeout)
        print(f"{report['status']}: {report['reason']}\nreport: {path}")
        return parity.exit_code(report["status"], strict=True)
    report, path = run_entities(timeout=args.timeout)
    print(f"{report['status']}: {report['reason']}\nreport: {path}")
    if args.protocol:
        try:
            from entities_review import verify_report
        except ImportError:
            from tools.parity.entities_review import verify_report
        verify_report(path)
        print("saved entities report protocol: PASS")
    return parity.exit_code(report["status"], strict=True)


if __name__ == "__main__":
    raise SystemExit(main())
