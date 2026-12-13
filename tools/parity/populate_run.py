"""Exact POPULATE-001 native population comparison. A missing Rust probe is never a pass."""

import argparse
from collections import Counter
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import time
import tomllib
import zipfile

from run import ROOT, artifacts_root, exit_code, run_process, sha256

sys.path.insert(0, str(ROOT / "tools/oracle"))
import populate_corpus as pc

FIXTURES = Path("tests/fixtures/populate")
ORACLE = pc.ORACLE
STUBS = pc.STUBS
CORPUS = Path("tools/oracle/populate_corpus.py")
PROBE = Path("crates/beta-core/examples/populate_probe.rs")
EXAMPLE = "populate_probe"
REQUIRED = ("git-revision", "git-dirty", "version-java", "version-javac", "version-rustc",
            "version-cargo", "java-build", "java-run", "java-repeat", "rust-build", "rust-run")
GROUPS = ("neighbors", "features", "rng", "cells", "markers")


# One exception type across oracle/corpus/runner/review so strict parsers and
# their callers never disagree about what counts as a protocol violation.
PopulateError = pc.PopulateError


def parse_input(data):
    return pc.parse_input(data)


def parse_output(data, cases):
    return pc.parse_output(data, cases)


def parse_audit(raw):
    return pc.parse_audit(pc.normalize_audit(raw))


def jar_path(root=ROOT):
    local = root / "config/local.toml"
    if local.is_file():
        configured = tomllib.loads(local.read_text()).get("paths", {}).get("client_jar")
        if configured:
            candidate = (root / configured).resolve()
            if candidate.is_file() and sha256(candidate.read_bytes()) == pc.JAR_SHA:
                return candidate
            raise PopulateError("configured client JAR is missing or hash differs")
    if pc.DEFAULT_JAR.is_file() and sha256(pc.DEFAULT_JAR.read_bytes()) == pc.JAR_SHA:
        return pc.DEFAULT_JAR.resolve()
    raise PopulateError("pinned client JAR is unavailable")


def validate_audit(audit, cases, output, jar, pinned):
    pc.validate_audit(audit, cases, output, jar, pinned)


def source_snapshot(root=ROOT):
    paths = {ORACLE, CORPUS, Path("tools/parity/populate_run.py"), Path("tools/parity/populate_review.py"),
             Path("tools/parity/run.py"), Path("tools/parity/verify_report.py"),
             Path("config/local.toml"), Path("Cargo.toml"), Path("Cargo.lock"), Path("rust-toolchain.toml")}
    for folder, pattern in (("crates", "*.rs"), ("crates", "Cargo.toml"),
                            (str(STUBS), "*.java"), (str(FIXTURES), "*"), ("tools/parity", "*.py")):
        paths.update(p.relative_to(root) for p in (root / folder).rglob(pattern) if p.is_file())
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in sorted(paths)}


def expected_commands(root, directory, jar):
    classes = directory / "classes"
    stubs = [str(path) for path in sorted((root / STUBS).glob("*.java"))]
    commands = {
        "git-revision": ["git", "rev-parse", "HEAD"],
        "git-dirty": ["git", "status", "--porcelain"],
        "java-build": ["javac", "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
                       "-cp", str(jar), "-d", str(classes), str(root / ORACLE)] + stubs,
        "rust-build": ["cargo", "build", "--locked", "--offline", "-p", "beta-core",
                       "--example", EXAMPLE, "--message-format=json-render-diagnostics"],
        "rust-run": [str(directory / EXAMPLE)],
    }
    for tool in ("java", "javac", "rustc", "cargo"):
        commands["version-" + tool] = [tool, "-version" if tool in ("java", "javac") else "--version"]
    for label in ("java-run", "java-repeat"):
        commands[label] = ["java", "-XX:-UsePerfData", "-cp", os.pathsep.join((str(classes), str(jar))),
                           "PopulateOracle", str(jar)]
    return commands


def compare(reference, actual, cases):
    left, right = parse_output(reference, cases), parse_output(actual, cases)
    mismatches, first = 0, None
    for expected, observed in zip(left, right):
        if expected["id"] != observed["id"]:
            raise PopulateError("Rust output case order differs")
        for group in GROUPS:
            if expected[group] != observed[group]:
                mismatches += 1
                if first is None:
                    first = {"case": expected["id"], "group": group,
                             "reference": str(expected[group][:1])[:120],
                             "rust": str(observed[group][:1])[:120]}
        for key in ("chunk_sha256", "base", "callers"):
            if expected[key] != observed[key]:
                mismatches += 1
                if first is None:
                    first = {"case": expected["id"], "group": key,
                             "reference": str(expected[key])[:120], "rust": str(observed[key])[:120]}
    return {"mismatch_count": mismatches, "first_mismatch": first}


def run_populate_suite(root=ROOT, timeout=240, input_path=None):
    root = Path(root).resolve()
    parent = artifacts_root(root) / "parity/populate"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    path = directory / "report.json"
    started = time.monotonic()
    report = {
        "schema_version": 1, "suite": "populate", "status": "error",
        "reason": "comparison incomplete", "scenario": "custom" if input_path else "pinned",
        "scenario_id": "populate-bounded-native-v1", "scope": POPULATE_SCOPE,
        "processes": {}, "log_paths": {}, "mismatch_count": None, "first_mismatch": None,
        "source_hashes": source_snapshot(root), "started_at": datetime.now(timezone.utc).isoformat(),
        "reference_side": "original Beta 1.7.3 client JAR via reflection-only Java oracle",
        "reference_version": "Beta 1.7.3", "reference_jar_sha256": pc.JAR_SHA,
        "comparison_policy": "exact ordered tagged TSV; raw IEEE-754 bits for doubles/floats; no tolerance",
        "fixture_origin": "tools/oracle/populate_corpus.py --write, two byte-identical JVMs",
        "seed": "bounded set " + ",".join(str(value) for value in pc.SEEDS) + "; hell seed " + str(pc.HELL_SEED),
        "event_schedule": "one fresh world/base-chunk/population call per case; 2 loaded empty neighbors",
    }
    commands = {}

    def execute(label, data=None, required=True):
        process = run_process(commands[label], cwd=root, directory=directory, label=label,
                              timeout=timeout, input_data=data)
        report["processes"][label] = process
        report["log_paths"][label] = {key: process[key] for key in ("stdout", "stderr")}
        if process["error"] or process["returncode"] != 0:
            if required:
                raise PopulateError(f"{label}: {process['error'] or 'exit ' + str(process['returncode'])}")
        return Path(process["stdout"]).read_bytes()

    try:
        jar = jar_path(root)
        if sha256(jar.read_bytes()) != pc.JAR_SHA:
            raise PopulateError("original JAR hash changed before run")
        commands.update(expected_commands(root, directory, jar))
        pinned = json.loads((root / FIXTURES / "summary.json").read_text())
        if pinned.get("jar_sha256") != pc.JAR_SHA or pinned.get("class_sha256") != pc.native_hashes(jar):
            raise PopulateError("pinned native identity differs from configured JAR")
        data = Path(input_path).read_bytes() if input_path else (root / FIXTURES / "input.tsv").read_bytes()
        cases = parse_input(data)
        (directory / "input.tsv").write_bytes(data)
        report.update(jar_path=str(jar), input_sha256=sha256(data), case_count=len(cases),
                      operation_counts=dict(Counter(case["kind"] for case in cases)))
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
            parsed = parse_output(output, cases)
            audit = parse_audit(Path(report["processes"][label]["stderr"]).read_bytes())
            validate_audit(audit, cases, output, jar, pinned)
            outputs.append(output)
            audits.append(audit)
            report["feature_count"] = sum(len(record["features"]) for record in parsed)
            report["rng_draw_count"] = sum(len(record["rng"]) for record in parsed)
            report["cell_count"] = sum(len(record["cells"]) for record in parsed)
            report["marker_count"] = sum(len(record["markers"]) for record in parsed)
        if outputs[0] != outputs[1] or audits[0] != audits[1]:
            raise PopulateError("native outputs or audits are not repeatable")
        if not input_path and outputs[0] != (root / FIXTURES / "native.tsv").read_bytes():
            raise PopulateError("native output differs from committed fixture")
        report["reference_output_sha256"] = sha256(outputs[0])
        if not (root / PROBE).is_file():
            report.update(status="not_implemented",
                          reason="Rust populate_probe missing; native comparison executed twice")
        else:
            records = [json.loads(row) for row in execute("rust-build").splitlines()]
            binaries = [Path(record["executable"]) for record in records
                        if record.get("reason") == "compiler-artifact"
                        and record.get("target", {}).get("name") == EXAMPLE
                        and record.get("executable")]
            if len(binaries) != 1:
                raise PopulateError("cargo did not identify exactly one populate probe")
            shutil.copy2(binaries[0], directory / EXAMPLE)
            report["rust_binary_sha256"] = sha256((directory / EXAMPLE).read_bytes())
            actual = execute("rust-run", data)
            report["rust_output_sha256"] = sha256(actual)
            report.update(compare(outputs[0], actual, cases))
            report.update(status="fail" if report["mismatch_count"] else "pass",
                          reason="populate mismatch" if report["mismatch_count"]
                          else "all native population rows match exactly")
        if sha256(jar.read_bytes()) != report["reference_jar_sha256"]:
            raise PopulateError("original JAR hash changed during run")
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


POPULATE_SCOPE = ("bounded native chunk population on a pre-generated base chunk with two loaded empty "
                  "neighbors: ordered feature attempts, RNG draws, changed cells, final center chunk "
                  "hashes and entity/tile markers; no streaming, save, ticks, mob spawning or NBT payload")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path)
    parser.add_argument("--timeout", type=float, default=240)
    parser.add_argument("--strict", action="store_true")
    args = parser.parse_args()
    if not 0 < args.timeout < float("inf"):
        parser.error("timeout must be finite and positive")
    report, path = run_populate_suite(timeout=args.timeout, input_path=args.input)
    print(f"{report['status']}: {report['reason']}\nreport: {path}")
    return exit_code(report["status"], args.strict)


if __name__ == "__main__":
    raise SystemExit(main())
