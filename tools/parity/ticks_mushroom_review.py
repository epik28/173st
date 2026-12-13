"""Verify retained TICKS-001-C02 mushroom parity reports and their artifacts."""
from __future__ import annotations

import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools.oracle import ticks_mushroom_corpus
from tools.parity import ticks_mushroom_run


def _artifact(report_path: Path, value: str) -> Path:
    path = Path(value)
    if not path.is_absolute():
        path = report_path.parent / path
    resolved = path.resolve(strict=True)
    if not resolved.is_relative_to(report_path.parent.resolve()):
        raise ValueError("retained mushroom artifact escapes its report directory")
    return resolved


def verify_report(path, root: Path = ROOT) -> dict:
    report_path = Path(path).resolve(strict=True)
    tree = (root / "artifacts/parity/ticks-mushroom").resolve()
    if not report_path.is_relative_to(tree) or report_path.name != "report.json":
        raise ValueError("report is outside the retained mushroom artifact tree")
    report = json.loads(report_path.read_text(encoding="utf-8"))
    if (report.get("schema_version") != 1 or report.get("suite") != "ticks-mushroom"
            or report.get("scenario_id") != "TICKS-001-C02-P"):
        raise ValueError("unsupported mushroom report schema/scenario")
    if report.get("reference_jar_sha256") != ticks_mushroom_corpus.JAR_SHA:
        raise ValueError("report is not bound to the pinned original client JAR")
    fixture = (root / "tests/fixtures/ticks_mushroom/native.tsv").read_bytes()
    inputs = (root / "tests/fixtures/ticks_mushroom/input.tsv").read_bytes()
    if report.get("native_fixture_sha256") != ticks_mushroom_run.sha256(fixture):
        raise ValueError("report native hash differs from the pinned C02 fixture")
    if report.get("native_input_sha256") != ticks_mushroom_run.sha256(inputs):
        raise ValueError("report native input hash differs from the pinned C02 fixture")
    if report.get("input_fixture_sha256") != ticks_mushroom_run.sha256(inputs):
        raise ValueError("report probe input hash differs from the pinned setup matrix")
    if report.get("case_count") != len(ticks_mushroom_corpus.SCENES):
        raise ValueError("report mushroom coverage does not match the pinned corpus")
    before, after = report.get("source_hashes"), report.get("source_hashes_after")
    if not isinstance(before, dict) or before != after:
        raise ValueError("tracked sources changed during the recorded comparison")
    if before != ticks_mushroom_run.source_snapshot(root):
        raise ValueError("report source hashes differ from current reviewed inputs")

    status = report.get("status")
    probe_present = (root / ticks_mushroom_run.PROBE).is_file()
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
            raise ValueError("completed mushroom comparison has no Rust probe source")
        binary = _artifact(report_path, report["log_paths"]["probe_binary"])
        if ticks_mushroom_run.sha256(binary.read_bytes()) != report.get("rust_binary_sha256"):
            raise ValueError("retained Rust probe binary hash mismatch")
        if report.get("mismatch_count") is None or report.get("executions", 0) != 2:
            raise ValueError("completed mushroom report has no two-execution comparison evidence")
        if report.get("rust_output_sha256") != report.get("rust_repeat_output_sha256"):
            raise ValueError("Rust probe executions were not deterministic")
        if (status == "pass" and report["mismatch_count"] != 0) or (
                status == "fail" and report["mismatch_count"] == 0):
            raise ValueError("report status contradicts its mismatch count")
        return {"status": status, "case_count": report["case_count"],
                "executions": report["executions"],
                "mismatch_count": report["mismatch_count"]}
    raise ValueError("unsupported mushroom report status: " + str(status))


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report")
    args = parser.parse_args()
    result = verify_report(args.report)
    print("PASS: saved mushroom evidence; status=%s; cases=%d" % (result["status"], result["case_count"]))
    raise SystemExit(0)
