"""Verify the retained native evidence and guards for DIMENSIONS-003-C01."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "oracle"))
import nether_corpus as corpus

try:
    from nether_run import compare_rows, sha256, chunk_rows_bytes, SCENARIO
except ImportError:
    from tools.parity.nether_run import compare_rows, sha256, chunk_rows_bytes, SCENARIO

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
    expected_root = (ROOT / "artifacts/parity/nether").resolve()
    if not report_path.is_relative_to(expected_root) or report_path.name != "report.json":
        raise ValueError("report is outside the retained nether artifact tree")
    if report is None:
        report = json.loads(report_path.read_text(encoding="utf-8"))
    if report.get("schema_version") != 1 or report.get("suite") != "nether":
        raise ValueError("unsupported nether report schema")
    if report.get("scenario_id") != SCENARIO:
        raise ValueError("unexpected nether scenario")
    if report.get("reference_jar_sha256") != corpus.JAR_SHA:
        raise ValueError("report is not bound to the pinned original client JAR")
    jar = corpus.pinned_jar(corpus.jar_path(ROOT))
    if report.get("reference_class_sha256") != corpus.class_hashes(jar):
        raise ValueError("report class hashes differ from the pinned JAR")
    native = (ROOT / corpus.FIXTURE / "native.tsv").read_bytes()
    audit = (ROOT / corpus.FIXTURE / "native.audit").read_bytes()
    if report.get("expected_fixture_sha256") != {"native": sha256(native), "audit": sha256(audit)}:
        raise ValueError("report expected fixture hashes differ from committed C01 references")
    input_data = (ROOT / corpus.FIXTURE / "input.tsv").read_bytes()
    if input_data != corpus.input_bytes() or report.get("input_sha256") != sha256(input_data):
        raise ValueError("report input hash differs from the frozen Nether matrix")
    cases, _, _ = corpus.check_fixtures(ROOT)
    document = corpus.parse_native(native, cases)
    batches = corpus.batches(cases)
    if report.get("case_count") != len(cases) or report.get("batch_counts") != [len(b) for b in batches]:
        raise ValueError("report coverage counts differ from the committed corpus")
    before, after = report.get("source_hashes"), report.get("source_hashes_after")
    if not isinstance(before, dict) or before != after or not before:
        raise ValueError("tracked sources changed during the recorded comparison")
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

    retained = []
    for index in range(len(batches)):
        pair = []
        for repeat in ("run", "repeat"):
            label = f"java-{repeat}-{index}"
            if label not in processes:
                raise ValueError(f"{label} process audit is missing")
            pair.append(_artifact(report_path, report["log_paths"][label]["stdout"]).read_bytes())
        if pair[0] != pair[1]:
            raise ValueError(f"native batch {index} repeats differ")
        retained.append(pair[0])
    wd_retained = []
    for repeat in ("run", "repeat"):
        label = f"java-{repeat}-wd"
        if label not in processes:
            raise ValueError(f"{label} process audit is missing")
        wd_retained.append(_artifact(report_path, report["log_paths"][label]["stdout"]).read_bytes())
    if wd_retained[0] != wd_retained[1]:
        raise ValueError("native wd repeats differ")
    retained.append(wd_retained[0])
    if b"".join(retained) != native:
        raise ValueError("retained native documents do not match the committed fixture")
    audit_runs = []
    for index in range(len(batches)):
        audit_runs.append([_artifact(report_path, report["log_paths"][f"java-{repeat}-{index}"]["stderr"])
                           .read_bytes() for repeat in ("run", "repeat")])
    wd_audit = [_artifact(report_path, report["log_paths"][f"java-{repeat}-wd"]["stderr"]).read_bytes()
                for repeat in ("run", "repeat")]
    if wd_audit[0] != wd_audit[1]:
        raise ValueError("native wd audits differ")
    for pair in audit_runs:
        if corpus.normalize_audit(pair[0]) != corpus.normalize_audit(pair[1]):
            raise ValueError("native batch audits differ")
    joined_audit = b"".join(corpus.normalize_audit(pair[0]) for pair in audit_runs) \
        + corpus.normalize_audit(wd_audit[0])
    if joined_audit != audit:
        raise ValueError("retained native audit differs from the committed fixture")
    record = corpus.parse_audit(audit)
    manifest = json.loads((ROOT / corpus.FIXTURE / "summary.json").read_text(encoding="utf-8"))
    corpus.validate_audit(record, document["documents"], manifest, jar)
    corpus.verify_arrays(record, document["chunks"])
    if report.get("reference_output_sha256") != {
            "chunks": sha256(b"".join(retained[:len(batches)])),
            "wd": sha256(retained[-1]),
            "combined": sha256(native)}:
        raise ValueError("native output digest mismatch")
    audit_summary = report.get("native_audit", {})
    if (audit_summary.get("world_constructors") != 0 or audit_summary.get("save_access") is not False
            or audit_summary.get("fd_constructor_calls") != 0 or audit_summary.get("stub_chunk_reads") != 0
            or audit_summary.get("jvm_runs") != 2 or audit_summary.get("repeatable") is not True
            or audit_summary.get("documents") != manifest["documents"]):
        raise ValueError("report native call audit differs from the committed C01 contract")

    expected_probe = chunk_rows_bytes(document)
    if report.get("expected_probe_sha256") != sha256(expected_probe):
        raise ValueError("expected probe digest differs from the committed chunk rows")
    status = report.get("status")
    probe_present = (ROOT / "crates/beta-core/examples/worldgen_nether_probe.rs").is_file()
    if status == "not_implemented":
        if probe_present or report.get("rust_binary_sha256") is not None \
                or report.get("rust_output_sha256") is not None or report.get("mismatch_count") is not None:
            raise ValueError("not_implemented report contains Rust probe evidence")
    elif status in {"pass", "fail"}:
        if not probe_present:
            raise ValueError("Rust probe is absent from a completed comparison report")
        if (not isinstance(report.get("rust_revision"), str) or len(report["rust_revision"]) != 40
                or report.get("rust_dirty") is not False):
            raise ValueError("completed comparison is not bound to a clean committed Rust revision")
        binary = _artifact(report_path, report.get("log_paths", {}).get("rust_binary", ""))
        if sha256(binary.read_bytes()) != report.get("rust_binary_sha256"):
            raise ValueError("retained Rust build log digest mismatch")
        rust = []
        for index in range(len(batches)):
            label = f"rust-run-{index}"
            if label not in processes:
                raise ValueError(f"{label} process audit is missing")
            rust.append(_artifact(report_path, report["log_paths"][label]["stdout"]).read_bytes())
        actual = b"".join(rust)
        if sha256(actual) != report.get("rust_output_sha256"):
            raise ValueError("retained Rust output digest mismatch")
        comparison = compare_rows(expected_probe, actual)
        expected_status = "pass" if comparison["mismatch_count"] == 0 else "fail"
        if status != expected_status or report.get("mismatch_count") != comparison["mismatch_count"]:
            raise ValueError("stored parity result differs from retained outputs")
        if report.get("first_mismatch") != comparison["first_mismatch"]:
            raise ValueError("stored first mismatch differs from retained outputs")
    elif status != "error":
        raise ValueError("unknown nether report status")

    if protocol:
        _protocol(report_path, native, audit, cases, manifest)
    print(json.dumps({"status": status, "case_count": len(cases),
                      "batch_counts": [len(batch) for batch in batches],
                      "native_sha256": sha256(native), "audit_sha256": sha256(audit),
                      "verified_processes": len(processes)}, indent=2))
    return 0


def _protocol(report_path, native, audit, cases, manifest):
    directory = report_path.parent
    results = []

    def rejected(label, function, data):
        try:
            function(data)
        except corpus.NetherError:
            results.append({"kind": label, "accepted": True})
            return
        results.append({"kind": label, "accepted": False})

    record = corpus.parse_audit(audit)

    def full_check(data):
        # The fixture is only valid together with the committed audit: a single
        # field change must break either the strict row parser or an array SHA.
        corpus.verify_arrays(record, corpus.parse_native(data, cases)["chunks"])

    for name, mutated in corpus.mutations(native).items():
        rejected("native-" + name, full_check, mutated)
    wd_rows = native.splitlines(keepends=True)
    wd_index = [index for index, row in enumerate(wd_rows) if row.startswith(b"wd\t")][0]
    wd = wd_rows[wd_index].split(b"\t")
    wd[2] = b"0"
    mutated_wd = b"".join(wd_rows[:wd_index] + [b"\t".join(wd)] + wd_rows[wd_index + 1:])
    rejected("wd-single-field", lambda data: corpus.parse_native(data, cases), mutated_wd)

    def bad_audit(data):
        record = corpus.parse_audit(data)
        corpus.validate_audit(record, corpus.parse_native(native, cases)["documents"], manifest)
    audit_lines = audit.splitlines(keepends=True)
    for index, row in enumerate(audit_lines):
        if b"output_sha256=" in row:
            changed = row.replace(b"output_sha256=", b"output_sha256=0", 1)
            rejected("audit-output-sha", bad_audit, b"".join(audit_lines[:index] + [changed] + audit_lines[index + 1:]))
            break
    rejected("audit-missing-line", bad_audit, b"".join(audit_lines[:-1]))

    jar = corpus.jar_path(ROOT)
    compiled = directory / "protocol-classes"
    corpus.compile_oracle(jar, compiled)
    wrong = directory / "protocol-wrong.jar"
    wrong.write_bytes(b"not the pinned client jar")
    process = subprocess.run(["java", "-cp", os.pathsep.join((str(compiled), str(jar))),
                              "DimensionsNetherOracle", str(wrong)],
                             input=b"s00c00\t0\t0\t0\n", capture_output=True, timeout=60)
    results.append({"kind": "wrong-jar rejection", "accepted": process.returncode != 0 and bool(process.stderr)})
    altered = directory / "protocol-altered.jar"
    with zipfile.ZipFile(jar) as source, zipfile.ZipFile(altered, "w") as target:
        for item in source.infolist():
            data = source.read(item.filename)
            if item.filename == "qn.class":
                data += b"\x00"
            target.writestr(item, data)
    process = subprocess.run(["java", "-cp", os.pathsep.join((str(compiled), str(jar))),
                              "DimensionsNetherOracle", str(altered)],
                             input=b"s00c00\t0\t0\t0\n", capture_output=True, timeout=60)
    results.append({"kind": "changed-class/JAR rejection",
                    "accepted": process.returncode != 0 and bool(process.stderr)})
    try:
        corpus.class_hashes(altered)
    except corpus.NetherError:
        results.append({"kind": "altered-class hash guard", "accepted": True})
    else:
        results.append({"kind": "altered-class hash guard", "accepted": False})

    (directory / "protocol-review.json").write_text(
        json.dumps({"results": results, "failures": [item for item in results if not item["accepted"]]},
                   indent=2) + "\n")
    if any(not item["accepted"] for item in results):
        raise ValueError("nether protocol guard did not reject a mutation")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit("usage: python3 tools/parity/nether_review.py REPORT.json [--protocol]")
    try:
        raise SystemExit(verify_report(sys.argv[1], protocol="--protocol" in sys.argv[1:]))
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as error:
        print(f"invalid nether report: {error}", file=sys.stderr)
        raise SystemExit(1)
