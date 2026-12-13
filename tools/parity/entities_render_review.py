"""Verify the retained native geometry evidence and guards for ENTITIES-002-C01."""
import json
import os
from pathlib import Path
import subprocess
import sys
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "oracle"))
import entities_render_corpus as corpus

try:
    from entities_render_run import compare_rows, geometry_body, native_body, sha256
except ImportError:
    from tools.parity.entities_render_run import compare_rows, geometry_body, native_body, sha256

ROOT = Path(__file__).resolve().parents[2]
SCENARIO = "ENTITIES-002-C01-native-mob-model-geometry"
DATA_OFFSET = 1 + len(corpus.CLASS_NAMES) + len(corpus.ROW_HEADERS)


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
    expected_root = (ROOT / "artifacts/parity/entities-render").resolve()
    if not report_path.is_relative_to(expected_root) or report_path.name != "report.json":
        raise ValueError("report is outside the retained entities-render artifact tree")
    if report is None:
        report = json.loads(report_path.read_text(encoding="utf-8"))
    if report.get("schema_version") != 1 or report.get("suite") != "entities-render":
        raise ValueError("unsupported entities-render report schema")
    if report.get("scenario_id") != SCENARIO:
        raise ValueError("unexpected entities-render scenario")
    if report.get("reference_jar_sha256") != corpus.JAR_SHA:
        raise ValueError("report is not bound to the pinned original client JAR")
    jar = corpus.default_jar()
    if report.get("reference_class_sha256") != corpus.class_hashes(jar):
        raise ValueError("report class hashes differ from the pinned JAR")
    fixture = (ROOT / corpus.FIXTURE / "native.tsv").read_bytes()
    audit = json.loads((ROOT / corpus.FIXTURE / "audit.json").read_text(encoding="utf-8"))
    if report.get("expected_fixture_sha256") != sha256(fixture):
        raise ValueError("report expected fixture hash differs from committed C01 reference")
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
        corpus.parse_native(raw, corpus.class_hashes(jar))
        native.append(raw)
    if native[0] != native[1] or native[0] != fixture:
        raise ValueError("retained native runs do not match each other and committed fixture")
    if report.get("reference_output_sha256") != sha256(native[0]):
        raise ValueError("native output digest mismatch")
    if (report.get("case_count") != corpus.CASE_COUNT or report.get("part_count") != corpus.PART_COUNT
            or report.get("vertex_count") != corpus.VERTEX_COUNT
            or report.get("row_count") != corpus.EXPECTED_ROWS):
        raise ValueError("native coverage counts differ from committed corpus")
    if audit.get("output_sha256") != sha256(native[0]):
        raise ValueError("committed audit output digest differs from retained native capture")
    native_audit = report.get("native_audit", {})
    if (native_audit.get("pose") != corpus.POSE_AUDIT
            or native_audit.get("gl_context") is not False
            or native_audit.get("world_instances") != 0
            or native_audit.get("gl_stub_sha256") != corpus.stub_sha()
            or native_audit.get("part_counts") != corpus.PART_COUNTS
            or native_audit.get("rendered_counts") != corpus.RENDERED_COUNTS
            or native_audit.get("native_calls") != corpus.NATIVE_CALLS
            or native_audit.get("method_signatures") != list(corpus.METHOD_SIGNATURES)
            or native_audit.get("repeatable") is not True):
        raise ValueError("report native audit differs from committed C01 contract")

    status = report.get("status")
    probe_present = (ROOT / "crates/beta-view/examples/mob_model_probe.rs").is_file()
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
        comparison = compare_rows(native_body(native[0]), geometry_body(rust, native[0]))
        expected_status = "pass" if comparison["mismatch_count"] == 0 else "fail"
        if status != expected_status or report.get("mismatch_count") != comparison["mismatch_count"]:
            raise ValueError("stored parity result differs from retained outputs")
        if report.get("first_mismatch") != comparison["first_mismatch"]:
            raise ValueError("stored first mismatch differs from retained outputs")
    elif status != "error":
        raise ValueError("unknown entities-render report status")

    if protocol:
        _protocol(report_path, fixture)
    print(json.dumps({"status": status, "case_count": corpus.CASE_COUNT,
                      "part_count": corpus.PART_COUNT, "vertex_count": corpus.VERTEX_COUNT,
                      "row_count": corpus.EXPECTED_ROWS,
                      "reference_sha256": sha256(native[0]),
                      "verified_processes": len(processes)}, indent=2))
    return 0


def _mutations(fixture):
    lines = fixture.decode("ascii").splitlines()
    vertex = DATA_OFFSET + corpus.CASE_COUNT + corpus.PART_COUNT
    part = DATA_OFFSET + corpus.CASE_COUNT
    case = DATA_OFFSET

    def changed(index, field, transform):
        result = list(lines)
        fields = result[index].split("\t")
        fields[field] = transform(fields[field])
        result[index] = "\t".join(fields)
        return ("\n".join(result) + "\n").encode("ascii")

    def swap(first, second):
        result = list(lines)
        result[first], result[second] = result[second], result[first]
        return ("\n".join(result) + "\n").encode("ascii")

    def flip(field):
        return lambda value: "0" if value == "1" else "1"

    def one_ulp(field):
        return lambda value: f"{int(value, 16) ^ 1:08x}"

    return {
        "vertex-bit": changed(vertex, 6, one_ulp("x")),
        "uv-1ulp": changed(vertex, 9, one_ulp("u")),
        "rendered-mask": changed(part, 14, flip("rendered")),
        "pose": changed(case, 3, lambda value: "00000001"),
        "case-order": swap(case, case + 1),
        "part-order": swap(part, part + 1),
        "truncation": ("\n".join(lines[:-1]) + "\n").encode("ascii"),
    }


def _protocol(report_path, fixture):
    """Live rejection checks: wrong JAR, altered class bytes and fixture mutations."""
    directory = report_path.parent
    jar = corpus.default_jar()
    compiled = directory / "protocol-classes"
    compiled.mkdir(exist_ok=True)
    build = subprocess.run(
        ["javac", "--release", "8", "-encoding", "UTF-8", "-cp", str(jar),
         "-d", str(compiled), str(ROOT / corpus.STUB), str(ROOT / corpus.SOURCE)],
        capture_output=True, timeout=60)
    if build.returncode:
        raise ValueError("protocol javac failed")
    classpath = str(compiled) + os.pathsep + str(jar)
    results = []
    wrong = directory / "protocol-wrong.jar"
    wrong.write_bytes(b"not the pinned client jar")
    process = subprocess.run(["java", "-cp", classpath, "EntityRenderOracle",
                              str(wrong), str(ROOT / corpus.STUB)],
                             capture_output=True, timeout=30)
    results.append({"kind": "wrong-jar rejection",
                    "accepted": process.returncode != 0 and bool(process.stderr)})

    altered = directory / "protocol-altered.jar"
    with zipfile.ZipFile(jar) as source, zipfile.ZipFile(altered, "w") as target:
        for item in source.infolist():
            data = source.read(item.filename)
            if item.filename == "ko.class":
                data += b"\x00"
            target.writestr(item, data)
    process = subprocess.run(["java", "-cp", classpath, "EntityRenderOracle",
                              str(altered), str(ROOT / corpus.STUB)],
                             capture_output=True, timeout=30)
    results.append({"kind": "changed-class/JAR rejection",
                    "accepted": process.returncode != 0 and bool(process.stderr)})

    for name, mutated in _mutations(fixture).items():
        if name in {"vertex-bit", "uv-1ulp"}:
            try:
                corpus.parse_native(mutated)
                structural = True
            except ValueError:
                structural = False
            mismatch = compare_rows(fixture, mutated)["mismatch_count"]
            accepted = structural and mismatch == 1
        else:
            try:
                corpus.parse_native(mutated)
                accepted = False
            except ValueError:
                accepted = True
        results.append({"kind": f"fixture-{name} rejection", "accepted": accepted})
    (directory / "protocol-review.json").write_text(
        json.dumps({"results": results, "failures": [r for r in results if not r["accepted"]]},
                   indent=2) + "\n")
    if any(not result["accepted"] for result in results):
        raise ValueError("entities-render protocol guard did not reject a mutation")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit("usage: python3 tools/parity/entities_render_review.py REPORT.json [--protocol]")
    try:
        raise SystemExit(verify_report(sys.argv[1], protocol="--protocol" in sys.argv[1:]))
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as error:
        print(f"invalid entities-render report: {error}", file=sys.stderr)
        raise SystemExit(1)
