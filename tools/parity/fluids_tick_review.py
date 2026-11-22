"""Verify retained FLUIDS-001 fluid-tick parity reports and their artifacts."""
from __future__ import annotations

import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools.oracle import fluids_tick_corpus
from tools.parity import fluids_tick_run


def _artifact(report_path: Path, value: str) -> Path:
    path = Path(value)
    if not path.is_absolute():
        path = report_path.parent / path
    resolved = path.resolve(strict=True)
    if not resolved.is_relative_to(report_path.parent.resolve()):
        raise ValueError("retained fluid artifact escapes its report directory")
    return resolved


def verify_report(path, root: Path = ROOT) -> dict:
    report_path = Path(path).resolve(strict=True)
    tree = (root / "artifacts/parity/fluids-tick").resolve()
    if not report_path.is_relative_to(tree) or report_path.name != "report.json":
        raise ValueError("report is outside the retained fluid artifact tree")
    report = json.loads(report_path.read_text(encoding="utf-8"))
    if (report.get("schema_version") != 1 or report.get("suite") != "fluids-tick"
            or report.get("scenario_id") != "FLUIDS-001-bounded-v1"):
        raise ValueError("unsupported fluid report schema/scenario")
    if report.get("reference_jar_sha256") != fluids_tick_corpus.JAR_SHA:
        raise ValueError("report is not bound to the pinned original client JAR")
    fixture = (root / "tests/fixtures/fluids_tick/native.tsv").read_bytes()
    inputs = (root / "tests/fixtures/fluids_tick/input.tsv").read_bytes()
    if report.get("native_fixture_sha256") != fluids_tick_run.sha256(fixture):
        raise ValueError("report native hash differs from the pinned C01 fixture")
    if report.get("native_input_sha256") != fluids_tick_run.sha256(inputs):
        raise ValueError("report native input hash differs from the pinned C01 fixture")
    if report.get("input_fixture_sha256") != fluids_tick_run.sha256(inputs):
        raise ValueError("report probe input hash differs from the pinned scene matrix")
    if (report.get("case_count") != len(fluids_tick_corpus.SCENES)
            or report.get("state_count") != 47):
        raise ValueError("report fluid coverage does not match the pinned corpus")
    before, after = report.get("source_hashes"), report.get("source_hashes_after")
    if not isinstance(before, dict) or before != after:
        raise ValueError("tracked sources changed during the recorded comparison")
    if before != fluids_tick_run.source_snapshot(root):
        raise ValueError("report source hashes differ from current reviewed inputs")

    status = report.get("status")
    probe_present = (root / fluids_tick_run.PROBE).is_file()
    if status == "not_implemented":
        if probe_present or report.get("rust_binary_sha256") is not None:
            raise ValueError("not_implemented report contains Rust probe evidence")
        if report.get("mismatch_count") is not None:
            raise ValueError("not_implemented report contains a comparison result")
        if report.get("probe_present") is not False:
            raise ValueError("report probe availability is inconsistent")
        return {"status": status, "case_count": report["case_count"], "probe": False}
    if status in {"pass", "fail"}:
        if not probe_present:
            raise ValueError("completed fluid comparison has no Rust probe source")
        binary = _artifact(report_path, report["log_paths"]["probe_binary"])
        if fluids_tick_run.sha256(binary.read_bytes()) != report.get("rust_binary_sha256"):
            raise ValueError("retained Rust probe binary hash mismatch")
        if report.get("mismatch_count") is None or report.get("tick_count", 0) <= 0:
            raise ValueError("completed fluid report has no tick comparison evidence")
        if (status == "pass" and report["mismatch_count"] != 0) or (
                status == "fail" and report["mismatch_count"] == 0):
            raise ValueError("report status contradicts its mismatch count")
        return {"status": status, "case_count": report["case_count"],
                "ticks": report["tick_count"], "mismatch_count": report["mismatch_count"]}
    raise ValueError("unsupported fluid report status: " + str(status))


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report")
    args = parser.parse_args()
    print(json.dumps(verify_report(args.report), indent=2, sort_keys=True))
