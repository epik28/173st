"""Verify the retained native evidence and guards for SURVIVAL-001 durability."""
import json
import os
from pathlib import Path
import subprocess
import sys
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "oracle"))
import durability_corpus as corpus

try:
    from durability_run import compare_rows, sha256
except ImportError:
    from tools.parity.durability_run import compare_rows, sha256

ROOT = Path(__file__).resolve().parents[2]
SCENARIO = "SURVIVAL-001-durability-native"


def _artifact(report_path, value):
    path = Path(value)
    if not path.is_absolute():
        path = report_path.parent / path
    resolved = path.resolve(strict=True)
    if not resolved.is_relative_to(report_path.parent.resolve()):
        raise ValueError("retained artifact escapes its report directory")
    return resolved


def verify_report(path, report=None, protocol=False):
    report_path = Path(path).resolve(strict=True)
    expected_root = (ROOT / "artifacts/parity/durability").resolve()
    if not report_path.is_relative_to(expected_root) or report_path.name != "report.json":
        raise ValueError("report is outside the retained durability artifact tree")
    if report is None:
        report = json.loads(report_path.read_text(encoding="utf-8"))
    if report.get("schema_version") != 1 or report.get("suite") != "durability":
        raise ValueError("unsupported durability report schema")
    if report.get("scenario_id") != SCENARIO:
        raise ValueError("unexpected durability scenario")
    if report.get("reference_jar_sha256") != corpus.JAR_SHA:
        raise ValueError("report is not bound to the pinned original client JAR")
    jar = corpus.pinned_jar(corpus.JAR)
    if report.get("reference_class_sha256") != corpus.class_hashes(jar):
        raise ValueError("report class hashes differ from the pinned JAR")
    native = (ROOT / corpus.FIXTURE / "native.tsv").read_bytes()
    manifest = json.loads((ROOT / corpus.FIXTURE / "audit.json").read_text(encoding="utf-8"))
    if report.get("expected_fixture_sha256") != sha256(native):
        raise ValueError("report expected fixture hash differs from committed C01 reference")
    input_data = (ROOT / corpus.FIXTURE / "input.tsv").read_bytes()
    if input_data != corpus.INPUT_TEXT or report.get("input_sha256") != sha256(input_data):
        raise ValueError("report input hash differs from frozen C01 case matrix")
    before, after = report.get("source_hashes"), report.get("source_hashes_after")
    if not isinstance(before, dict) or before != after or not before:
        raise ValueError("tracked sources changed during recorded comparison")
    processes = report.get("processes")
    if not isinstance(processes, dict) or not processes:
        raise ValueError("report process audit missing")
    for name, process in processes.items():
        if process.get("returncode") != 0 or process.get("error") or process.get("timeout"):
            raise ValueError(f"{name} did not complete successfully")
        for stream in ("stdout", "stderr"):
            raw = _artifact(report_path, process.get(stream, "")).read_bytes()
            if sha256(raw) != process.get(stream + "_sha256"):
                raise ValueError(f"{name} {stream} hash mismatch")

    config = corpus.parse_input(input_data)
    retained = []
    for name in ("native-run", "native-repeat"):
        if name not in processes:
            raise ValueError(f"{name} process audit is missing")
        raw = _artifact(report_path, report.get("log_paths", {}).get(name + "_output", "")).read_bytes()
        corpus.parse_native(raw, config)
        if raw != native:
            raise ValueError(f"{name} does not match the committed fixture")
        retained.append(raw)
    if report.get("reference_output_sha256") != sha256(native):
        raise ValueError("native output digest mismatch")
    if report.get("case_count") != corpus.MATRIX_ROWS or report.get("row_count") != len(native.splitlines()) - 1:
        raise ValueError("native coverage counts differ from committed corpus")
    if manifest.get("native_tsv_sha256") != sha256(native):
        raise ValueError("committed audit output digest differs from retained native capture")
    native_audit = report.get("native_audit", {})
    if (native_audit.get("method_descriptors") != manifest.get("method_descriptors")
            or native_audit.get("invocation_counts") != manifest.get("invocation_counts")
            or native_audit.get("native_world_constructors") != 0
            or native_audit.get("save_access") is not False
            or native_audit.get("jvm_runs") != 2
            or native_audit.get("repeatable") is not True):
        raise ValueError("report native call audit differs from committed C01 contract")

    status = report.get("status")
    probe_present = (ROOT / "crates/beta-core/examples/durability_probe.rs").is_file()
    if status == "not_implemented":
        if probe_present or report.get("rust_binary_sha256") is not None \
                or report.get("rust_output_sha256") is not None:
            raise ValueError("not_implemented report contains Rust probe evidence")
    elif status in {"pass", "fail"}:
        if not probe_present:
            raise ValueError("Rust probe is absent from a completed comparison report")
        if (not isinstance(report.get("rust_revision"), str) or len(report["rust_revision"]) != 40
                or report.get("rust_dirty") is not False):
            raise ValueError("completed comparison is not bound to a clean committed Rust revision")
        binary = _artifact(report_path, report.get("log_paths", {}).get("rust_binary", ""))
        if sha256(binary.read_bytes()) != report.get("rust_binary_sha256"):
            raise ValueError("retained Rust binary digest mismatch")
        rust = _artifact(report_path, report.get("log_paths", {}).get("rust_output", "")).read_bytes()
        if sha256(rust) != report.get("rust_output_sha256"):
            raise ValueError("retained Rust output digest mismatch")
        comparison = compare_rows(native, rust)
        expected_status = "pass" if comparison["mismatch_count"] == 0 else "fail"
        if status != expected_status or report.get("mismatch_count") != comparison["mismatch_count"]:
            raise ValueError("stored parity result differs from retained outputs")
        if report.get("first_mismatch") != comparison["first_mismatch"]:
            raise ValueError("stored first mismatch differs from retained outputs")
    elif status != "error":
        raise ValueError("unknown durability report status")

    if protocol:
        _protocol(report_path, native, config)
    print(json.dumps({"status": status, "case_count": corpus.MATRIX_ROWS,
                      "row_count": len(native.splitlines()) - 1,
                      "reference_sha256": sha256(native),
                      "verified_processes": len(processes)}, indent=2))
    return 0


def _protocol(report_path, native, config):
    """Live rejection checks: wrong JAR, altered class bytes and row mutations."""
    directory = report_path.parent
    jar = corpus.pinned_jar(corpus.JAR)
    compiled = directory / "protocol-classes"
    compiled.mkdir(exist_ok=True)
    build = subprocess.run(
        ["javac", "--release", "8", "-Xlint:-options", "-encoding", "UTF-8", "-cp", str(jar),
         "-d", str(compiled), str(ROOT / corpus.SOURCE)], capture_output=True, timeout=120)
    if build.returncode:
        raise ValueError("protocol javac failed")
    results = []
    wrong = directory / "protocol-wrong.jar"
    wrong.write_bytes(b"not the pinned client jar")
    process = subprocess.run(["java", "-cp", str(compiled) + os.pathsep + str(jar),
                              "DurabilityOracle", str(wrong)], input=corpus.INPUT_TEXT,
                             capture_output=True, timeout=30)
    results.append({"kind": "wrong-jar rejection", "accepted": process.returncode != 0 and bool(process.stderr)})

    altered = directory / "protocol-altered.jar"
    with zipfile.ZipFile(jar) as source, zipfile.ZipFile(altered, "w") as target:
        for item in source.infolist():
            data = source.read(item.filename)
            if item.filename == "iz.class":
                data += b"\x00"
            target.writestr(item, data)
    process = subprocess.run(["java", "-cp", str(compiled) + os.pathsep + str(jar),
                              "DurabilityOracle", str(altered)], input=corpus.INPUT_TEXT,
                             capture_output=True, timeout=30)
    results.append({"kind": "changed-class/JAR rejection", "accepted": process.returncode != 0 and bool(process.stderr)})

    lines = native.decode("ascii").splitlines()
    first = lines[1].split("\t")
    changed = list(first)
    changed[6] = str(int(changed[6]) + 1)
    mutations = {
        "native-single-field": ("\n".join([lines[0], "\t".join(changed)] + lines[2:]) + "\n").encode("ascii"),
        "native-reordered": ("\n".join([lines[0], lines[2], lines[1]] + lines[3:]) + "\n").encode("ascii"),
        "native-extra-row": (native.decode("ascii") + lines[1] + "\n").encode("ascii"),
        "native-missing-row": ("\n".join(lines[:-1]) + "\n").encode("ascii"),
        "native-bad-max": ("\n".join([lines[0], "\t".join(first[:-3] + [str(int(first[7]) + 1)] + first[8:])]
                                    + lines[2:]) + "\n").encode("ascii"),
    }
    for name, mutated in mutations.items():
        try:
            corpus.parse_native(mutated, config)
        except ValueError:
            results.append({"kind": f"fixture-{name} rejection", "accepted": True})
            continue
        accepted = name == "native-single-field" and sha256(mutated) != sha256(native)
        results.append({"kind": f"fixture-{name} rejection", "accepted": accepted})
    (directory / "protocol-review.json").write_text(
        json.dumps({"results": results, "failures": [r for r in results if not r["accepted"]]}, indent=2) + "\n")
    if any(not result["accepted"] for result in results):
        raise ValueError("durability protocol guard did not reject a mutation")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit("usage: python3 tools/parity/durability_review.py REPORT.json [--protocol]")
    try:
        raise SystemExit(verify_report(sys.argv[1], protocol="--protocol" in sys.argv[1:]))
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as error:
        print(f"invalid durability report: {error}", file=sys.stderr)
        raise SystemExit(1)
