"""Verify the retained native evidence and guards for ENTITIES-001."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "oracle"))
import entities_corpus as corpus

try:
    from entities_run import compare_rows, sha256
except ImportError:
    from tools.parity.entities_run import compare_rows, sha256

ROOT = Path(__file__).resolve().parents[2]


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
    expected_root = (ROOT / "artifacts/parity/entities").resolve()
    if not report_path.is_relative_to(expected_root) or report_path.name != "report.json":
        raise ValueError("report is outside the retained entities artifact tree")
    if report is None:
        report = json.loads(report_path.read_text(encoding="utf-8"))
    if report.get("schema_version") != 1 or report.get("suite") != "entities":
        raise ValueError("unsupported entities report schema")
    if report.get("scenario_id") != "ENTITIES-001-mobs-and-entities-native":
        raise ValueError("unexpected entities scenario")
    if report.get("reference_jar_sha256") != corpus.JAR_SHA:
        raise ValueError("report is not bound to the pinned original client JAR")
    if report.get("reference_class_sha256") != corpus.class_hashes(corpus.JAR):
        raise ValueError("report class hashes differ from the pinned JAR")
    fixture = (ROOT / corpus.FIXTURE / "native.tsv").read_bytes()
    audit = json.loads((ROOT / corpus.FIXTURE / "audit.json").read_text(encoding="utf-8"))
    if report.get("expected_fixture_sha256") != sha256(fixture):
        raise ValueError("report expected fixture hash differs from committed C01 reference")
    expected_input = "".join(
        f"{cid}\t{cid.split('|')[0]}\t{int(cid.split('|')[1])}\t{int(cid.split('|')[2])}\t{cid.split('|')[3]}\n"
        for cid in corpus.expected_case_order()).encode("ascii")
    if report.get("input_sha256") != sha256(expected_input):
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

    native = []
    for name in ("native-run", "native-repeat"):
        if name not in processes:
            raise ValueError(f"{name} process audit is missing")
        raw = _artifact(report_path, report.get("log_paths", {}).get(name + "_output", "")).read_bytes()
        corpus.parse_native(raw)
        native.append(raw)
    if native[0] != native[1] or native[0] != fixture:
        raise ValueError("retained native runs do not match each other and committed fixture")
    if report.get("reference_output_sha256") != sha256(native[0]):
        raise ValueError("native output digest mismatch")
    if report.get("case_count") != corpus.CASE_COUNT or report.get("row_count") != corpus.EXPECTED_ROWS:
        raise ValueError("native coverage counts differ from committed corpus")
    if audit.get("output_sha256") != sha256(native[0]):
        raise ValueError("committed audit output digest differs from retained native capture")
    native_audit = report.get("native_audit", {})
    if (native_audit.get("native_calls") != corpus.NATIVE_CALLS
            or native_audit.get("method_signatures") != list(corpus.METHOD_SIGNATURES)
            or native_audit.get("case_count") != corpus.CASE_COUNT
            or native_audit.get("math_random_calls") != 0
            or native_audit.get("repeatable") is not True):
        raise ValueError("report native call audit differs from committed C01 contract")

    status = report.get("status")
    probe_present = (ROOT / "crates/beta-core/examples/entities_probe.rs").is_file()
    if status == "not_implemented":
        if probe_present or report.get("rust_binary_sha256") is not None or report.get("rust_output_sha256") is not None:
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
        comparison = compare_rows(native[0], rust)
        expected_status = "pass" if comparison["mismatch_count"] == 0 else "fail"
        if status != expected_status or report.get("mismatch_count") != comparison["mismatch_count"]:
            raise ValueError("stored parity result differs from retained outputs")
        if report.get("first_mismatch") != comparison["first_mismatch"]:
            raise ValueError("stored first mismatch differs from retained outputs")
    elif status != "error":
        raise ValueError("unknown entities report status")

    if protocol:
        _protocol(report_path, fixture)
    print(json.dumps({"status": status, "case_count": corpus.CASE_COUNT,
                      "row_count": corpus.EXPECTED_ROWS, "reference_sha256": sha256(native[0]),
                      "verified_processes": len(processes)}, indent=2))
    return 0


def _protocol(report_path, fixture):
    """Live rejection checks: wrong JAR, altered class bytes and row mutations."""
    directory = report_path.parent
    jar = corpus.JAR
    compiled = directory / "protocol-classes"
    compiled.mkdir(exist_ok=True)
    build = subprocess.run(
        ["javac", "--release", "8", "-encoding", "UTF-8", "-cp", str(jar),
         "-d", str(compiled), str(ROOT / corpus.SOURCE)], capture_output=True, timeout=60)
    if build.returncode:
        raise ValueError("protocol javac failed")
    results = []
    wrong = directory / "protocol-wrong.jar"
    wrong.write_bytes(b"not the pinned client jar")
    process = subprocess.run(["java", "-cp", str(compiled) + os.pathsep + str(jar),
                              "EntityMobOracle", str(wrong)], capture_output=True, timeout=30)
    results.append({"kind": "wrong-jar rejection", "accepted": process.returncode != 0 and bool(process.stderr)})

    altered = directory / "protocol-altered.jar"
    with zipfile.ZipFile(jar) as source, zipfile.ZipFile(altered, "w") as target:
        for item in source.infolist():
            data = source.read(item.filename)
            if item.filename == "sn.class":
                data += b"\x00"
            target.writestr(item, data)
    process = subprocess.run(["java", "-cp", str(compiled) + os.pathsep + str(jar),
                              "EntityMobOracle", str(altered)], capture_output=True, timeout=30)
    results.append({"kind": "changed-class/JAR rejection", "accepted": process.returncode != 0 and bool(process.stderr)})

    lines = fixture.decode("ascii").splitlines()
    changed = list(lines)
    bit_index = next(i for i, line in enumerate(lines) if line.startswith("spawn\t") and "4021000000000000" in line)
    changed[bit_index] = changed[bit_index].replace("4021000000000000", "4021000000000001", 1)
    mutations = {
        "changed-bit": changed,
        "reordered-rows": [lines[0], lines[2], lines[1]] + lines[3:],
        "extra-row": lines + [lines[-1]],
        "missing-row": lines[:-1],
    }
    for name, mutated_lines in mutations.items():
        mutated = ("\n".join(mutated_lines) + "\n").encode("ascii")
        if name == "changed-bit":
            accepted = compare_rows(fixture, mutated)["mismatch_count"] == 1
        else:
            try:
                corpus.parse_native(mutated)
                accepted = False
            except ValueError:
                accepted = True
        results.append({"kind": f"fixture-{name} rejection", "accepted": accepted})
    (directory / "protocol-review.json").write_text(
        json.dumps({"results": results, "failures": [r for r in results if not r["accepted"]]}, indent=2) + "\n")
    if any(not result["accepted"] for result in results):
        raise ValueError("entities protocol guard did not reject a mutation")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit("usage: python3 tools/parity/entities_review.py REPORT.json [--protocol]")
    try:
        raise SystemExit(verify_report(sys.argv[1], protocol="--protocol" in sys.argv[1:]))
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as error:
        print(f"invalid entities report: {error}", file=sys.stderr)
        raise SystemExit(1)
