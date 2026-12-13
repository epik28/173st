"""Strict native dimensions parity runner (DIMENSIONS-001-C01).

The Rust probe contract for A01: read tests/fixtures/dimensions/input.tsv on
stdin and print the concatenation portal-native.tsv + transport-native.tsv +
weather-multi-native.tsv byte for byte. Without the probe this runner is
honestly not_implemented (never pass); the native side always runs twice.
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
    from tools.oracle import dimensions_corpus
except ImportError:
    sys.path.insert(0, str(parity.ROOT / "tools/oracle"))
    import dimensions_corpus

ROOT = parity.ROOT
FIXTURE_DIR = Path("tests/fixtures/dimensions")
INPUT = FIXTURE_DIR / "input.tsv"
AUDIT = FIXTURE_DIR / "audit.json"
PROVENANCE = FIXTURE_DIR / "provenance.json"
PORTAL_SOURCE = Path("tools/oracle/src/DimensionsPortalOracle.java")
TRANSPORT_SOURCE = Path("tools/oracle/src/DimensionsTransportOracle.java")
WEATHER_SOURCE = Path("tools/oracle/src/WeatherNativeOracle.java")
LIGHT_SOURCE = Path("tools/oracle/src/LightUpdateOracle.java")
CORPUS = Path("tools/oracle/dimensions_corpus.py")
PROBE = Path("crates/beta-core/examples/dimensions_probe.rs")
ORACLES = ("portal", "transport", "weather-multi")
NATIVE_FILES = {"portal": FIXTURE_DIR / "portal-native.tsv",
                "transport": FIXTURE_DIR / "transport-native.tsv",
                "weather-multi": FIXTURE_DIR / "weather-multi-native.tsv"}


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def source_snapshot(root):
    paths = {INPUT, AUDIT, PROVENANCE, PORTAL_SOURCE, TRANSPORT_SOURCE, WEATHER_SOURCE, LIGHT_SOURCE,
             CORPUS, Path("tools/parity/run.py"), Path("tools/parity/dimensions_run.py"),
             Path("tools/parity/dimensions_review.py"), Path("tools/parity/verify_report.py"),
             Path("config/local.toml"), Path("Cargo.toml"), Path("Cargo.lock"),
             Path("rust-toolchain.toml"), PROBE,
             Path("tests/fixtures/weather_tick/native.tsv"),
             Path("tests/fixtures/weather_tick/query-native.tsv")}
    paths.update(path.relative_to(root) for path in (root / FIXTURE_DIR).glob("*"))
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


def _native_run(directory, report, root, jar, oracle, source, main_class, release8, timeout, expected, manifest):
    outputs = []
    for name in ("run", "repeat"):
        label = f"{oracle}-{name}"
        class_dir = directory / label / "classes"
        class_dir.mkdir(parents=True)
        files = [root / source] if oracle != "weather-multi" else [root / WEATHER_SOURCE, root / LIGHT_SOURCE]
        javac_cmd = ["javac"]
        if release8:
            javac_cmd += ["--release", "8", "-Xlint:-options"]
        javac_cmd += ["-encoding", "UTF-8", "-cp", str(jar), "-d", str(class_dir)] + [str(f) for f in files]
        _record(directory, report, label + "-javac", javac_cmd, min(timeout, 180), root)
        if report["processes"][label + "-javac"]["returncode"] != 0:
            raise parity.RunError(f"{label}-javac failed")
        extra = ["multi"] if oracle == "weather-multi" else []
        native_label = label + "-native"
        output = _record(directory, report, native_label,
                         ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
                          str(class_dir) + os.pathsep + str(jar), main_class, str(jar)] + extra,
                         timeout, root)
        if report["processes"][native_label]["returncode"] != 0:
            raise parity.RunError(f"{native_label} failed")
        if oracle in ("portal", "transport"):
            stderr = Path(report["processes"][native_label]["stderr"]).read_bytes()
            normalized = dimensions_corpus.normalize_audit(stderr)
            audit = dimensions_corpus.audit_fields(normalized, dimensions_corpus.PORTAL_AUDIT_HEADER
                                                   if oracle == "portal" else dimensions_corpus.TRANSPORT_AUDIT_HEADER)
            dimensions_corpus.validate_audit(audit, jar, expected, oracle)
            if normalized.decode("ascii").rstrip("\n") != manifest["native_audit"][oracle]:
                raise parity.RunError(f"{label}: native audit differs from committed manifest")
        if output != expected:
            raise parity.RunError(f"{label}: native output differs from committed fixture")
        saved = directory / f"{native_label}.tsv"
        saved.write_bytes(output)
        report["log_paths"][native_label + "_output"] = str(saved)
        outputs.append(output)
    if outputs[0] != outputs[1]:
        raise parity.RunError(oracle + " native repeats are not byte-identical")
    return outputs[0]


def run_dimensions(root=ROOT, timeout=180):
    parent = parity.artifacts_root(root) / "parity/dimensions"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    report_path = directory / "report.json"
    report = {
        "schema_version": 1, "suite": "dimensions",
        "scenario_id": "DIMENSIONS-001-dimensions-native",
        "repository_root": str(root.resolve()),
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "error", "reason": "comparison not completed",
        "reference_side": "Pinned Beta 1.7.3 xa/fd/ak/ye/ur/fz/yl/pc portal, travel and transport methods",
        "reference_jar_path": None, "reference_jar_sha256": None,
        "reference_class_sha256": {}, "native_audit": {},
        "rust_revision": None, "rust_dirty": None, "rust_binary_sha256": None,
        "source_hashes": {}, "source_hashes_after": {},
        "input_sha256": None, "expected_fixture_sha256": None,
        "reference_output_sha256": {}, "rust_output_sha256": None,
        "case_count": 0, "case_counts": {}, "row_counts": {},
        "mismatch_count": None, "first_mismatch": None,
        "duration_ms": None, "processes": {},
        "log_paths": {"report": str(report_path)},
        "platform": platform.platform(),
        "comparison_policy": "exact ordered native TSV (portal+transport+weather-multi); no tolerance, no normalization",
        "scope": "portal activation/destruction/contact, 8:1 travel with real ur/fd(fd,xa), boat/minecart ticks on synthetic one-chunk worlds; scale is bytecode-derived (Minecraft.m not executed)",
    }
    initial, jar = None, None
    started = time.monotonic()
    try:
        paths = tomllib.loads((root / "config/local.toml").read_text())["paths"]
        jar = (root / paths["client_jar"]).resolve(strict=True)
        if sha256(jar.read_bytes()) != dimensions_corpus.JAR_SHA:
            raise parity.RunError("configured client JAR SHA-256 differs from pinned Beta 1.7.3")
        report.update(reference_jar_path=str(jar), reference_jar_sha256=dimensions_corpus.JAR_SHA)
        initial = source_snapshot(root)
        report["source_hashes"] = initial
        expected = {oracle: (root / NATIVE_FILES[oracle]).read_bytes() for oracle in ORACLES}
        manifest = json.loads((root / AUDIT).read_text(encoding="utf-8"))
        input_data = (root / INPUT).read_bytes()
        cases, _, _, _ = dimensions_corpus.check_fixtures(root)
        if (manifest.get("jar_sha256") != dimensions_corpus.JAR_SHA
                or manifest.get("input_sha256") != sha256(input_data)
                or manifest.get("native_tsv_sha256") != {o: sha256(expected[o]) for o in ORACLES}
                or manifest.get("class_sha256") != dimensions_corpus.class_hashes(jar)
                or manifest.get("jvm_runs") != 2
                or manifest.get("outputs_identical") is not True):
            raise parity.RunError("C01 audit pins differ from the committed fixtures")
        report.update(input_sha256=sha256(input_data),
                      expected_fixture_sha256={o: sha256(expected[o]) for o in ORACLES},
                      case_count=len(cases),
                      case_counts=manifest["case_counts"],
                      row_counts=manifest["row_counts"])
        (directory / "input.tsv").write_bytes(input_data)
        for oracle in ORACLES:
            (directory / f"expected-{oracle}.tsv").write_bytes(expected[oracle])
            report["log_paths"][f"expected_{oracle}"] = str(directory / f"expected-{oracle}.tsv")

        load = {"portal": (PORTAL_SOURCE, "DimensionsPortalOracle", True),
                "transport": (TRANSPORT_SOURCE, "DimensionsTransportOracle", True),
                "weather-multi": (WEATHER_SOURCE, "WeatherNativeOracle", False)}
        outputs = {}
        for oracle in ORACLES:
            source, main_class, release8 = load[oracle]
            outputs[oracle] = _native_run(directory, report, root, jar, oracle, source, main_class,
                                          release8, timeout, expected[oracle], manifest)
        # Existing single-tick weather mode must remain byte-identical to its frozen fixture.
        default_out = _record(directory, report, "weather-default-native",
                              ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
                               str(directory / "weather-multi-run" / "classes") + os.pathsep + str(jar),
                               "WeatherNativeOracle", str(jar)], timeout, root)
        existing_weather = (root / "tests/fixtures/weather_tick/native.tsv").read_bytes()
        if default_out != existing_weather:
            raise parity.RunError("weather default mode differs from the existing frozen fixture")
        report.update(reference_output_sha256={o: sha256(outputs[o]) for o in ORACLES},
                      reference_class_sha256=manifest["class_sha256"],
                      native_audit={
                          "method_descriptors": manifest["method_descriptors"],
                          "invocation_counts": manifest["invocation_counts"],
                          "native_world_constructors": 0,
                          "save_access": False,
                          "jvm_runs": 2,
                          "repeatable": True,
                          "weather_default_unchanged": True,
                      })

        reference_concat = b"".join(outputs[o] for o in ORACLES)
        if not (root / PROBE).is_file():
            report.update(status="not_implemented",
                          reason="Rust dimensions_probe source is absent; native C01 oracles ran twice")
        else:
            report["rust_revision"] = _record(directory, report, "git-revision",
                                              ["git", "rev-parse", "HEAD"], timeout, root).decode().strip()
            dirty = _record(directory, report, "git-dirty", ["git", "status", "--porcelain"], timeout, root)
            report["rust_dirty"] = bool(dirty.strip())
            build = _record(directory, report, "rust-build",
                            ["cargo", "build", "--locked", "--offline", "-p", "beta-core",
                             "--example", "dimensions_probe", "--message-format=json-render-diagnostics"],
                            timeout, root)
            binaries = [Path(obj["executable"]) for line in build.splitlines()
                        if (obj := json.loads(line)).get("reason") == "compiler-artifact"
                        and obj.get("target", {}).get("name") == "dimensions_probe" and obj.get("executable")]
            if len(binaries) != 1:
                raise parity.RunError("cargo did not identify exactly one dimensions_probe executable")
            binary = directory / "dimensions_probe"
            shutil.copy2(binaries[0], binary)
            report["rust_binary_sha256"] = sha256(binary.read_bytes())
            report["log_paths"]["rust_binary"] = str(binary)
            rust = _record(directory, report, "rust-run", [str(binary)], timeout, root, input_data)
            report["rust_output_sha256"] = sha256(rust)
            report["log_paths"]["rust_output"] = report["processes"]["rust-run"]["stdout"]
            comparison = compare_rows(reference_concat, rust)
            report.update(comparison,
                          status="pass" if comparison["mismatch_count"] == 0 else "fail",
                          reason="all ordered native dimensions rows match" if comparison["mismatch_count"] == 0
                          else "native dimensions row mismatch")
        if sha256(jar.read_bytes()) != dimensions_corpus.JAR_SHA:
            raise parity.RunError("client JAR changed during native dimensions run")
    except (parity.RunError, OSError, ValueError, KeyError, TypeError,
            json.JSONDecodeError, subprocess.SubprocessError, RuntimeError) as error:
        # corpus errors kept short; details are in the report reason
        report.update(status="error", reason=str(error)[:2000])
    finally:
        if initial is not None:
            after = source_snapshot(root)
            report["source_hashes_after"] = after
            if after != initial:
                report.update(status="error", reason="tracked inputs/sources changed during dimensions parity run")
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
    report, path = run_dimensions(timeout=args.timeout)
    print(f"{report['status']}: {report['reason']}\nreport: {path}")
    if args.protocol:
        try:
            from dimensions_review import verify_report
        except ImportError:
            from tools.parity.dimensions_review import verify_report
        verify_report(path, protocol=True)
        print("saved dimensions report protocol: PASS")
    return parity.exit_code(report["status"], strict=True)


if __name__ == "__main__":
    raise SystemExit(main())
