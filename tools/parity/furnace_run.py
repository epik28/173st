"""Strict native furnace parity runner (SURVIVAL-001-C01)."""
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
    from tools.oracle import furnace_corpus
except ImportError:
    sys.path.insert(0, str(parity.ROOT / "tools/oracle"))
    import furnace_corpus

ROOT = parity.ROOT
FIXTURE = Path("tests/fixtures/furnace/native.tsv")
REGISTRY = Path("tests/fixtures/furnace/registry.tsv")
AUDIT = Path("tests/fixtures/furnace/audit.json")
PROVENANCE = Path("tests/fixtures/furnace/provenance.md")
ORACLE = Path("tools/oracle/src/FurnaceOracle.java")
CORPUS = Path("tools/oracle/furnace_corpus.py")
PROBE = Path("crates/beta-core/examples/furnace_probe.rs")


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def source_snapshot(root):
    paths = {FIXTURE, REGISTRY, AUDIT, PROVENANCE, ORACLE, CORPUS,
             Path("tools/parity/run.py"), Path("tools/parity/furnace_run.py"),
             Path("tools/parity/furnace_review.py"), Path("tools/parity/verify_report.py"),
             Path("config/local.toml"), Path("Cargo.toml"), Path("Cargo.lock"),
             Path("rust-toolchain.toml"), PROBE}
    paths.update(path.relative_to(root) for path in (root / "tests/fixtures/furnace").glob("*"))
    paths.update(path.relative_to(root) for path in (root / "tools/parity").glob("*.py"))
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in sorted(paths)}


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


def run_furnace(root=ROOT, timeout=60):
    parent = parity.artifacts_root(root) / "parity/furnace"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    report_path = directory / "report.json"
    report = {
        "schema_version": 1, "suite": "furnace",
        "scenario_id": "SURVIVAL-001-furnace-native",
        "repository_root": str(root.resolve()),
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "error", "reason": "comparison not completed",
        "reference_side": "Pinned Beta 1.7.3 sk/ey/iz/tc/fd furnace and smelting methods",
        "reference_jar_path": None, "reference_jar_sha256": None,
        "reference_class_sha256": {}, "native_audit": {},
        "rust_revision": None, "rust_dirty": None, "rust_binary_sha256": None,
        "source_hashes": {}, "source_hashes_after": {},
        "input_sha256": None, "expected_fixture_sha256": None,
        "expected_registry_sha256": None,
        "reference_output_sha256": None, "reference_registry_sha256": None,
        "rust_output_sha256": None,
        "case_count": 0, "tick_rows": 0, "recipe_rows": 0, "fuel_rows": 0,
        "mismatch_count": None, "first_mismatch": None,
        "duration_ms": None, "processes": {},
        "log_paths": {"report": str(report_path)},
        "platform": platform.platform(),
        "comparison_policy": "exact ordered native TSV; no tolerance, no normalization",
        "scope": "furnace recipes/fuel/tick on a synthetic world; no GUI, NBT or save",
    }
    initial, jar = None, None
    started = time.monotonic()
    try:
        paths = tomllib.loads((root / "config/local.toml").read_text())["paths"]
        jar = (root / paths["client_jar"]).resolve(strict=True)
        if sha256(jar.read_bytes()) != furnace_corpus.JAR_SHA:
            raise parity.RunError("configured client JAR SHA-256 differs from pinned Beta 1.7.3")
        report.update(reference_jar_path=str(jar), reference_jar_sha256=furnace_corpus.JAR_SHA)
        initial = source_snapshot(root)
        report["source_hashes"] = initial
        native = (root / FIXTURE).read_bytes()
        registry = (root / REGISTRY).read_bytes()
        audit_expected = json.loads((root / AUDIT).read_text(encoding="utf-8"))
        cases = furnace_corpus.parse_input((root / "tests/fixtures/furnace/input.tsv").read_bytes())
        native_rows = furnace_corpus.parse_native(native, cases)
        registry_rows = furnace_corpus.parse_registry(registry)
        if (audit_expected.get("jar_sha256") != furnace_corpus.JAR_SHA
                or audit_expected.get("native_tsv_sha256") != sha256(native)
                or audit_expected.get("registry_tsv_sha256") != sha256(registry)
                or audit_expected.get("input_sha256")
                != sha256((root / "tests/fixtures/furnace/input.tsv").read_bytes())
                or audit_expected.get("oracle_source_sha256") != sha256((root / ORACLE).read_bytes())
                or audit_expected.get("class_sha256") != furnace_corpus.class_hashes(jar)
                or audit_expected.get("jvm_runs") != 2
                or audit_expected.get("outputs_identical") is not True):
            raise parity.RunError("C01 audit pins differ from the committed fixture")
        input_data = (root / "tests/fixtures/furnace/input.tsv").read_bytes()
        report.update(input_sha256=sha256(input_data), expected_fixture_sha256=sha256(native),
                      expected_registry_sha256=sha256(registry), case_count=len(cases),
                      tick_rows=len(native_rows),
                      recipe_rows=sum(1 for row in registry_rows if row[0] == "recipe"),
                      fuel_rows=sum(1 for row in registry_rows if row[0] == "fuel"))
        report["log_paths"].update(expected_output=str(root / FIXTURE),
                                   expected_registry=str(root / REGISTRY), audit=str(root / AUDIT))
        (directory / "input.tsv").write_bytes(input_data)
        (directory / "expected-native.tsv").write_bytes(native)
        (directory / "expected-registry.tsv").write_bytes(registry)
        report["log_paths"].update(retained_input=str(directory / "input.tsv"),
                                   retained_expected=str(directory / "expected-native.tsv"),
                                   retained_registry=str(directory / "expected-registry.tsv"))

        outputs = {}
        audits = {}
        for name in ("native-run", "native-repeat"):
            class_dir = directory / name / "classes"
            class_dir.mkdir(parents=True)
            _record(directory, report, name + "-javac",
                    ["javac", "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
                     "-cp", str(jar), "-d", str(class_dir), str(root / ORACLE)],
                    min(timeout, 120), root)
            for mode, expected in (("ticks", native), ("registry", registry)):
                label = name + "-" + mode
                output = _record(directory, report, label,
                                 ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
                                  str(class_dir) + os.pathsep + str(jar),
                                  "FurnaceOracle", str(jar), mode],
                                 timeout, root, input_data if mode == "ticks" else b"")
                stderr = Path(report["processes"][label]["stderr"]).read_bytes()
                normalized = furnace_corpus.normalize_audit(stderr)
                audit = furnace_corpus.audit_fields(normalized)
                furnace_corpus.validate_audit(audit, mode, jar, expected)
                if normalized.decode("ascii").rstrip("\n") != audit_expected["native_audit"][mode]:
                    raise parity.RunError(f"{label}: native audit differs from committed C01 manifest")
                if output != expected:
                    raise parity.RunError(f"{label}: native output differs from committed C01 fixture")
                saved = directory / f"{label}.native.tsv"
                saved.write_bytes(output)
                report["log_paths"][label + "_output"] = str(saved)
                outputs[mode] = outputs.get(mode, []) + [output]
                audits.setdefault(mode, []).append(normalized)
        for mode in ("ticks", "registry"):
            if outputs[mode][0] != outputs[mode][1] or audits[mode][0] != audits[mode][1]:
                raise parity.RunError("native repeats are not byte-identical: " + mode)
        report.update(reference_output_sha256=sha256(outputs["ticks"][0]),
                      reference_registry_sha256=sha256(outputs["registry"][0]),
                      reference_class_sha256=audit_expected["class_sha256"],
                      native_audit={
                          "bootstrap": "Class.forName(uu);Class.forName(gm);Class.forName(jl)",
                          "method_descriptors": audit_expected["method_descriptors"],
                          "invocation_counts": audit_expected["invocation_counts"],
                          "native_world_constructors": 0,
                          "save_access": False,
                          "jvm_runs": 2,
                          "repeatable": True,
                      })
        report["log_paths"].update(reference_stdout=report["processes"]["native-run-ticks"]["stdout"],
                                   reference_registry_stdout=report["processes"]["native-run-registry"]["stdout"],
                                   repeat_stdout=report["processes"]["native-repeat-ticks"]["stdout"])

        if not (root / PROBE).is_file():
            report.update(status="not_implemented",
                          reason="Rust furnace_probe source is absent; native C01 oracle ran twice")
        else:
            report["rust_revision"] = _record(directory, report, "git-revision",
                                              ["git", "rev-parse", "HEAD"], timeout, root).decode().strip()
            dirty = _record(directory, report, "git-dirty", ["git", "status", "--porcelain"], timeout, root)
            report["rust_dirty"] = bool(dirty.strip())
            build = _record(directory, report, "rust-build",
                            ["cargo", "build", "--locked", "--offline", "-p", "beta-core",
                             "--example", "furnace_probe", "--message-format=json-render-diagnostics"],
                            timeout, root)
            binaries = [Path(obj["executable"]) for line in build.splitlines()
                        if (obj := json.loads(line)).get("reason") == "compiler-artifact"
                        and obj.get("target", {}).get("name") == "furnace_probe" and obj.get("executable")]
            if len(binaries) != 1:
                raise parity.RunError("cargo did not identify exactly one furnace_probe executable")
            binary = directory / "furnace_probe"
            shutil.copy2(binaries[0], binary)
            report["rust_binary_sha256"] = sha256(binary.read_bytes())
            report["log_paths"]["rust_binary"] = str(binary)
            rust = _record(directory, report, "rust-run", [str(binary)], timeout, root, input_data)
            report["rust_output_sha256"] = sha256(rust)
            report["log_paths"]["rust_output"] = report["processes"]["rust-run"]["stdout"]
            comparison = compare_rows(outputs["ticks"][0], rust)
            report.update(comparison,
                          status="pass" if comparison["mismatch_count"] == 0 else "fail",
                          reason="all ordered native furnace rows match" if comparison["mismatch_count"] == 0
                          else "native furnace row mismatch")
        if sha256(jar.read_bytes()) != furnace_corpus.JAR_SHA:
            raise parity.RunError("client JAR changed during native furnace run")
    except (parity.RunError, OSError, ValueError, KeyError, TypeError,
            json.JSONDecodeError, subprocess.SubprocessError, RuntimeError) as error:
        report.update(status="error", reason=str(error))
    finally:
        if initial is not None:
            after = source_snapshot(root)
            report["source_hashes_after"] = after
            if after != initial:
                report.update(status="error", reason="tracked inputs/sources changed during furnace parity run")
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    return report, report_path


def main(argv=None):
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--timeout", type=float, default=60)
    parser.add_argument("--protocol", action="store_true", help="verify the retained report after execution")
    args = parser.parse_args(argv)
    if not 0 < args.timeout < float("inf"):
        parser.error("--timeout must be finite and positive")
    report, path = run_furnace(timeout=args.timeout)
    print(f"{report['status']}: {report['reason']}\nreport: {path}")
    if args.protocol:
        try:
            from furnace_review import verify_report
        except ImportError:
            from tools.parity.furnace_review import verify_report
        verify_report(path)
        print("saved furnace report protocol: PASS")
    return parity.exit_code(report["status"], strict=True)


if __name__ == "__main__":
    raise SystemExit(main())
