"""Strict native Nether parity runner (DIMENSIONS-003-C01).

The native side always runs the pinned Beta 1.7.3 oracle twice per document:
two chunk batches (25 + 5 chunk rows, the oracle's per-invocation limit) and one
`wd` facts document. A missing Rust probe is honestly `not_implemented` (never
`pass`), and `--strict` then exits nonzero.

Rust probe contract for A01 (`crates/beta-core/examples/worldgen_nether_probe.rs`):
read the strict 4-column TSV (case id, seed, cx, cz) on stdin and print, for each
case in input order, exactly the 13-column `chunk` row of the C01 fixture
(block ids, metadata, height, raw density f64 bits, p/q/r f64 bits, histogram;
no document headers and no `wd` row). The runner feeds it the same 25 + 5 batches.
"""
import argparse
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
import nether_corpus as nc

FIXTURES = nc.FIXTURE
ORACLE = nc.ORACLE
CORPUS = Path("tools/oracle/nether_corpus.py")
PROBE = Path("crates/beta-core/examples/worldgen_nether_probe.rs")
EXAMPLE = "worldgen_nether_probe"
SCENARIO = "DIMENSIONS-003-nether-native"
SCOPE = ("bounded Nether terrain from qn(wd): block ids, zero metadata, lm heightmap, "
         "id histogram, raw f64 density and p/q/r bits, plus wd provider facts; "
         "no populate, structures, entities, save, viewer or world files")


class NetherRunError(nc.NetherError):
    """Raised when a native or Rust side of the comparison cannot complete."""


def source_snapshot(root=ROOT):
    paths = {ORACLE, CORPUS, Path("tools/parity/nether_run.py"), Path("tools/parity/nether_review.py"),
             Path("tools/parity/run.py"), Path("tools/parity/verify_report.py"),
             Path("config/local.toml"), Path("Cargo.toml"), Path("Cargo.lock"),
             Path("rust-toolchain.toml"), PROBE}
    for folder, pattern in (("crates", "*.rs"), ("crates", "Cargo.toml"),
                            (str(FIXTURES), "*"), ("tools/parity", "*.py")):
        paths.update(path.relative_to(root) for path in (root / folder).rglob(pattern) if path.is_file())
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in sorted(paths)}


def chunk_rows_bytes(document):
    return "".join(line + "\n" for item in document["documents"] if item["kind"] == "chunks"
                   for line in item["lines"]).encode("ascii")


def expected_commands(root, directory, jar, batches):
    classes = directory / "classes"
    commands = {
        "git-revision": ["git", "rev-parse", "HEAD"],
        "git-dirty": ["git", "status", "--porcelain"],
        "java-build": ["javac", "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
                       "-cp", str(jar), "-d", str(classes), str(root / ORACLE)],
        "rust-build": ["cargo", "build", "--locked", "--offline", "-p", "beta-core",
                       "--example", EXAMPLE, "--message-format=json-render-diagnostics"],
    }
    for tool in ("java", "javac", "rustc", "cargo"):
        commands["version-" + tool] = [tool, "-version" if tool in ("java", "javac") else "--version"]
    for index in range(len(batches)):
        for repeat in ("run", "repeat"):
            commands[f"java-{repeat}-{index}"] = [
                "java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
                os.pathsep.join((str(classes), str(jar))), nc.MAIN_CLASS, str(jar)]
    for repeat in ("run", "repeat"):
        commands[f"java-{repeat}-wd"] = [
            "java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
            os.pathsep.join((str(classes), str(jar))), nc.MAIN_CLASS, str(jar), "wd"]
        for index in range(len(batches)):
            commands[f"rust-{repeat}-{index}"] = [str(directory / EXAMPLE)]
    return commands


def compare_rows(reference, actual):
    left, right = reference.splitlines(keepends=True), actual.splitlines(keepends=True)
    first, mismatches = None, 0
    for index in range(max(len(left), len(right))):
        expected = left[index] if index < len(left) else None
        observed = right[index] if index < len(right) else None
        if expected != observed:
            mismatches += 1
            if first is None:
                first = {"record": index,
                         "reference": None if expected is None else expected[:80].decode("ascii", "replace"),
                         "rust": None if observed is None else observed[:80].decode("ascii", "replace")}
    return {"mismatch_count": mismatches, "first_mismatch": first}


def run_nether(root=ROOT, timeout=180):
    root = Path(root).resolve()
    parent = artifacts_root(root) / "parity/nether"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    path = directory / "report.json"
    started = time.monotonic()
    report = {
        "schema_version": 1, "suite": "nether", "scenario_id": SCENARIO, "scope": SCOPE,
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "error", "reason": "comparison not completed",
        "reference_side": "Pinned Beta 1.7.3 wd/hd/kd/qn/pk/fv/uf/uu via DimensionsNetherOracle",
        "reference_version": "Beta 1.7.3", "reference_jar_sha256": nc.JAR_SHA,
        "reference_class_sha256": {}, "native_audit": {},
        "rust_revision": None, "rust_dirty": None, "rust_binary_sha256": None,
        "source_hashes": {}, "source_hashes_after": {},
        "input_sha256": None, "expected_fixture_sha256": {},
        "reference_output_sha256": {}, "rust_output_sha256": None,
        "case_count": 0, "batch_counts": [], "mismatch_count": None, "first_mismatch": None,
        "duration_ms": None, "processes": {}, "log_paths": {"report": str(path)},
        "platform": __import__("platform").platform(),
        "comparison_policy": "exact ordered native ASCII TSV; raw IEEE-754 f64/f32 bits; no tolerance",
        "fixture_origin": "tools/oracle/nether_corpus.py --write, two byte-identical JVMs per document",
        "seed": "canonical Beta matrix " + ",".join(str(value) for value in nc.SEEDS),
        "event_schedule": "one fresh qn(wd, seed) per chunk; no populate; getChunk then native lm.b()",
    }
    commands = {}
    initial = None
    jar = None

    def execute(label, data=None, required=True):
        process = run_process(commands[label], cwd=root, directory=directory, label=label,
                              timeout=timeout, input_data=data)
        report["processes"][label] = process
        report["log_paths"][label] = {key: process[key] for key in ("stdout", "stderr")}
        if process["error"] or process["returncode"] != 0:
            if required:
                raise NetherRunError(f"{label}: {process['error'] or 'exit ' + str(process['returncode'])}")
        return Path(process["stdout"]).read_bytes()

    try:
        jar = nc.jar_path(root)
        if sha256(jar.read_bytes()) != nc.JAR_SHA:
            raise NetherRunError("original JAR hash changed before run")
        initial = source_snapshot(root)
        report["source_hashes"] = initial
        manifest = json.loads((root / FIXTURES / "summary.json").read_text(encoding="utf-8"))
        if manifest.get("jar_sha256") != nc.JAR_SHA or manifest.get("classes") != nc.class_hashes(jar):
            raise NetherRunError("pinned native identity differs from configured JAR")
        cases, native, _ = nc.check_fixtures(root)
        document = nc.parse_native(native, cases)
        batches = nc.batches(cases)
        commands.update(expected_commands(root, directory, jar, batches))
        (directory / "input.tsv").write_bytes((root / FIXTURES / "input.tsv").read_bytes())
        for index, batch in enumerate(batches):
            (directory / f"input-{index}.tsv").write_bytes(nc.batch_bytes(batch))
        report.update(reference_jar_path=str(jar), input_sha256=sha256((root / FIXTURES / "input.tsv").read_bytes()),
                      expected_fixture_sha256={"native": sha256(native),
                                               "audit": sha256((root / FIXTURES / "native.audit").read_bytes())},
                      case_count=len(cases), batch_counts=[len(batch) for batch in batches])
        report["rust_revision"] = execute("git-revision").decode().strip()
        report["rust_dirty"] = bool(execute("git-dirty"))
        report["runtime_versions"] = {}
        for tool in ("java", "javac", "rustc", "cargo"):
            versions = execute("version-" + tool)
            process = report["processes"]["version-" + tool]
            report["runtime_versions"][tool] = (
                versions + Path(process["stderr"]).read_bytes()).decode("utf-8", "replace").strip()
        (directory / "classes").mkdir()
        execute("java-build")
        report["adapter_class_hashes"] = {
            str(item.relative_to(directory / "classes")): sha256(item.read_bytes())
            for item in (directory / "classes").rglob("*.class")}

        outputs = {"chunks": [], "wd": []}
        repeats = {"chunks": [], "wd": []}
        for index, batch in enumerate(batches):
            outputs["chunks"].append(execute(f"java-run-{index}", nc.batch_bytes(batch)))
            repeats["chunks"].append(execute(f"java-repeat-{index}", nc.batch_bytes(batch)))
        outputs["wd"].append(execute("java-run-wd", b""))
        repeats["wd"].append(execute("java-repeat-wd", b""))
        native_output = b"".join(outputs["chunks"] + outputs["wd"])
        repeat_output = b"".join(repeats["chunks"] + repeats["wd"])
        if native_output != repeat_output:
            raise NetherRunError("two native JVM captures are not byte-identical")
        if native_output != native:
            raise NetherRunError("native output differs from committed fixture")

        def audit_bytes(labels):
            return b"".join(nc.normalize_audit(Path(report["processes"][label]["stderr"]).read_bytes())
                            for label in labels)
        labels = [f"java-run-{index}" for index in range(len(batches))] + ["java-run-wd"]
        repeat_labels = [f"java-repeat-{index}" for index in range(len(batches))] + ["java-repeat-wd"]
        audit = audit_bytes(labels)
        repeat_audit = audit_bytes(repeat_labels)
        if audit != repeat_audit:
            raise NetherRunError("two native audits differ")
        if audit != (root / FIXTURES / "native.audit").read_bytes():
            raise NetherRunError("native audit differs from committed fixture")
        record = nc.parse_audit(audit)
        nc.validate_audit(record, document["documents"], manifest, jar)
        nc.verify_arrays(record, document["chunks"])
        report.update(reference_class_sha256=nc.class_hashes(jar),
                      reference_output_sha256={"chunks": sha256(b"".join(outputs["chunks"])),
                                               "wd": sha256(outputs["wd"][0]),
                                               "combined": sha256(native_output)},
                      native_audit={"world_constructors": 0, "save_access": False,
                                    "fd_constructor_calls": 0, "stub_chunk_reads": 0,
                                    "jvm_runs": 2, "repeatable": True,
                                    "documents": manifest["documents"]})

        expected_probe = chunk_rows_bytes(document)
        report["expected_probe_sha256"] = sha256(expected_probe)
        if not (root / PROBE).is_file():
            report.update(status="not_implemented",
                          reason="Rust worldgen_nether_probe missing; native Nether comparison ran twice")
        else:
            records = [json.loads(row) for row in execute("rust-build").splitlines()]
            binaries = [Path(item["executable"]) for item in records
                        if item.get("reason") == "compiler-artifact"
                        and item.get("target", {}).get("name") == EXAMPLE and item.get("executable")]
            if len(binaries) != 1:
                raise NetherRunError("cargo did not identify exactly one worldgen_nether_probe")
            shutil.copy2(binaries[0], directory / EXAMPLE)
            report["log_paths"]["rust_binary"] = str(directory / EXAMPLE)
            report["rust_binary_sha256"] = sha256((directory / EXAMPLE).read_bytes())
            rust_parts = [execute(f"rust-run-{index}", nc.batch_bytes(batch))
                          for index, batch in enumerate(batches)]
            rust_repeat = [execute(f"rust-repeat-{index}", nc.batch_bytes(batch))
                           for index, batch in enumerate(batches)]
            if rust_parts != rust_repeat:
                raise NetherRunError("two Rust probe runs are not byte-identical")
            actual = b"".join(rust_parts)
            report["rust_output_sha256"] = sha256(actual)
            comparison = compare_rows(expected_probe, actual)
            report.update(comparison,
                          status="pass" if comparison["mismatch_count"] == 0 else "fail",
                          reason="all native Nether chunk rows match exactly"
                          if comparison["mismatch_count"] == 0 else "native Nether row mismatch")
        if sha256(jar.read_bytes()) != nc.JAR_SHA:
            raise NetherRunError("original JAR hash changed during run")
    except (NetherRunError, OSError, ValueError, KeyError, TypeError, json.JSONDecodeError,
            tomllib.TOMLDecodeError, zipfile.BadZipFile) as error:
        report.update(status="error", reason=str(error)[:2000])
    finally:
        if initial is not None:
            after = source_snapshot(root)
            report["source_hashes_after"] = after
            if after != initial:
                report.update(status="error", reason="tracked inputs/sources changed during Nether parity run")
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    return report, path


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--timeout", type=float, default=180)
    parser.add_argument("--protocol", action="store_true", help="verify the retained report after execution")
    args = parser.parse_args(argv)
    if not 0 < args.timeout < float("inf"):
        parser.error("--timeout must be finite and positive")
    report, path = run_nether(timeout=args.timeout)
    print(f"{report['status']}: {report['reason']}\nreport: {path}")
    if args.protocol:
        from nether_review import verify_report
        verify_report(path, protocol=True)
        print("saved nether report protocol: PASS")
    return exit_code(report["status"], strict=True)


if __name__ == "__main__":
    raise SystemExit(main())
