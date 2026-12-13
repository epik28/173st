"""Verify the retained native evidence and guards for DIMENSIONS-001."""
import json
import os
from pathlib import Path
import subprocess
import sys
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "oracle"))
import dimensions_corpus as corpus

try:
    from dimensions_run import compare_rows, sha256, NATIVE_FILES, ORACLES
except ImportError:
    from tools.parity.dimensions_run import compare_rows, sha256, NATIVE_FILES, ORACLES

ROOT = Path(__file__).resolve().parents[2]
SCENARIO = "DIMENSIONS-001-dimensions-native"
PARSERS = {"portal": corpus.parse_portal_native, "transport": corpus.parse_transport_native,
           "weather-multi": corpus.parse_weather_multi}
CASESETS = {"portal": corpus.PORTAL_CASES, "transport": corpus.TRANSPORT_CASES,
            "weather-multi": corpus.WEATHER_CASES}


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
    expected_root = (ROOT / "artifacts/parity/dimensions").resolve()
    if not report_path.is_relative_to(expected_root) or report_path.name != "report.json":
        raise ValueError("report is outside the retained dimensions artifact tree")
    if report is None:
        report = json.loads(report_path.read_text(encoding="utf-8"))
    if report.get("schema_version") != 1 or report.get("suite") != "dimensions":
        raise ValueError("unsupported dimensions report schema")
    if report.get("scenario_id") != SCENARIO:
        raise ValueError("unexpected dimensions scenario")
    if report.get("reference_jar_sha256") != corpus.JAR_SHA:
        raise ValueError("report is not bound to the pinned original client JAR")
    jar = corpus.pinned_jar(corpus.JAR)
    if report.get("reference_class_sha256") != corpus.class_hashes(jar):
        raise ValueError("report class hashes differ from the pinned JAR")
    expected = {oracle: (ROOT / NATIVE_FILES[oracle]).read_bytes() for oracle in ORACLES}
    manifest = json.loads((ROOT / corpus.FIXTURE / "audit.json").read_text(encoding="utf-8"))
    if report.get("expected_fixture_sha256") != {o: sha256(expected[o]) for o in ORACLES}:
        raise ValueError("report expected fixture hashes differ from committed C01 references")
    input_data = (ROOT / corpus.FIXTURE / "input.tsv").read_bytes()
    if input_data != corpus.input_bytes() or report.get("input_sha256") != sha256(input_data):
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

    cases = corpus.parse_input(input_data)
    retained = {}
    for oracle in ORACLES:
        PARSERS[oracle](expected[oracle], CASESETS[oracle])
        retained[oracle] = []
        for name in ("run", "repeat"):
            label = f"{oracle}-{name}-native"
            if label not in processes:
                raise ValueError(f"{label} process audit is missing")
            raw = _artifact(report_path, report.get("log_paths", {}).get(label + "_output", "")).read_bytes()
            PARSERS[oracle](raw, CASESETS[oracle])
            if raw != expected[oracle]:
                raise ValueError(f"{label} does not match the committed fixture")
            retained[oracle].append(raw)
        if retained[oracle][0] != retained[oracle][1]:
            raise ValueError(oracle + " native repeats differ")
    if report.get("reference_output_sha256") != {o: sha256(expected[o]) for o in ORACLES}:
        raise ValueError("native output digest mismatch")
    if report.get("case_count") != len(cases) or report.get("case_counts") != manifest["case_counts"] \
            or report.get("row_counts") != manifest["row_counts"]:
        raise ValueError("native coverage counts differ from committed corpus")
    if manifest.get("native_tsv_sha256") != {o: sha256(expected[o]) for o in ORACLES}:
        raise ValueError("committed audit output digests differ from retained native captures")
    native_audit = report.get("native_audit", {})
    if (native_audit.get("method_descriptors") != manifest.get("method_descriptors")
            or native_audit.get("invocation_counts") != manifest.get("invocation_counts")
            or native_audit.get("native_world_constructors") != 0
            or native_audit.get("save_access") is not False
            or native_audit.get("jvm_runs") != 2
            or native_audit.get("repeatable") is not True
            or native_audit.get("weather_default_unchanged") is not True):
        raise ValueError("report native call audit differs from committed C01 contract")

    status = report.get("status")
    probe_present = (ROOT / "crates/beta-core/examples/dimensions_probe.rs").is_file()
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
        reference_concat = b"".join(expected[o] for o in ORACLES)
        comparison = compare_rows(reference_concat, rust)
        expected_status = "pass" if comparison["mismatch_count"] == 0 else "fail"
        if status != expected_status or report.get("mismatch_count") != comparison["mismatch_count"]:
            raise ValueError("stored parity result differs from retained outputs")
        if report.get("first_mismatch") != comparison["first_mismatch"]:
            raise ValueError("stored first mismatch differs from retained outputs")
    elif status != "error":
        raise ValueError("unknown dimensions report status")

    if protocol:
        _protocol(report_path, expected, input_data, cases)
    print(json.dumps({"status": status, "case_count": len(cases),
                      "case_counts": manifest["case_counts"],
                      "row_counts": manifest["row_counts"],
                      "reference_sha256": {o: sha256(expected[o]) for o in ORACLES},
                      "verified_processes": len(processes)}, indent=2))
    return 0


def _protocol(report_path, expected, input_data, cases):
    directory = report_path.parent
    jar = corpus.pinned_jar(corpus.JAR)
    compiled = directory / "protocol-classes"
    compiled.mkdir(exist_ok=True)
    build = subprocess.run(
        ["javac", "--release", "8", "-Xlint:-options", "-encoding", "UTF-8", "-cp", str(jar),
         "-d", str(compiled), str(corpus.PORTAL_SOURCE)], capture_output=True, timeout=180)
    if build.returncode:
        raise ValueError("protocol javac failed")
    results = []
    wrong = directory / "protocol-wrong.jar"
    wrong.write_bytes(b"not the pinned client jar")
    process = subprocess.run(["java", "-cp", str(compiled) + os.pathsep + str(jar),
                              "DimensionsPortalOracle", str(wrong)],
                             capture_output=True, timeout=60)
    results.append({"kind": "wrong-jar rejection", "accepted": process.returncode != 0 and bool(process.stderr)})

    altered = directory / "protocol-altered.jar"
    with zipfile.ZipFile(jar) as source, zipfile.ZipFile(altered, "w") as target:
        for item in source.infolist():
            data = source.read(item.filename)
            if item.filename == "ak.class":
                data += b"\x00"
            target.writestr(item, data)
    process = subprocess.run(["java", "-cp", str(compiled) + os.pathsep + str(jar),
                              "DimensionsPortalOracle", str(altered)],
                             capture_output=True, timeout=60)
    results.append({"kind": "changed-class/JAR rejection",
                    "accepted": process.returncode != 0 and bool(process.stderr)})

    for oracle in ORACLES:
        native_lines = expected[oracle].decode("ascii").splitlines()
        body = native_lines[2:]
        first = body[0].split("\t")
        changed = list(first)
        if oracle == "weather-multi":
            changed[3] = str(int(changed[3]) + 1)
        else:
            changed[3] = changed[3] + "x"
        mutations = {
            "native-single-field": "\n".join(native_lines[:2] + ["\t".join(changed)] + body[1:]),
            "native-reordered": "\n".join(native_lines[:2] + [body[1], body[0]] + body[2:]),
            "native-extra-row": "\n".join(native_lines + [body[0]]),
            "native-missing-row": "\n".join(native_lines[:-1]),
        }
        for name, mutated in mutations.items():
            data = (mutated + "\n").encode("ascii")
            try:
                PARSERS[oracle](data, CASESETS[oracle])
            except ValueError:
                results.append({"kind": f"{oracle}-fixture-{name} rejection", "accepted": True})
                continue
            results.append({"kind": f"{oracle}-fixture-{name} rejection",
                            "accepted": sha256(data) != sha256(expected[oracle])})

    input_lines = input_data.decode("ascii").splitlines()
    case = input_lines[1].split("\t")
    case[4] = str(int(case[4]) + 1)
    mutated_input = "\n".join([input_lines[0], "\t".join(case)] + input_lines[2:]) + "\n"
    try:
        corpus.parse_input(mutated_input.encode("ascii"))
    except ValueError:
        results.append({"kind": "fixture-input-single-field rejection", "accepted": True})
    else:
        results.append({"kind": "fixture-input-single-field rejection",
                        "accepted": mutated_input.encode("ascii") != corpus.input_bytes()})

    (directory / "protocol-review.json").write_text(
        json.dumps({"results": results, "failures": [r for r in results if not r["accepted"]]}, indent=2) + "\n")
    if any(not result["accepted"] for result in results):
        raise ValueError("dimensions protocol guard did not reject a mutation")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit("usage: python3 tools/parity/dimensions_review.py REPORT.json [--protocol]")
    try:
        raise SystemExit(verify_report(sys.argv[1], protocol="--protocol" in sys.argv[1:]))
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as error:
        print(f"invalid dimensions report: {error}", file=sys.stderr)
        raise SystemExit(1)
