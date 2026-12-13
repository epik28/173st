"""Strict native mob model geometry parity runner (ENTITIES-002-C01)."""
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
    from tools.oracle import entities_render_corpus as corpus
except ImportError:
    sys.path.insert(0, str(parity.ROOT / "tools/oracle"))
    import entities_render_corpus as corpus

ROOT = parity.ROOT
FIXTURE = Path("tests/fixtures/entities_render/native.tsv")
AUDIT = Path("tests/fixtures/entities_render/audit.json")
PROVENANCE = Path("tests/fixtures/entities_render/provenance.md")
ORACLE = Path("tools/oracle/src/EntityRenderOracle.java")
STUB = Path("tools/oracle/stub/org/lwjgl/opengl/GL11.java")
CORPUS = Path("tools/oracle/entities_render_corpus.py")
PROBE = Path("crates/beta-view/examples/mob_model_probe.rs")
SCENARIO = "ENTITIES-002-C01-native-mob-model-geometry"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def source_snapshot(root):
    paths = {FIXTURE, AUDIT, PROVENANCE, ORACLE, STUB, CORPUS,
             Path("tools/parity/run.py"), Path("tools/parity/entities_render_run.py"),
             Path("tools/parity/entities_render_review.py"), Path("tools/parity/verify_report.py"),
             Path("config/local.toml"), Path("Cargo.toml"), Path("Cargo.lock"),
             Path("rust-toolchain.toml"), PROBE}
    paths.update(path.relative_to(root) for path in (root / "tests/fixtures/entities_render").glob("*"))
    paths.update(path.relative_to(root) for path in (root / "tools/parity").glob("*.py"))
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in sorted(paths)}


def probe_input():
    return "".join(f"{mob}\t{model}\n" for mob, model in zip(corpus.MOBS, corpus.MODELS)).encode("ascii")


def native_body(fixture):
    """The Rust probe reproduces the #row headers and data rows, not JAR-bound class hashes."""
    lines = fixture.splitlines(keepends=True)
    return b"".join(lines[1 + len(corpus.CLASS_NAMES):])


def geometry_body(output, fixture):
    """Accept either the full native header or the #row/data body; both are strict."""
    header = b"".join(fixture.splitlines(keepends=True)[:1 + len(corpus.CLASS_NAMES)])
    if output.startswith(b"#ENTITIES_RENDER_NATIVE"):
        lines = output.splitlines(keepends=True)
        if b"".join(lines[:1 + len(corpus.CLASS_NAMES)]) != header:
            raise ValueError("Rust probe header does not match the native header constants")
        output = b"".join(lines[1 + len(corpus.CLASS_NAMES):])
    return output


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


def run_entities_render(root=ROOT, timeout=60):
    parent = parity.artifacts_root(root) / "parity/entities-render"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    report_path = directory / "report.json"
    report = {
        "schema_version": 1, "suite": "entities-render", "scenario_id": SCENARIO,
        "repository_root": str(root.resolve()),
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "error", "reason": "comparison not completed",
        "reference_side": "Pinned Beta 1.7.3 ko/ps/tz/ib/bt/nw/ge/il/eh/nn/mw/ej/fh/in models at pose P0",
        "reference_jar_path": None, "reference_jar_sha256": None,
        "reference_class_sha256": {}, "native_audit": {},
        "rust_revision": None, "rust_dirty": None, "rust_binary_sha256": None,
        "source_hashes": {}, "source_hashes_after": {},
        "expected_fixture_sha256": None,
        "reference_output_sha256": None, "rust_output_sha256": None,
        "case_count": 0, "part_count": 0, "vertex_count": 0, "row_count": 0,
        "mismatch_count": None, "first_mismatch": None,
        "duration_ms": None, "processes": {},
        "log_paths": {"report": str(report_path)},
        "platform": platform.platform(),
        "comparison_policy": ("exact ordered TSV of the 3 #row headers and 704 data rows; "
                              "JAR-bound #class_sha256 lines are native-only; no tolerance"),
        "scope": "four mob models at fixed pose P0; no entities, world, viewer or pixels",
    }
    initial, jar = None, None
    started = time.monotonic()
    try:
        paths = tomllib.loads((root / "config/local.toml").read_text())["paths"]
        jar = (root / paths["client_jar"]).resolve(strict=True)
        if sha256(jar.read_bytes()) != corpus.JAR_SHA:
            raise parity.RunError("configured client JAR SHA-256 differs from pinned Beta 1.7.3")
        report.update(reference_jar_path=str(jar), reference_jar_sha256=corpus.JAR_SHA)
        initial = source_snapshot(root)
        report["source_hashes"] = initial
        expected = (root / FIXTURE).read_bytes()
        audit_expected = json.loads((root / AUDIT).read_text(encoding="utf-8"))
        hashes = corpus.class_hashes(jar)
        rows = corpus.parse_native(expected, hashes)
        if (audit_expected.get("jar_sha256") != corpus.JAR_SHA
                or audit_expected.get("output_sha256") != sha256(expected)
                or audit_expected.get("source_sha256", {}).get("EntityRenderOracle.java")
                != sha256((root / ORACLE).read_bytes())
                or audit_expected.get("source_sha256", {}).get("GL11.java")
                != sha256((root / STUB).read_bytes())
                or audit_expected.get("class_sha256") != hashes
                or audit_expected.get("case_count") != corpus.CASE_COUNT
                or audit_expected.get("part_count") != corpus.PART_COUNT
                or audit_expected.get("vertex_count") != corpus.VERTEX_COUNT
                or audit_expected.get("row_count") != corpus.EXPECTED_ROWS
                or audit_expected.get("method_signatures") != list(corpus.METHOD_SIGNATURES)):
            raise parity.RunError("C01 audit pins differ from the committed fixture")
        report.update(expected_fixture_sha256=sha256(expected),
                      case_count=corpus.CASE_COUNT, part_count=corpus.PART_COUNT,
                      vertex_count=corpus.VERTEX_COUNT, row_count=len(rows))
        report["log_paths"].update(expected_output=str(root / FIXTURE), audit=str(root / AUDIT))
        (directory / "expected-native.tsv").write_bytes(expected)
        report["log_paths"]["retained_expected"] = str(directory / "expected-native.tsv")

        outputs, audit_bytes_list = [], []
        for name in ("native-run", "native-repeat"):
            classes = directory / name / "classes"
            classes.mkdir(parents=True)
            _record(directory, report, name + "-javac",
                    ["javac", "--release", "8", "-encoding", "UTF-8", "-cp", str(jar),
                     "-d", str(classes), str(root / STUB), str(root / ORACLE)], min(timeout, 60), root)
            output = _record(directory, report, name,
                             ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
                              str(classes) + os.pathsep + str(jar),
                              "EntityRenderOracle", str(jar), str(root / STUB)], timeout, root)
            stderr = Path(report["processes"][name]["stderr"]).read_bytes()
            fields = corpus.audit_fields(stderr)
            expected_audit = corpus.expected_audit(jar, hashes)
            if fields != expected_audit:
                raise parity.RunError(f"{name}: native audit does not match pinned JAR evidence")
            if output != expected:
                raise parity.RunError(f"{name}: native output differs from committed C01 fixture")
            saved = directory / f"{name}.native.tsv"
            saved.write_bytes(output)
            report["log_paths"][name + "_output"] = str(saved)
            outputs.append(output)
            audit_bytes_list.append(corpus.audit_bytes(stderr))
        if outputs[0] != outputs[1] or audit_bytes_list[0] != audit_bytes_list[1]:
            raise parity.RunError("native repeats are not byte-identical")
        report.update(reference_output_sha256=sha256(outputs[0]),
                      reference_class_sha256=hashes,
                      native_audit={
                          "pose": corpus.POSE_AUDIT,
                          "gl_context": False,
                          "world_instances": 0,
                          "gl_stub_sha256": corpus.stub_sha(),
                          "part_counts": dict(corpus.PART_COUNTS),
                          "rendered_counts": dict(corpus.RENDERED_COUNTS),
                          "native_calls": corpus.NATIVE_CALLS,
                          "method_signatures": list(corpus.METHOD_SIGNATURES),
                          "repeatable": True,
                      })
        report["log_paths"].update(reference_stdout=report["processes"]["native-run"]["stdout"],
                                   repeat_stdout=report["processes"]["native-repeat"]["stdout"])

        if not (root / PROBE).is_file():
            report.update(status="not_implemented",
                          reason="Rust mob_model_probe source is absent; native C01 oracle ran twice")
        else:
            report["rust_revision"] = _record(directory, report, "git-revision",
                                              ["git", "rev-parse", "HEAD"], timeout, root).decode().strip()
            dirty = _record(directory, report, "git-dirty", ["git", "status", "--porcelain"], timeout, root)
            report["rust_dirty"] = bool(dirty.strip())
            build = _record(directory, report, "rust-build",
                            ["cargo", "build", "--locked", "--offline", "-p", "beta-view",
                             "--example", "mob_model_probe", "--message-format=json-render-diagnostics"],
                            timeout, root)
            binaries = [Path(obj["executable"]) for line in build.splitlines()
                        if (obj := json.loads(line)).get("reason") == "compiler-artifact"
                        and obj.get("target", {}).get("name") == "mob_model_probe" and obj.get("executable")]
            if len(binaries) != 1:
                raise parity.RunError("cargo did not identify exactly one mob_model_probe executable")
            binary = directory / "mob_model_probe"
            shutil.copy2(binaries[0], binary)
            report["rust_binary_sha256"] = sha256(binary.read_bytes())
            report["log_paths"]["rust_binary"] = str(binary)
            data = probe_input()
            (directory / "probe-input.tsv").write_bytes(data)
            report["log_paths"]["probe_input"] = str(directory / "probe-input.tsv")
            rust = _record(directory, report, "rust-run", [str(binary)], timeout, root, data)
            report["rust_output_sha256"] = sha256(rust)
            report["log_paths"]["rust_output"] = report["processes"]["rust-run"]["stdout"]
            reference_body = native_body(expected)
            rust_body = geometry_body(rust, expected)
            if ([line.decode("ascii") for line in rust_body.splitlines()[:len(corpus.ROW_HEADERS)]]
                    != list(corpus.ROW_HEADERS)):
                raise parity.RunError("Rust probe output does not start with the pinned #row headers")
            comparison = compare_rows(reference_body, rust_body)
            report.update(comparison,
                          status="pass" if comparison["mismatch_count"] == 0 else "fail",
                          reason="all ordered native geometry rows match" if comparison["mismatch_count"] == 0
                          else "native geometry row mismatch")
        if sha256(jar.read_bytes()) != corpus.JAR_SHA:
            raise parity.RunError("client JAR changed during native geometry run")
    except (parity.RunError, OSError, ValueError, KeyError, TypeError,
            json.JSONDecodeError, subprocess.SubprocessError, RuntimeError) as error:
        report.update(status="error", reason=str(error))
    finally:
        if initial is not None:
            after = source_snapshot(root)
            report["source_hashes_after"] = after
            if after != initial:
                report.update(status="error", reason="tracked inputs/sources changed during entities-render parity run")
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
    report, path = run_entities_render(timeout=args.timeout)
    print(f"{report['status']}: {report['reason']}\nreport: {path}")
    if args.protocol:
        try:
            from entities_render_review import verify_report
        except ImportError:
            from tools.parity.entities_render_review import verify_report
        verify_report(path)
        print("saved entities-render report protocol: PASS")
    return parity.exit_code(report["status"], strict=True)


if __name__ == "__main__":
    raise SystemExit(main())
