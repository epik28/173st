"""Exact WORLDGEN-001 native chunk comparison. A missing Rust probe is never a pass."""

import argparse
from collections import Counter
from datetime import datetime, timezone
import json
from pathlib import Path
import shutil
import sys
import tempfile
import time
import tomllib
import zipfile

from run import ROOT, artifacts_root, exit_code, run_process, sha256

sys.path.insert(0, str(ROOT / "tools/oracle"))
import worldgen_corpus as wc

FIXTURES = Path("tests/fixtures/worldgen")
ORACLE = wc.ORACLE
CORPUS = Path("tools/oracle/worldgen_corpus.py")
PROBE = Path("crates/beta-core/examples/worldgen_probe.rs")
EXAMPLE = "worldgen_probe"
REQUIRED = ("git-revision", "git-dirty", "version-java", "version-javac", "version-rustc",
            "version-cargo", "java-build", "java-run", "java-repeat", "rust-build", "rust-run")
COMPARE_FIELDS = wc.ARRAY_ORDER + ("sha256",)


# One exception type across oracle/corpus/runner/review so strict parsers and
# their callers never disagree about what counts as a protocol violation.
WorldgenError = wc.WorldgenError


def parse_input(data):
    return wc.parse_input(data)


def parse_output(data, cases):
    return wc.parse_output(data, cases)


def parse_audit(raw):
    return wc.parse_audit(wc.normalize_audit(raw))


def jar_path(root=ROOT):
    local = root / "config/local.toml"
    if local.is_file():
        configured = tomllib.loads(local.read_text()).get("paths", {}).get("client_jar")
        if configured:
            candidate = (root / configured).resolve()
            if candidate.is_file() and sha256(candidate.read_bytes()) == wc.JAR_SHA:
                return candidate
            raise WorldgenError("configured client JAR is missing or hash differs")
    if wc.DEFAULT_JAR.is_file() and sha256(wc.DEFAULT_JAR.read_bytes()) == wc.JAR_SHA:
        return wc.DEFAULT_JAR.resolve()
    raise WorldgenError("pinned client JAR is unavailable")


def validate_audit(record, cases, output, jar, pinned):
    wc.validate_audit(record, cases, output, jar, pinned)
    wc.verify_output_against_audit(record, wc.parse_output(output, cases), cases)


def source_snapshot(root=ROOT):
    paths = {ORACLE, CORPUS, Path("tools/oracle/worldgen_check.py"), Path("tools/parity/worldgen_run.py"),
             Path("tools/parity/worldgen_review.py"), Path("tools/parity/run.py"),
             Path("tools/parity/verify_report.py"), Path("config/local.toml"), Path("Cargo.toml"),
             Path("Cargo.lock"), Path("rust-toolchain.toml")}
    for folder, pattern in (("crates", "*.rs"), ("crates", "Cargo.toml"),
                            (str(FIXTURES), "*"), ("tools/parity", "*.py")):
        paths.update(p.relative_to(root) for p in (root / folder).rglob(pattern) if p.is_file())
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in sorted(paths)}


def expected_commands(root, directory, jar):
    classes = directory / "classes"
    commands = {
        "git-revision": ["git", "rev-parse", "HEAD"],
        "git-dirty": ["git", "status", "--porcelain"],
        "java-build": ["javac", "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
                       "-cp", str(jar), "-d", str(classes), str(root / ORACLE)],
        "rust-build": ["cargo", "build", "--locked", "--offline", "-p", "beta-core",
                       "--example", EXAMPLE, "--message-format=json-render-diagnostics"],
        "rust-run": [str(directory / EXAMPLE)],
    }
    for tool in ("java", "javac", "rustc", "cargo"):
        commands["version-" + tool] = [tool, "-version" if tool in ("java", "javac") else "--version"]
    for label in ("java-run", "java-repeat"):
        commands[label] = ["java", "-XX:-UsePerfData", "-cp", os_pathsep(str(classes), str(jar)),
                           "WorldGenOracle", str(jar)]
    return commands


def os_pathsep(*parts):
    import os
    return os.pathsep.join(parts)


def compare(reference, actual, cases):
    left, right = parse_output(reference, cases), parse_output(actual, cases)
    mismatches, first = 0, None
    for case_id, seed, cx, cz in cases:
        for name in COMPARE_FIELDS:
            expected, observed = left[case_id][name], right[case_id][name]
            if expected != observed:
                mismatches += 1
                if first is None:
                    first = {"case": case_id, "seed": seed, "cx": cx, "cz": cz, "field": name,
                             "reference": expected[:80], "rust": observed[:80]}
    return {"mismatch_count": mismatches, "first_mismatch": first}


def run_worldgen_suite(root=ROOT, timeout=120, input_path=None):
    root = Path(root).resolve()
    parent = artifacts_root(root) / "parity/worldgen"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    path = directory / "report.json"
    started = time.monotonic()
    report = {
        "schema_version": 1, "suite": "worldgen", "status": "error",
        "reason": "comparison incomplete", "scenario": "custom" if input_path else "pinned",
        "scenario_id": "worldgen-bounded-terrain-v1", "scope": WORLDGEN_SCOPE,
        "processes": {}, "log_paths": {}, "mismatch_count": None, "first_mismatch": None,
        "source_hashes": source_snapshot(root), "started_at": datetime.now(timezone.utc).isoformat(),
        "reference_side": "original Beta 1.7.3 client JAR via reflection-only Java oracle",
        "reference_version": "Beta 1.7.3", "reference_jar_sha256": wc.JAR_SHA,
        "comparison_policy": "exact ordered lowercase ASCII TSV; raw IEEE-754 bits; no tolerance",
        "fixture_origin": "tools/oracle/worldgen_corpus.py --write, two byte-identical JVMs",
        "seed": "bounded set " + ",".join(str(value) for value in wc.SEEDS),
        "event_schedule": "one fresh world/climate/chunk pipeline per case; no populate",
    }
    commands = {}

    def execute(label, data=None, required=True):
        process = run_process(commands[label], cwd=root, directory=directory, label=label,
                              timeout=timeout, input_data=data)
        report["processes"][label] = process
        report["log_paths"][label] = {key: process[key] for key in ("stdout", "stderr")}
        if process["error"] or process["returncode"] != 0:
            if required:
                raise WorldgenError(f"{label}: {process['error'] or 'exit ' + str(process['returncode'])}")
        return Path(process["stdout"]).read_bytes()

    try:
        jar = jar_path(root)
        if sha256(jar.read_bytes()) != wc.JAR_SHA:
            raise WorldgenError("original JAR hash changed before run")
        commands.update(expected_commands(root, directory, jar))
        pinned = json.loads((root / FIXTURES / "summary.json").read_text())
        if pinned.get("jar_sha256") != wc.JAR_SHA or pinned.get("class_sha256") != wc.native_hashes(jar):
            raise WorldgenError("pinned native identity differs from configured JAR")
        data = Path(input_path).read_bytes() if input_path else (root / FIXTURES / "input.tsv").read_bytes()
        cases = parse_input(data)
        (directory / "input.tsv").write_bytes(data)
        report.update(jar_path=str(jar), input_sha256=sha256(data), case_count=len(cases),
                      operation_counts=dict(Counter("worldgen" for _ in cases)))
        report["rust_revision"] = execute("git-revision").decode().strip()
        report["rust_dirty"] = bool(execute("git-dirty"))
        report["runtime_versions"] = {}
        for tool in ("java", "javac", "rustc", "cargo"):
            versions = execute("version-" + tool)
            process = report["processes"]["version-" + tool]
            report["runtime_versions"][tool] = (versions + Path(process["stderr"]).read_bytes()).decode().strip()
        (directory / "classes").mkdir()
        execute("java-build")
        report["adapter_class_hashes"] = {
            str(p.relative_to(directory / "classes")): sha256(p.read_bytes())
            for p in (directory / "classes").rglob("*.class")}
        outputs, audits = [], []
        for label in ("java-run", "java-repeat"):
            output = execute(label, data)
            parse_output(output, cases)
            audit = parse_audit(Path(report["processes"][label]["stderr"]).read_bytes())
            validate_audit(audit, cases, output, jar, pinned)
            outputs.append(output)
            audits.append(audit)
        if outputs[0] != outputs[1] or audits[0] != audits[1]:
            raise WorldgenError("native outputs or audits are not repeatable")
        if not input_path and outputs[0] != (root / FIXTURES / "native.tsv").read_bytes():
            raise WorldgenError("native output differs from committed fixture")
        report["reference_output_sha256"] = sha256(outputs[0])
        if not (root / PROBE).is_file():
            report.update(status="not_implemented",
                          reason="Rust worldgen_probe missing; native comparison executed twice")
        else:
            records = [json.loads(row) for row in execute("rust-build").splitlines()]
            binaries = [Path(record["executable"]) for record in records
                        if record.get("reason") == "compiler-artifact"
                        and record.get("target", {}).get("name") == EXAMPLE
                        and record.get("executable")]
            if len(binaries) != 1:
                raise WorldgenError("cargo did not identify exactly one worldgen probe")
            shutil.copy2(binaries[0], directory / EXAMPLE)
            report["rust_binary_sha256"] = sha256((directory / EXAMPLE).read_bytes())
            actual = execute("rust-run", data)
            report["rust_output_sha256"] = sha256(actual)
            report.update(compare(outputs[0], actual, cases))
            report.update(status="fail" if report["mismatch_count"] else "pass",
                          reason="worldgen mismatch" if report["mismatch_count"]
                          else "all native chunk fields match exactly")
        if sha256(jar.read_bytes()) != report["reference_jar_sha256"]:
            raise WorldgenError("original JAR hash changed during run")
    except (OSError, ValueError, KeyError, TypeError, zipfile.BadZipFile) as error:
        report.update(status="error", reason=str(error))
    finally:
        report["source_hashes_after"] = source_snapshot(root)
        if report["source_hashes"] != report["source_hashes_after"]:
            report.update(status="error", reason="source inputs changed during run")
        for relative, digest in report["source_hashes"].items():
            if digest is not None:
                destination = directory / "sources" / relative
                destination.parent.mkdir(parents=True, exist_ok=True)
                destination.write_bytes((root / relative).read_bytes())
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    return report, path


WORLDGEN_SCOPE = ("bounded normal-world terrain: block IDs, packed metadata, height map, "
                  "biome IDs/names, raw climate f64 bits and native uf octave arrays; "
                  "no population, ores, structures, entities or persistence")

EXT_FIXTURES = Path("tests/fixtures/worldgen_ext")
EXT_ORACLE = wc.EXT_ORACLE
EXT_SCOPE = ("bounded LargeBiomes terrain (xa.a(1)=ay, ay.b()=jd): block IDs, packed metadata, "
             "height map, biome IDs/names, raw climate f64 bits and native uf octave arrays; "
             "no population, ores, structures, entities or persistence; Flat is absent in "
             "Beta 1.7.3 and is recorded as an unsupported determination")


def ext_source_snapshot(root=ROOT):
    paths = {ORACLE, EXT_ORACLE, CORPUS, Path("tools/parity/worldgen_run.py"),
             Path("tools/parity/run.py"), Path("tools/parity/verify_report.py"),
             Path("config/local.toml"), Path("Cargo.toml"), Path("Cargo.lock"),
             Path("rust-toolchain.toml")}
    for folder, pattern in (("crates", "*.rs"), ("crates", "Cargo.toml"),
                            (str(EXT_FIXTURES), "*"), ("tools/parity", "*.py")):
        paths.update(p.relative_to(root) for p in (root / folder).rglob(pattern) if p.is_file())
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in sorted(paths)}


def expected_ext_commands(root, directory, jar):
    classes = directory / "classes"
    commands = {
        "git-revision": ["git", "rev-parse", "HEAD"],
        "git-dirty": ["git", "status", "--porcelain"],
        "java-build": ["javac", "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
                       "-cp", str(jar), "-d", str(classes), str(root / ORACLE),
                       str(root / EXT_ORACLE)],
        "rust-build": ["cargo", "build", "--locked", "--offline", "-p", "beta-core",
                       "--example", EXAMPLE, "--message-format=json-render-diagnostics"],
        "rust-run": [str(directory / EXAMPLE)],
    }
    for tool in ("java", "javac", "rustc", "cargo"):
        commands["version-" + tool] = [tool, "-version" if tool in ("java", "javac") else "--version"]
    for label in ("java-run", "java-repeat"):
        commands[label] = ["java", "-XX:-UsePerfData", "-cp", os_pathsep(str(classes), str(jar)),
                           "WorldGenExtOracle", str(jar), "large"]
    return commands


def compare_ext(reference, actual, cases):
    left = wc.parse_ext_output(reference, cases)
    try:
        right = wc.parse_ext_output(actual, cases)
    except WorldgenError as error:
        return {"mismatch_count": 1,
                "first_mismatch": {"case": None, "field": "document", "error": str(error)}}
    mismatches, first = 0, None
    for case_id, seed, cx, cz in cases:
        for name in COMPARE_FIELDS:
            expected, observed = left[case_id][name], right[case_id][name]
            if expected != observed:
                mismatches += 1
                if first is None:
                    first = {"case": case_id, "seed": seed, "cx": cx, "cz": cz, "field": name,
                             "reference": expected[:80], "rust": observed[:80]}
    return {"mismatch_count": mismatches, "first_mismatch": first}


def run_worldgen_ext_suite(root=ROOT, timeout=120, input_path=None):
    root = Path(root).resolve()
    parent = artifacts_root(root) / "parity/worldgen-ext"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    path = directory / "report.json"
    started = time.monotonic()
    report = {
        "schema_version": 1, "suite": "worldgen-ext", "status": "error",
        "reason": "comparison incomplete", "scenario": "custom" if input_path else "pinned",
        "scenario_id": "worldgen-ext-large-biomes-v1", "scope": EXT_SCOPE,
        "processes": {}, "log_paths": {}, "mismatch_count": None, "first_mismatch": None,
        "source_hashes": ext_source_snapshot(root),
        "started_at": datetime.now(timezone.utc).isoformat(),
        "reference_side": "original Beta 1.7.3 client JAR via reflection-only Java oracle",
        "reference_version": "Beta 1.7.3", "reference_jar_sha256": wc.JAR_SHA,
        "comparison_policy": "exact ordered lowercase ASCII TSV; raw IEEE-754 bits; no tolerance",
        "fixture_origin": "tools/oracle/worldgen_corpus.py --ext --write, two byte-identical JVMs",
        "seed": "bounded set " + ",".join(str(value) for value in wc.SEEDS),
        "event_schedule": "one fresh LargeBiomes world/climate/chunk pipeline per case; no populate",
    }
    commands = {}

    def execute(label, data=None, required=True):
        process = run_process(commands[label], cwd=root, directory=directory, label=label,
                              timeout=timeout, input_data=data)
        report["processes"][label] = process
        report["log_paths"][label] = {key: process[key] for key in ("stdout", "stderr")}
        if process["error"] or process["returncode"] != 0:
            if required:
                raise WorldgenError(f"{label}: {process['error'] or 'exit ' + str(process['returncode'])}")
        return Path(process["stdout"]).read_bytes()

    try:
        jar = jar_path(root)
        if sha256(jar.read_bytes()) != wc.JAR_SHA:
            raise WorldgenError("original JAR hash changed before run")
        commands.update(expected_ext_commands(root, directory, jar))
        pinned = json.loads((root / EXT_FIXTURES / "summary.json").read_text())
        if pinned.get("jar_sha256") != wc.JAR_SHA \
                or pinned.get("class_sha256") != wc.native_hashes(jar):
            raise WorldgenError("pinned ext native identity differs from configured JAR")
        fixture_data = (root / EXT_FIXTURES / "input.tsv").read_bytes()
        data = Path(input_path).read_bytes() if input_path else fixture_data
        if data != fixture_data:
            raise WorldgenError("WORLDGEN-EXT input must be the canonical seed/chunk document")
        cases = wc.parse_ext_input(data)
        (directory / "input.tsv").write_bytes(data)
        report.update(jar_path=str(jar), input_sha256=sha256(data), case_count=len(cases),
                      operation_counts=dict(Counter("worldgen-ext" for _ in cases)))
        report["rust_revision"] = execute("git-revision").decode().strip()
        report["rust_dirty"] = bool(execute("git-dirty"))
        report["runtime_versions"] = {}
        for tool in ("java", "javac", "rustc", "cargo"):
            versions = execute("version-" + tool)
            process = report["processes"]["version-" + tool]
            report["runtime_versions"][tool] = (
                versions + Path(process["stderr"]).read_bytes()).decode().strip()
        (directory / "classes").mkdir()
        execute("java-build")
        report["adapter_class_hashes"] = {
            str(p.relative_to(directory / "classes")): sha256(p.read_bytes())
            for p in (directory / "classes").rglob("*.class")}
        outputs, audits = [], []
        for label in ("java-run", "java-repeat"):
            output = execute(label, data)
            wc.parse_ext_output(output, cases)
            audit = wc.parse_ext_audit(wc.normalize_audit(
                Path(report["processes"][label]["stderr"]).read_bytes()))
            wc.ext_validate_audit(audit, cases, output, jar, pinned)
            outputs.append(output)
            audits.append(audit)
        if outputs[0] != outputs[1] or audits[0] != audits[1]:
            raise WorldgenError("ext native outputs or audits are not repeatable")
        if not input_path and outputs[0] != (root / EXT_FIXTURES / "native.tsv").read_bytes():
            raise WorldgenError("ext native output differs from committed fixture")
        report["reference_output_sha256"] = sha256(outputs[0])
        if not (root / PROBE).is_file():
            report.update(status="not_implemented",
                          reason="Rust worldgen_probe missing; native ext comparison executed twice")
        else:
            records = [json.loads(row) for row in execute("rust-build").splitlines()]
            binaries = [Path(record["executable"]) for record in records
                        if record.get("reason") == "compiler-artifact"
                        and record.get("target", {}).get("name") == EXAMPLE
                        and record.get("executable")]
            if len(binaries) != 1:
                raise WorldgenError("cargo did not identify exactly one worldgen probe")
            shutil.copy2(binaries[0], directory / EXAMPLE)
            report["rust_binary_sha256"] = sha256((directory / EXAMPLE).read_bytes())
            actual = execute("rust-run", data, required=False)
            probe = report["processes"]["rust-run"]
            if probe["error"] or probe["returncode"] != 0:
                report.update(status="not_implemented",
                              reason="Rust worldgen_probe rejected the WORLDGEN-EXT document; "
                                     "large-biomes mode is not implemented")
            else:
                report["rust_output_sha256"] = sha256(actual)
                report.update(compare_ext(outputs[0], actual, cases))
                report.update(status="fail" if report["mismatch_count"] else "pass",
                              reason="worldgen-ext mismatch" if report["mismatch_count"]
                              else "all native LargeBiomes chunk fields match exactly")
        if sha256(jar.read_bytes()) != report["reference_jar_sha256"]:
            raise WorldgenError("original JAR hash changed during run")
    except (OSError, ValueError, KeyError, TypeError, zipfile.BadZipFile) as error:
        report.update(status="error", reason=str(error))
    finally:
        report["source_hashes_after"] = ext_source_snapshot(root)
        if report["source_hashes"] != report["source_hashes_after"]:
            report.update(status="error", reason="source inputs changed during run")
        for relative, digest in report["source_hashes"].items():
            if digest is not None:
                destination = directory / "sources" / relative
                destination.parent.mkdir(parents=True, exist_ok=True)
                destination.write_bytes((root / relative).read_bytes())
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    return report, path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path)
    parser.add_argument("--ext", action="store_true", help="WORLDGEN-EXT-001 LargeBiomes suite")
    parser.add_argument("--timeout", type=float, default=120)
    parser.add_argument("--strict", action="store_true")
    args = parser.parse_args()
    if not 0 < args.timeout < float("inf"):
        parser.error("timeout must be finite and positive")
    if args.ext:
        report, path = run_worldgen_ext_suite(timeout=args.timeout, input_path=args.input)
    else:
        report, path = run_worldgen_suite(timeout=args.timeout, input_path=args.input)
    print(f"{report['status']}: {report['reason']}\nreport: {path}")
    return exit_code(report["status"], args.strict)


if __name__ == "__main__":
    raise SystemExit(main())
