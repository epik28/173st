"""Verify retained REDSTONE-001-C02 parity reports, artifacts and mutations.

The verifier re-derives every claim from retained bytes: pinned fixture hashes,
source snapshot, retained probe binary and both probe executions, the expected
native stream and the exact ordered comparison (status, mismatch count and
first mismatch). `--protocol` additionally feeds synthetic mutations -- swapped
notify rows, due +/-1, a withheld schedule, wire metadata +/-1, burnout 8->7,
report field substitutions and tampered retained artifacts -- and requires every
one of them to be rejected.
"""
from __future__ import annotations

import json
from pathlib import Path
import shutil
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools.oracle import redstone_corpus
from tools.parity import redstone_run

SUITE = "redstone"
SCENARIO = "REDSTONE-001-C02"
BURNOUT_PIN = "pub const BURNOUT_LIMIT: usize = 8;"


def _artifact(report_path: Path, value: str) -> Path:
    path = Path(value)
    if not path.is_absolute():
        path = report_path.parent / path
    try:
        resolved = path.resolve(strict=True)
    except OSError as error:
        raise ValueError("retained redstone artifact is missing: " + str(value)) from error
    if not resolved.is_relative_to(report_path.parent.resolve()):
        raise ValueError("retained redstone artifact escapes its report directory")
    return resolved


def _fixture(suite: str, root: Path) -> tuple[bytes, bytes, dict, dict]:
    fixture = root / redstone_run.SUITES[suite]
    native = (fixture / "native.tsv").read_bytes()
    inputs = (fixture / "input.tsv").read_bytes()
    audit = json.loads((fixture / "audit.json").read_text(encoding="utf-8"))
    parsed = redstone_corpus.parse_native(native, redstone_corpus.SUITES[suite][0])
    if audit.get("native_sha256") != redstone_run.sha256(native):
        raise ValueError("pinned redstone audit does not bind native.tsv")
    if audit.get("input_sha256") != parsed["input_sha256"]:
        raise ValueError("pinned redstone audit does not bind input.tsv")
    if audit.get("jar_sha256") != redstone_corpus.JAR_SHA \
            or audit.get("class_sha256") != redstone_corpus.CLASS_HASHES:
        raise ValueError("pinned redstone audit does not bind the client JAR and classes")
    if audit.get("oracle_source_sha256") != redstone_run.sha256(
            (root / "tools/oracle/src/RedstoneOracle.java").read_bytes()):
        raise ValueError("pinned redstone audit does not bind the oracle source")
    if inputs != ("\n".join(parsed["input_rows"]) + "\n").encode("ascii"):
        raise ValueError("redstone input.tsv differs from the native setup matrix")
    return native, inputs, audit, parsed


def verify_report(path, root: Path = ROOT, report=None) -> dict:
    report_path = Path(path).resolve(strict=True)
    tree = (root / "artifacts/parity/redstone").resolve()
    if not report_path.is_relative_to(tree) or report_path.name != "report.json":
        raise ValueError("report is outside the retained redstone artifact tree")
    if report is None:
        report = json.loads(report_path.read_text(encoding="utf-8"))
    if (report.get("schema_version") != 1 or report.get("suite") != SUITE
            or report.get("scenario_id") != SCENARIO):
        raise ValueError("unsupported redstone report schema/scenario")
    suite = report.get("fixture_suite")
    if suite not in redstone_run.SUITES:
        raise ValueError("unsupported redstone fixture suite")
    if report.get("reference_jar_sha256") != redstone_corpus.JAR_SHA:
        raise ValueError("report is not bound to the pinned original client JAR")
    if report.get("comparison_policy") != redstone_run.COMPARISON_POLICY:
        raise ValueError("report comparison policy is not the strict byte contract")
    native, inputs, audit, parsed = _fixture(suite, root)
    if report.get("fixture_native_sha256") != redstone_run.sha256(native) \
            or report.get("native_sha256") != parsed["native_sha256"]:
        raise ValueError("report native hash differs from the pinned C01 fixture")
    if report.get("fixture_input_sha256") != redstone_run.sha256(inputs) \
            or report.get("native_input_sha256") != parsed["input_sha256"] \
            or report.get("input_fixture_sha256") != redstone_run.sha256(inputs):
        raise ValueError("report input hash differs from the pinned setup matrix")
    if report.get("fixture_audit_sha256") != redstone_run.sha256(
            (root / redstone_run.SUITES[suite] / "audit.json").read_bytes()):
        raise ValueError("report audit hash differs from the pinned C01 audit")
    if report.get("reference_output_sha256") != redstone_run.sha256(native):
        raise ValueError("report reference output hash is not the pinned native stream")
    for key in ("case_count", "step_count", "event_count"):
        if report.get(key) != parsed[key]:
            raise ValueError("report redstone coverage count differs from the pinned corpus: " + key)
    if report.get("case_names") != [case["name"] for case in parsed["cases"]]:
        raise ValueError("report case list differs from the pinned corpus")
    if report.get("event_counts_by_kind") != parsed["counts_by_kind"]:
        raise ValueError("report event-kind counts differ from the pinned corpus")
    before, after = report.get("source_hashes"), report.get("source_hashes_after")
    if not isinstance(before, dict) or not before or before != after:
        raise ValueError("tracked sources changed during the recorded comparison")
    if before != redstone_run.source_snapshot(root):
        raise ValueError("report source hashes differ from current reviewed inputs")
    if report.get("probe_present") != (root / redstone_run.PROBE).is_file():
        raise ValueError("report probe availability is inconsistent with the worktree")
    duration = report.get("duration_ms")
    if isinstance(duration, bool) or not isinstance(duration, (int, float)) or duration < 0:
        raise ValueError("report duration is missing or invalid")

    status = report.get("status")
    if status == "not_implemented":
        if report["probe_present"] or report.get("rust_binary_sha256") is not None \
                or report.get("rust_output_sha256") is not None \
                or report.get("rust_repeat_output_sha256") is not None \
                or report.get("mismatch_count") is not None \
                or report.get("first_mismatch") is not None or report.get("executions") != 0:
            raise ValueError("not_implemented report contains Rust probe evidence")
        return {"status": status, "suite": suite, "case_count": report["case_count"], "probe": False}
    if status not in {"pass", "fail"}:
        raise ValueError("unsupported redstone report status: " + str(status))
    if not report["probe_present"]:
        raise ValueError("completed redstone comparison has no Rust probe source")
    if not isinstance(report.get("rust_revision"), str) or not report["rust_revision"]:
        raise ValueError("completed redstone comparison has no Rust revision")
    if not isinstance(report.get("rust_dirty"), bool):
        raise ValueError("completed redstone comparison has no dirty flag")
    if report.get("executions") != 2:
        raise ValueError("completed redstone report has no two-execution evidence")
    if report.get("rust_output_sha256") != report.get("rust_repeat_output_sha256"):
        raise ValueError("Rust probe executions were not deterministic")

    binary = _artifact(report_path, report["log_paths"]["probe_binary"])
    if redstone_run.sha256(binary.read_bytes()) != report.get("rust_binary_sha256"):
        raise ValueError("retained Rust probe binary hash mismatch")
    expected = _artifact(report_path, report["log_paths"]["expected"]).read_bytes()
    if redstone_run.sha256(expected) != report.get("reference_output_sha256"):
        raise ValueError("retained expected stream hash mismatch")
    if expected != native:
        raise ValueError("retained expected stream is not the pinned native fixture")
    retained_input = _artifact(report_path, report["log_paths"]["input"]).read_bytes()
    if redstone_run.sha256(retained_input) != report.get("input_fixture_sha256") or retained_input != inputs:
        raise ValueError("retained probe input is not the pinned setup matrix")
    first = _artifact(report_path, report["log_paths"]["first_stdout"]).read_bytes()
    second = _artifact(report_path, report["log_paths"]["second_stdout"]).read_bytes()
    if redstone_run.sha256(first) != report.get("rust_output_sha256") \
            or redstone_run.sha256(second) != report.get("rust_repeat_output_sha256"):
        raise ValueError("retained Rust probe output hash mismatch")
    if first != second:
        raise ValueError("retained Rust probe executions differ")
    comparison = redstone_run.compare(expected, first)
    if report.get("mismatch_count") != comparison["mismatch_count"] \
            or report.get("first_mismatch") != comparison["first_mismatch"]:
        raise ValueError("stored redstone comparison differs from the retained outputs")
    derived = "pass" if comparison["mismatch_count"] == 0 else "fail"
    if status != derived:
        raise ValueError("report status contradicts the retained outputs")
    return {"status": status, "suite": suite, "case_count": report["case_count"],
            "executions": report["executions"], "mismatch_count": report["mismatch_count"]}


def _encode(lines: list[str]) -> bytes:
    return ("\n".join(lines) + "\n").encode("ascii")


def stream_mutations(raw: bytes) -> dict[str, bytes]:
    """Named semantic mutations of the retained native stream."""
    lines = raw.decode("ascii").splitlines()
    result: dict[str, bytes] = {}

    for index in range(len(lines) - 1):
        if lines[index].startswith("event\tnotify\t") and lines[index + 1].startswith("event\tnotify\t"):
            changed = list(lines)
            changed[index], changed[index + 1] = changed[index + 1], changed[index]
            result["notify-swapped"] = _encode(changed)
            break

    for index, line in enumerate(lines):
        if line.startswith("queue\t") and line.split("\t", 1)[1]:
            first = line.split("\t", 1)[1].split(",")[0]
            fields = first.split(":")
            if len(fields) == 6:
                for name, delta in (("due-plus-one", 1), ("due-minus-one", -1)):
                    changed = list(lines)
                    entries = line.split("\t", 1)[1].split(",")
                    entries[0] = ":".join(fields[:4] + [str(int(fields[4]) + delta)] + fields[5:])
                    changed[index] = "queue\t" + ",".join(entries)
                    result[name] = _encode(changed)
            break

    for index, line in enumerate(lines):
        if line.startswith("event\tschedule\t"):
            result["schedule-withheld"] = _encode(lines[:index] + lines[index + 1:])
            break

    for index, line in enumerate(lines):
        if line.startswith("state\t") and "=55:" in line:
            entries = line.split("\t", 1)[1].split(";")
            for name, delta in (("wire-meta-plus-one", 1), ("wire-meta-minus-one", -1)):
                changed = list(lines)
                mutated = list(entries)
                for position, entry in enumerate(mutated):
                    if "=55:" in entry:
                        cell, _, block = entry.partition("=")
                        block_id, meta = block.split(":")
                        mutated[position] = f"{cell}={block_id}:{(int(meta) + delta) % 16}"
                        break
                changed[index] = "state\t" + ";".join(mutated)
                result[name] = _encode(changed)
            break

    fizz = next((index for index, line in enumerate(lines)
                 if line.startswith("event\tsound\trandom.fizz\t")), None)
    if fizz is not None:
        step = max(index for index in range(fizz) if lines[index].startswith("step\t"))
        previous = max(index for index in range(step) if lines[index].startswith("step\t"))
        insert = next(index for index in range(previous, len(lines))
                      if lines[index].startswith("event\t"))
        changed = list(lines)
        moved = changed.pop(fizz)
        if fizz < insert:
            insert -= 1
        changed.insert(insert, moved)
        result["burnout-threshold-8-to-7"] = _encode(changed)
    return result


def report_mutations(report: dict, root: Path = ROOT) -> dict[str, dict]:
    """Synthetic substitutions of report fields; every one must be rejected."""
    def changed(**updates):
        return {**report, **updates}

    def nested(key, **updates):
        return {**report, key: {**report[key], **updates}}

    mutations = {
        "status-pass-to-fail": changed(status="fail"),
        "status-pass-to-not-implemented": changed(status="not_implemented"),
        "mismatch-count-one": changed(mismatch_count=1),
        "first-mismatch-fabricated": changed(
            first_mismatch={"line": 0, "native": "x", "rust": "y", "byte_offset": 0}),
        "jar-hash": changed(reference_jar_sha256="0" * 64),
        "native-fixture-hash": changed(fixture_native_sha256="0" * 64),
        "input-fixture-hash": changed(fixture_input_sha256="0" * 64),
        "audit-fixture-hash": changed(fixture_audit_sha256="0" * 64),
        "reference-output-hash": changed(reference_output_sha256="0" * 64),
        "comparison-policy": changed(comparison_policy="line-set equality with tolerance"),
        "rust-output-hash": changed(rust_output_sha256="0" * 64),
        "rust-repeat-hash": changed(rust_repeat_output_sha256="0" * 64),
        "rust-binary-hash": changed(rust_binary_sha256="0" * 64),
        "executions-once": changed(executions=1),
        "probe-absent": changed(probe_present=False),
        "rust-revision": changed(rust_revision=""),
        "case-count": changed(case_count=report["case_count"] + 1),
        "step-count": changed(step_count=report["step_count"] + 1),
        "event-count": changed(event_count=report["event_count"] + 1),
        "case-names": changed(case_names=report["case_names"][:-1]),
        "fixture-suite": changed(fixture_suite="extended" if report["fixture_suite"] == "core" else "core"),
        "artifact-escape": nested("log_paths", probe_binary="../../escape"),
        "missing-log": nested("log_paths", first_stdout="logs/missing.stdout"),
    }
    source = dict(report["source_hashes"])
    key = next(iter(source))
    source[key] = "0" * 64
    mutations["source-hash"] = changed(source_hashes=source)
    mutations["source-after-hash"] = changed(source_hashes_after=source)

    pin_path = root / "crates/beta-core/src/redstone.rs"
    text = pin_path.read_text(encoding="utf-8")
    if BURNOUT_PIN in text:
        mutated_text = text.replace(BURNOUT_PIN, BURNOUT_PIN.replace("= 8;", "= 7;"), 1)
        pin_hash = redstone_run.sha256(mutated_text.encode())
        if pin_hash == redstone_run.sha256(text.encode()):
            raise ValueError("burnout mutation did not change the source bytes")
        source = dict(report["source_hashes"])
        source["crates/beta-core/src/redstone.rs"] = pin_hash
        mutations["burnout-threshold-8-to-7"] = changed(
            source_hashes=source, source_hashes_after=source)
    return mutations


def _artifact_mutations(report: dict) -> dict[str, tuple[str, str]]:
    """name -> (log_paths key, mutation kind) applied to a copied report tree."""
    return {
        "rust-output-appended": ("first_stdout", "append"),
        "rust-repeat-reordered": ("second_stdout", "reorder"),
        "probe-binary-truncated": ("probe_binary", "truncate"),
        "expected-stream-appended": ("expected", "append"),
        "input-mutated": ("input", "append"),
        "rust-output-removed": ("second_stdout", "delete"),
    }


def _mutate(path: Path, kind: str) -> bytes:
    original = path.read_bytes()
    if kind == "append":
        path.write_bytes(original + b"\n")
    elif kind == "truncate":
        path.write_bytes(original[:-1])
    elif kind == "delete":
        path.unlink()
    elif kind == "reorder":
        lines = original.split(b"\n")
        swapped = False
        for index in range(len(lines) - 1):
            if lines[index] and lines[index + 1] and lines[index] != lines[index + 1]:
                lines[index], lines[index + 1] = lines[index + 1], lines[index]
                swapped = True
                break
        if not swapped:
            raise ValueError("cannot reorder retained output")
        path.write_bytes(b"\n".join(lines))
    else:
        raise ValueError("unknown artifact mutation")
    return original


def protocol(path, root: Path = ROOT) -> dict:
    report_path = Path(path).resolve(strict=True)
    report = json.loads(report_path.read_text(encoding="utf-8"))
    verify_report(report_path, root)
    results = []
    for name, mutated in report_mutations(report, root).items():
        try:
            verify_report(report_path, root, report=mutated)
        except (OSError, ValueError):
            results.append({"kind": "report-" + name, "accepted": True})
        else:
            results.append({"kind": "report-" + name, "accepted": False})

    if report["status"] in {"pass", "fail"}:
        copy = report_path.parent.parent / (report_path.parent.name + "-protocol")
        if copy.exists():
            shutil.rmtree(copy)
        shutil.copytree(report_path.parent, copy)
        try:
            copy_report = copy / "report.json"
            for name, (key, kind) in _artifact_mutations(report).items():
                target = copy / report["log_paths"][key]
                original = _mutate(target, kind)
                try:
                    verify_report(copy_report, root)
                except (OSError, ValueError):
                    results.append({"kind": "artifact-" + name, "accepted": True})
                else:
                    results.append({"kind": "artifact-" + name, "accepted": False})
                finally:
                    target.write_bytes(original)
        finally:
            shutil.rmtree(copy)

        expected = (report_path.parent / report["log_paths"]["expected"]).read_bytes()
        rust = (report_path.parent / report["log_paths"]["first_stdout"]).read_bytes()
        for name, mutated in stream_mutations(expected).items():
            comparison = redstone_run.compare(mutated, rust)
            try:
                redstone_corpus.fixture_check(report["fixture_suite"], raw_override=mutated)
            except ValueError:
                pinned = True
            else:
                pinned = False
            results.append({"kind": "stream-" + name,
                            "accepted": comparison["mismatch_count"] > 0 and pinned,
                            "mismatch_count": comparison["mismatch_count"]})

    summary = {"report": str(report_path), "results": results,
               "failures": [result for result in results if not result["accepted"]]}
    (report_path.parent / "protocol-review.json").write_text(
        json.dumps(summary, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    if summary["failures"]:
        raise ValueError("redstone protocol guard did not reject: "
                         + ", ".join(result["kind"] for result in summary["failures"]))
    return summary


def _reports(paths) -> list[Path]:
    found: list[Path] = []
    for value in paths:
        path = Path(value).resolve(strict=True)
        if path.is_dir():
            if (path / "report.json").is_file():
                found.append(path / "report.json")
            else:
                found.extend(sorted(path.glob("*/report.json")))
        else:
            found.append(path)
    if not found:
        raise ValueError("no redstone report found")
    return found


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", nargs="+")
    parser.add_argument("--protocol", action="store_true",
                        help="run the synthetic mutation rejection checks")
    args = parser.parse_args()
    try:
        summaries = []
        for report_path in _reports(args.reports):
            summary = verify_report(report_path)
            if args.protocol:
                summary["protocol"] = protocol(report_path)["results"]
            summaries.append(summary)
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as error:
        print("invalid redstone report: " + str(error), file=sys.stderr)
        raise SystemExit(1)
    print(json.dumps(summaries, indent=2, sort_keys=True))
    if args.protocol:
        rejected = sum(len(item["protocol"]) for item in summaries)
        print(f"PASS: saved redstone evidence; mutations rejected={rejected}")
    else:
        print("PASS: saved redstone evidence")
    raise SystemExit(0)
