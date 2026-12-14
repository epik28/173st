"""Verify retained NET-001-C02 network parity reports, artifacts and mutations.

The verifier re-derives every claim from retained bytes: the pinned JAR and
fixture hashes, the source snapshot, the retained probe binary and both probe
executions, the expected native TSV and the exact ordered comparison (status,
mismatch count and first mismatch). `--protocol` additionally feeds synthetic
mutations -- packet id, side, payload byte, decoded field, stream packet order,
0x33 h/g, over-max string input, report field substitutions and tampered
retained artifacts -- and requires every one of them to be rejected.
"""
from __future__ import annotations

import json
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools.oracle import network_codec_corpus
from tools.parity import network_run

SUITE = "network"
SCENARIO = network_run.SCENARIO


def _require(condition, message: str) -> None:
    if not condition:
        raise ValueError(message)


def _artifact(report_path: Path, value: str) -> Path:
    path = Path(value)
    if not path.is_absolute():
        path = report_path.parent / path
    try:
        resolved = path.resolve(strict=True)
    except OSError as error:
        raise ValueError("retained network artifact is missing: " + str(value)) from error
    if not resolved.is_relative_to(report_path.parent.resolve()):
        raise ValueError("retained network artifact escapes its report directory")
    return resolved


def verify_report(path, root: Path = ROOT, report=None) -> dict:
    report_path = Path(path).resolve(strict=True)
    tree = (root / network_run.ARTIFACTS).resolve()
    if not report_path.is_relative_to(tree) or report_path.name != "report.json":
        raise ValueError("report is outside the retained network artifact tree")
    if report is None:
        report = json.loads(report_path.read_text(encoding="utf-8"))
    _require(report.get("schema_version") == 1 and report.get("suite") == SUITE
             and report.get("scenario_id") == SCENARIO,
             "unsupported network report schema/scenario")
    _require(report.get("comparison_policy") == network_run.COMPARISON_POLICY,
             "report comparison policy is not the strict byte contract")
    _require(isinstance(report.get("reference_jar_sha256"), str),
             "report has no original client JAR hash")
    jar = network_run.jar_reference(root)
    _require(report["reference_jar_sha256"] == jar["sha256"],
             "report is not bound to the configured pinned original client JAR")

    reference = network_run.fixture_reference(root)
    pins = {"fixture_input_sha256": "input.tsv",
            "fixture_native_sha256": "native.tsv",
            "fixture_registry_sha256": "registry.tsv",
            "fixture_provenance_sha256": "provenance.json",
            "fixture_audit_sha256": "audit.json"}
    for field, name in pins.items():
        _require(report.get(field) == reference["fixture_sha256"][name],
                 "report fixture hash differs from the pinned C01 capture: " + field)
    counts = reference["counts"]
    _require(report.get("case_count") == counts["input_cases"],
             "report case count differs from the pinned corpus")
    _require(report.get("case_kinds") == {kind: counts[kind]
                                          for kind in ("codec", "stream", "reject", "truncated")},
             "report case-kind counts differ from the pinned corpus")
    _require(report.get("registry_rows") == counts["registry_rows"],
             "report registry row count differs from the pinned registry")
    _require(report.get("registry_directions") == {
        kind: counts[kind] for kind in ("clientbound_only", "serverbound_only", "bidirectional")},
        "report registry direction counts differ from the pinned registry")

    before, after = report.get("source_hashes"), report.get("source_hashes_after")
    _require(isinstance(before, dict) and before and before == after,
             "tracked sources changed during the recorded comparison")
    _require(before == network_run.source_snapshot(root),
             "report source hashes differ from current reviewed inputs")
    _require(report.get("probe_present") == (root / network_run.PROBE).is_file(),
             "report probe availability is inconsistent with the worktree")
    duration = report.get("duration_ms")
    _require(isinstance(duration, (int, float)) and not isinstance(duration, bool)
             and duration >= 0, "report duration is missing or invalid")

    log_paths = report.get("log_paths")
    _require(isinstance(log_paths, dict), "report has no log paths")
    expected = _artifact(report_path, log_paths["expected"]).read_bytes()
    _require(network_run.sha256(expected) == report.get("reference_output_sha256"),
             "retained expected stream hash mismatch")
    _require(expected == reference["native_bytes"],
             "retained expected stream is not the pinned native TSV")
    retained_input = _artifact(report_path, log_paths["input"]).read_bytes()
    _require(network_run.sha256(retained_input) == report.get("input_sha256")
             and retained_input == reference["input_bytes"],
             "retained probe input is not the pinned input TSV")

    status = report.get("status")
    if status == "not_implemented":
        _require(report["probe_present"] is False,
                 "not_implemented report claims a probe source")
        for key in ("probe_binary_sha256", "rust_output_sha256",
                    "rust_repeat_output_sha256", "mismatch_count", "first_mismatch"):
            _require(report.get(key) is None, "not_implemented report contains Rust evidence: " + key)
        _require(report.get("executions") == 0,
                 "not_implemented report records probe executions")
        return {"status": status, "case_count": report["case_count"], "probe": False}
    _require(status in {"pass", "fail"}, "unsupported network report status: " + str(status))
    _require(report["probe_present"] is True,
             "completed network comparison has no Rust probe source")
    _require(isinstance(report.get("rust_revision"), str) and report["rust_revision"],
             "completed network comparison has no Rust revision")
    _require(isinstance(report.get("rust_dirty"), bool),
             "completed network comparison has no dirty flag")
    _require(report.get("executions") == 2,
             "completed network report has no two-execution evidence")
    _require(report.get("rust_output_sha256") == report.get("rust_repeat_output_sha256"),
             "Rust probe executions were not deterministic")
    build = report.get("build_duration_ms")
    _require(isinstance(build, (int, float)) and not isinstance(build, bool) and build >= 0,
             "completed network report has no build duration")
    durations = report.get("execution_durations_ms")
    _require(isinstance(durations, list) and len(durations) == 2
             and all(isinstance(value, (int, float)) and not isinstance(value, bool)
                     and value >= 0 for value in durations),
             "completed network report has no two execution durations")

    binary = _artifact(report_path, log_paths["probe_binary"])
    _require(network_run.sha256(binary.read_bytes()) == report.get("probe_binary_sha256"),
             "retained Rust probe binary hash mismatch")
    first = _artifact(report_path, log_paths["first_stdout"]).read_bytes()
    second = _artifact(report_path, log_paths["second_stdout"]).read_bytes()
    _require(network_run.sha256(first) == report.get("rust_output_sha256")
             and network_run.sha256(second) == report.get("rust_repeat_output_sha256"),
             "retained Rust probe output hash mismatch")
    _require(first == second, "retained Rust probe executions differ")
    comparison = network_run.compare(expected, first)
    _require(report.get("mismatch_count") == comparison["mismatch_count"]
             and report.get("first_mismatch") == comparison["first_mismatch"],
             "stored network comparison differs from the retained outputs")
    derived = "pass" if comparison["mismatch_count"] == 0 else "fail"
    _require(status == derived, "report status contradicts the retained outputs")
    return {"status": status, "case_count": report["case_count"],
            "executions": report["executions"], "mismatch_count": report["mismatch_count"]}


def _encode(lines: list[str]) -> bytes:
    return ("\n".join(lines) + "\n").encode("ascii")


def stream_mutations(raw: bytes) -> dict[str, bytes]:
    """Named semantic mutations of the retained native TSV."""
    text = raw.decode("ascii")
    if not text.endswith("\n"):
        raise ValueError("native stream must end with a final LF")
    lines = text.splitlines()
    if not lines or lines[0] != network_codec_corpus.NATIVE_HEADER:
        raise ValueError("native stream header changed")
    position: dict[str, int] = {}
    for index, line in enumerate(lines[1:], 1):
        columns = line.split("\t")
        if len(columns) != 7:
            raise ValueError("native row needs 7 columns")
        position[columns[0]] = index

    def columns(case: str) -> list[str]:
        return lines[position[case]].split("\t")

    def replace(case: str, column: int, value: str) -> bytes:
        changed = list(lines)
        row = columns(case)
        row[column] = value
        changed[position[case]] = "\t".join(row)
        return _encode(changed)

    result: dict[str, bytes] = {}
    hg = columns("hg-time")
    result["id"] = replace("hg-time", 2, "05" if hg[2] != "05" else "04")
    result["side"] = replace("hg-time", 3,
                             "serverbound" if hg[3] == "clientbound" else "clientbound")
    last = int(hg[4][-2:], 16) ^ 1
    result["payload-byte"] = replace("hg-time", 4, hg[4][:-2] + f"{last:02x}")

    eu = columns("eu-health-truncate")
    prefix, _, value = eu[6].partition(":")
    result["field"] = replace("eu-health-truncate", 6, f"{prefix}:{int(value) + 1}")

    stream = columns("stream-clientbound")
    ids, outs = stream[2].split("|"), stream[6].split("|")
    if len(ids) < 2 or len(outs) != len(ids):
        raise ValueError("stream case lacks two ordered packets")
    by_id: dict[str, list[str]] = {}
    for line in lines[1:]:
        row = line.split("\t")
        if row[1] == "ok":
            by_id.setdefault(row[2], []).append(row[4])
    segments = []
    for packet_id in ids:
        if len(by_id.get(packet_id, [])) != 1:
            raise ValueError("stream ref is not a unique codec row: " + packet_id)
        segments.append(by_id[packet_id][0])
    if "".join(segments) != stream[4]:
        raise ValueError("stream bytes are not the concatenation of codec rows")
    ids[0], ids[1] = ids[1], ids[0]
    outs[0], outs[1] = outs[1], outs[0]
    segments[0], segments[1] = segments[1], segments[0]
    reordered = list(stream)
    reordered[2], reordered[4], reordered[6] = "|".join(ids), "".join(segments), "|".join(outs)
    changed = list(lines)
    changed[position["stream-clientbound"]] = "\t".join(reordered)
    result["stream-order"] = _encode(changed)

    tiny = columns("ef-chunk-tiny")
    h_field = next(piece for piece in tiny[6].split(";") if piece.startswith("h=i32:"))
    result["ef-h"] = replace(
        "ef-chunk-tiny", 6,
        tiny[6].replace(h_field, "h=i32:" + str(int(h_field[len("h=i32:"):]) + 1), 1))
    g_field = next(piece for piece in tiny[6].split(";") if piece.startswith("g=bytes:"))
    g_value = g_field[len("g=bytes:"):]
    mutated_g = g_value[:-2] + f"{int(g_value[-2:], 16) ^ 1:02x}"
    result["ef-g"] = replace(
        "ef-chunk-tiny", 6, tiny[6].replace(g_field, "g=bytes:" + mutated_g, 1))
    return result


def input_mutations(reference: dict) -> dict[str, bytes]:
    """Named input mutations that the shared parser must reject."""
    lines = reference["input_bytes"].decode("ascii").splitlines()

    def rewrite(case: str, change) -> bytes:
        for index, line in enumerate(lines):
            row = line.split("\t")
            if row[0] != case:
                continue
            changed = list(lines)
            row = list(row)
            change(row)
            changed[index] = "\t".join(row)
            return _encode(changed)
        raise ValueError("input case missing: " + case)

    def chat(row):
        row[4] = "a=str16:" + "0041" * 120

    def ef(row):
        if "h=i32:10;" not in row[4]:
            raise ValueError("ef input no longer has h=10")
        row[4] = row[4].replace("h=i32:10;", "h=i32:9;", 1)

    def wu(row):
        if "f=u16:3;" not in row[4]:
            raise ValueError("wu input no longer has f=3")
        row[4] = row[4].replace("f=u16:3;", "f=u16:2;", 1)

    return {
        "string-over-max": rewrite("pe-chat-received", chat),
        "ef-h-vs-g": rewrite("ef-chunk-tiny", ef),
        "wu-f-vs-arrays": rewrite("wu-multiple-blocks", wu),
    }


def report_mutations(report: dict) -> dict[str, dict]:
    """Synthetic substitutions of report fields; every one must be rejected."""
    def changed(**updates):
        return {**report, **updates}

    def nested(key, **updates):
        return {**report, key: {**report[key], **updates}}

    source = dict(report["source_hashes"])
    key = next(iter(source))
    source[key] = "0" * 64
    mutations = {
        "status-pass-to-fail": changed(status="fail"),
        "status-pass-to-not-implemented": changed(status="not_implemented"),
        "mismatch-count-one": changed(mismatch_count=1),
        "first-mismatch-fabricated": changed(
            first_mismatch={"line": 0, "native": "x", "rust": "y", "byte_offset": 0}),
        "jar-hash": changed(reference_jar_sha256="0" * 64),
        "input-fixture-hash": changed(fixture_input_sha256="0" * 64),
        "native-fixture-hash": changed(fixture_native_sha256="0" * 64),
        "registry-fixture-hash": changed(fixture_registry_sha256="0" * 64),
        "provenance-fixture-hash": changed(fixture_provenance_sha256="0" * 64),
        "audit-fixture-hash": changed(fixture_audit_sha256="0" * 64),
        "reference-output-hash": changed(reference_output_sha256="0" * 64),
        "rust-output-hash": changed(rust_output_sha256="0" * 64),
        "rust-repeat-hash": changed(rust_repeat_output_sha256="0" * 64),
        "rust-binary-hash": changed(probe_binary_sha256="0" * 64),
        "executions-once": changed(executions=1),
        "probe-absent": changed(probe_present=False),
        "rust-revision": changed(rust_revision=""),
        "rust-dirty-not-bool": changed(rust_dirty=None),
        "case-count": changed(case_count=report["case_count"] + 1),
        "case-kinds": changed(case_kinds={**report["case_kinds"],
                                         "codec": report["case_kinds"]["codec"] + 1}),
        "registry-rows": changed(registry_rows=report["registry_rows"] + 1),
        "comparison-policy": changed(comparison_policy="line-set equality with tolerance"),
        "duration-negative": changed(duration_ms=-1),
        "artifact-escape": nested("log_paths", probe_binary="../../escape"),
        "missing-log": nested("log_paths", first_stdout="logs/missing.stdout"),
        "source-hash": changed(source_hashes=source),
        "source-after-hash": changed(source_hashes_after=source),
    }
    return mutations


def _artifact_mutations(report: dict) -> dict[str, tuple[str, str]]:
    """name -> (log_paths key, mutation kind) applied to a copied report tree."""
    return {
        "rust-output-appended": ("first_stdout", "append"),
        "rust-repeat-reordered": ("second_stdout", "reorder"),
        "probe-binary-truncated": ("probe_binary", "truncate"),
        "expected-stream-appended": ("expected", "append"),
        "input-mutated": ("input", "append"),
        "rust-repeat-removed": ("second_stdout", "delete"),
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
    for name, mutated in report_mutations(report).items():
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
        reference = network_run.fixture_reference(root)
        for name, mutated in stream_mutations(expected).items():
            comparison = network_run.compare(mutated, rust)
            try:
                network_codec_corpus.parse_native(mutated, reference["input_cases"])
            except ValueError:
                semantic = True
            else:
                semantic = False
            try:
                network_codec_corpus.fixture_check(native_override=mutated)
            except ValueError:
                pinned = True
            else:
                pinned = False
            results.append({"kind": "stream-" + name,
                            "accepted": comparison["mismatch_count"] > 0 and semantic and pinned,
                            "mismatch_count": comparison["mismatch_count"],
                            "semantic": semantic, "pinned": pinned})

        binary = _artifact(report_path, report["log_paths"]["probe_binary"])
        for name, mutated in input_mutations(reference).items():
            try:
                network_codec_corpus.parse_input(mutated, reference["registry"])
            except ValueError:
                parser_rejected = True
            else:
                parser_rejected = False
            completed = subprocess.run([str(binary)], input=mutated, capture_output=True,
                                       timeout=60)
            rust_rejected = completed.returncode != 0 and not completed.stdout
            results.append({"kind": "input-" + name,
                            "accepted": parser_rejected and rust_rejected,
                            "parser_rejected": parser_rejected,
                            "rust_rejected": rust_rejected})

    summary = {"report": str(report_path), "results": results,
               "failures": [result for result in results if not result["accepted"]]}
    (report_path.parent / "protocol-review.json").write_text(
        json.dumps(summary, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    if summary["failures"]:
        raise ValueError("network protocol guard did not reject: "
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
        raise ValueError("no network report found")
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
        print("invalid network report: " + str(error), file=sys.stderr)
        raise SystemExit(1)
    print(json.dumps(summaries, indent=2, sort_keys=True))
    if args.protocol:
        rejected = sum(len(item["protocol"]) for item in summaries)
        print(f"PASS: saved network evidence; mutations rejected={rejected}")
    else:
        print("PASS: saved network evidence")
    raise SystemExit(0)
