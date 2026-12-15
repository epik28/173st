"""Verify retained NET-002-C02 server parity reports and reject mutations.

Every claim is re-derived from retained bytes: the pinned JAR and its guard
class hashes, the committed provenance/audit, the source snapshot, the retained
probe binary and both executions of each document, and the exact byte
comparison (status, mismatch count, first mismatch).

``--protocol`` additionally feeds synthetic mutations and requires every one to
be rejected:

- report fields (status, hashes, counts, durations, timeout/return codes,
  artifact paths, source snapshots);
- retained artifacts on a copied run tree (side, order, payload, binary/log);
- semantic document mutations: wrong side, ``se``/``ef`` order, section array
  order, nibble permutation, a no-op ``lz`` row, and limit overflows.
"""
from __future__ import annotations

import json
from pathlib import Path
import shutil
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
try:
    from tools.parity import network_server_run as runner
except ImportError:  # executed from tools/parity
    import network_server_run as runner

ARTIFACTS = runner.ARTIFACTS
DOCUMENTS = runner.DOCUMENTS
FIXTURE_DIR = runner.FIXTURE_DIR
SCENARIO = runner.SCENARIO
COMPARISON_POLICY = runner.COMPARISON_POLICY
compare = runner.compare
fixture_reference = runner.fixture_reference
jar_reference = runner.jar_reference
sha256 = runner.sha256
source_snapshot = runner.source_snapshot

sys.path.insert(0, str(ROOT / "tools/oracle"))
import network_server_corpus as nsc  # noqa: E402

SUITE = "network-server"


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
        raise ValueError("retained network-server artifact is missing: " + str(value)) from error
    if not resolved.is_relative_to(report_path.parent.resolve()):
        raise ValueError("retained network-server artifact escapes its report directory")
    return resolved


def _limits() -> dict:
    """The card's hard limits must still hold for the frozen corpus."""
    if len(nsc.PACKET_CLASSES) != 57:
        raise ValueError("dispatch limit changed: expected exactly 57 packet ids")
    if len(nsc.LOOPBACK_SEQUENCE) + 1 > 20:
        raise ValueError("loopback packet limit exceeded")
    if sum(1 for case in nsc.CHUNK_CASES if case["se"]) > 2:
        raise ValueError("chunk se case limit exceeded")
    return nsc.counts()


def verify_report(path, report=None, protocol: bool = False, root: Path = ROOT,
                  _quiet: bool = False) -> int:
    report_path = Path(path).resolve(strict=True)
    tree = (root / ARTIFACTS).resolve()
    _require(report_path.is_relative_to(tree) and report_path.name == "report.json",
             "report is outside the retained network-server artifact tree")
    if report is None:
        report = json.loads(report_path.read_text(encoding="utf-8"))
    _require(report.get("schema_version") == 1 and report.get("suite") == SUITE
             and report.get("scenario_id") == SCENARIO,
             "unsupported network-server report schema/scenario")
    _require(report.get("comparison_policy") == COMPARISON_POLICY,
             "report comparison policy is not the strict byte contract")

    jar = jar_reference(root)
    _require(report.get("reference_jar_sha256") == jar["sha256"],
             "report is not bound to the configured pinned original client JAR")
    _require(report.get("reference_class_sha256") == jar["class_sha256"],
             "report guard class hashes differ from the pinned JAR")

    reference = fixture_reference(root)
    _require(reference["counts"] == _limits(),
             "frozen corpus no longer satisfies the card limits")
    _require(report.get("fixture_sha256") == reference["sha256"],
             "report fixture hashes differ from the committed C01 capture")
    _require(report.get("counts") == reference["counts"],
             "report counts differ from the committed corpus")
    _require(report.get("document_count") == len(DOCUMENTS),
             "report does not cover both native documents")

    dispatch_rows = nsc.parse_dispatch(
        (root / FIXTURE_DIR / "dispatch.tsv").read_bytes())
    loopback_rows = nsc.parse_loopback(
        (root / FIXTURE_DIR / "loopback.tsv").read_bytes())
    lz = next(row for row in dispatch_rows if row["class"] == "lz")
    _require(lz["handler"] == "-" and lz["arg_class"] == "-",
             "lz is not the native no-op handler")
    _require(all(row["id"] != 0 for row in loopback_rows if row["kind"] == "dispatch"),
             "loopback document dispatches the no-op lz")

    before, after = report.get("source_hashes"), report.get("source_hashes_after")
    _require(isinstance(before, dict) and before and before == after,
             "tracked sources changed during the recorded comparison")
    _require(before == source_snapshot(root),
             "report source hashes differ from the current reviewed inputs")
    _require(report.get("probe_present") == (root / runner.PROBE).is_file(),
             "report probe availability is inconsistent with the worktree")

    processes = report.get("processes")
    _require(isinstance(processes, dict), "report process audit missing")
    for name, process in processes.items():
        _require(process.get("returncode") == 0 and not process.get("error")
                 and not process.get("timeout"),
                 f"{name} did not complete successfully")
        for stream in ("stdout", "stderr"):
            raw = _artifact(report_path, process.get(stream, "")).read_bytes()
            _require(sha256(raw) == process.get(stream + "_sha256"),
                     f"{name} {stream} hash mismatch")

    log_paths = report.get("log_paths")
    _require(isinstance(log_paths, dict), "report has no log paths")
    duration = report.get("duration_ms")
    _require(isinstance(duration, (int, float)) and not isinstance(duration, bool)
             and duration >= 0, "report duration is missing or invalid")

    documents = report.get("documents")
    _require(isinstance(documents, dict) and set(documents) == set(DOCUMENTS),
             "report does not retain both documents")
    status = report.get("status")
    complete = all(
        documents[name].get("executions") == 2
        and documents[name].get("output_sha256") is not None
        and documents[name].get("mismatch_count") is not None
        for name in DOCUMENTS)

    if status == "not_implemented":
        _require(report.get("probe_present") is False,
                 "not_implemented report claims a probe source")
        _require(not processes, "not_implemented report contains process evidence")
        _require(report.get("mismatch_count") is None and report.get("first_mismatch") is None,
                 "not_implemented report contains comparison evidence")
        _require(report.get("probe_binary_sha256") is None
                 and report.get("rust_revision") is None,
                 "not_implemented report contains Rust execution evidence")
        for name in DOCUMENTS:
            entry = documents[name]
            _require(entry.get("executions") == 0 and entry.get("output_sha256") is None
                     and entry.get("repeat_output_sha256") is None
                     and entry.get("mismatch_count") is None,
                     f"not_implemented report contains {name} evidence")
        return _finish(report_path, report, protocol, root, processes, _quiet)

    if status == "error":
        _require(bool(report.get("reason")), "error report has no reason")
        _require(report.get("probe_present")
                 or any(documents[name].get("executions") for name in DOCUMENTS),
                 "an empty comparison must be not_implemented, not error")
        _require(not (complete and report.get("mismatch_count") == 0),
                 "error report hides a completed exact comparison")
        return _finish(report_path, report, protocol, root, processes, _quiet)

    _require(status in {"pass", "fail"},
             "unsupported network-server report status: " + str(status))
    _require(report.get("probe_present") is True,
             "completed comparison has no Rust probe source")
    _require(isinstance(report.get("rust_revision"), str)
             and len(report["rust_revision"]) == 40,
             "completed comparison is not bound to a Rust revision")
    _require(isinstance(report.get("rust_dirty"), bool),
             "completed comparison has no dirty flag")
    for key in ("build_stdout", "build_stderr"):
        _artifact(report_path, log_paths.get(key, ""))
    binary = _artifact(report_path, log_paths.get("probe_binary", ""))
    _require(sha256(binary.read_bytes()) == report.get("probe_binary_sha256"),
             "retained probe binary hash mismatch")
    build = report.get("build_duration_ms")
    _require(isinstance(build, (int, float)) and not isinstance(build, bool) and build >= 0,
             "completed report has no build duration")
    _require(complete, "completed report lacks two executions per document")

    total, first = 0, None
    for name in DOCUMENTS:
        entry = documents[name]
        durations = entry.get("durations_ms")
        _require(isinstance(durations, list) and len(durations) == 2
                 and all(isinstance(value, (int, float)) and not isinstance(value, bool)
                         and value >= 0 for value in durations),
                 f"{name} has no two valid execution durations")
        logs = entry.get("log_paths")
        _require(isinstance(logs, dict) and set(logs) == {"first", "second"},
                 f"{name} retained log paths are missing")
        pair = [_artifact(report_path, logs[repeat]["stdout"]).read_bytes()
                for repeat in ("first", "second")]
        _require(pair[0] == pair[1], f"{name} repeats differ")
        _require(sha256(pair[0]) == entry.get("output_sha256")
                 and sha256(pair[1]) == entry.get("repeat_output_sha256"),
                 f"{name} retained output hash mismatch")
        _require(pair[0] == reference["documents"][name],
                 f"{name} retained output is not the pinned {DOCUMENTS[name]}")
        comparison = compare(reference["documents"][name], pair[0])
        _require(entry.get("mismatch_count") == comparison["mismatch_count"]
                 and entry.get("first_mismatch") == comparison["first_mismatch"],
                 f"{name} stored comparison differs from the retained bytes")
        total += comparison["mismatch_count"]
        if first is None and comparison["first_mismatch"] is not None:
            first = comparison["first_mismatch"]
    _require(report.get("mismatch_count") == total and report.get("first_mismatch") == first,
             "overall mismatch summary contradicts the documents")
    _require(status == ("pass" if total == 0 else "fail"),
             "report status contradicts the retained documents")
    return _finish(report_path, report, protocol, root, processes, _quiet)


def _finish(report_path, report, protocol, root, processes, quiet):
    guard = None
    if protocol:
        guard = protocol_guards(report_path, report, root)
    if not quiet:
        print(json.dumps({"status": report["status"],
                          "mismatch_count": report.get("mismatch_count"),
                          "documents": {name: report["documents"][name].get("mismatch_count")
                                        for name in DOCUMENTS},
                          "verified_processes": len(processes)}, indent=2, sort_keys=True))
        if guard is not None:
            print(f"PASS: every network-server mutation was rejected "
                  f"({len(guard['results'])} guards)")
    return 0


# ---------------------------------------------------------------------------
# Mutation guards
# ---------------------------------------------------------------------------

def _encode(lines: list[str]) -> bytes:
    return ("\n".join(lines) + "\n").encode("ascii")


def _rows(raw: bytes) -> list[str]:
    text = raw.decode("ascii")
    if not text.endswith("\n") or "\r" in text:
        raise ValueError("document must be ASCII LF with a final LF")
    return text.splitlines()


def _replace_row(lines: list[str], index: int, columns: list[str]) -> bytes:
    changed = list(lines)
    changed[index] = "\t".join(columns)
    return _encode(changed)


def _chunk_case(name: str) -> dict:
    return next(case for case in nsc.CHUNK_CASES if case["name"] == name)


def _payload_variant(case: dict, kind: str) -> bytes:
    """Canonical payload with one native-layout property permuted."""
    payload = bytearray(nsc.chunk_payload(case))
    blocks = case["d"] * case["e"] * case["f"]
    nibble = blocks // 2
    if kind == "array-order":
        metadata = bytes(payload[blocks:blocks + nibble])
        block_light = bytes(payload[blocks + nibble:blocks + 2 * nibble])
        payload[blocks:blocks + nibble] = block_light
        payload[blocks + nibble:blocks + 2 * nibble] = metadata
    elif kind == "nibble-permutation":
        start = blocks + 2 * nibble  # skyLight
        for index in range(start, start + nibble):
            value = payload[index]
            payload[index] = ((value & 0x0F) << 4) | (value >> 4)
    else:
        raise ValueError("unknown payload variant")
    return bytes(payload)


def document_mutations(reference: dict) -> dict[str, dict]:
    """Semantic document mutations; every one must be rejected."""
    loopback = _rows(reference["documents"]["loopback"])
    chunk = _rows(reference["documents"]["chunk"])
    dispatch = _rows((ROOT / FIXTURE_DIR / "dispatch.tsv").read_bytes())
    mutations: dict[str, dict] = {}

    ox = next(index for index, line in enumerate(loopback)
              if line.startswith("dispatch\t09\t"))
    mutations["loopback-side"] = {
        "kind": "loopback", "override": "loopback_override",
        "bytes": _replace_row(loopback, ox, ["dispatch", "04", "a(hg)", "hg"])}
    mutations["loopback-lz-row"] = {
        "kind": "loopback", "override": "loopback_override",
        "bytes": _encode(loopback[:3] + ["dispatch\t00\t-\t-"] + loopback[3:])}
    first = next(index for index, line in enumerate(loopback) if line.startswith("dispatch\t"))
    second = next(index for index in range(first + 1, len(loopback))
                  if loopback[index].startswith("dispatch\t"))
    swapped = list(loopback)
    swapped[first], swapped[second] = swapped[second], swapped[first]
    mutations["loopback-reordered"] = {
        "kind": "loopback", "override": "loopback_override", "bytes": _encode(swapped)}
    sequence = loopback[1].split("\t")[1].split(",") + ["00"] * 9
    limit_rows = list(loopback)
    limit_rows[1] = "seq\t" + ",".join(sequence)
    mutations["loopback-limit"] = {
        "kind": "loopback", "override": "loopback_override", "bytes": _encode(limit_rows)}

    section = next(index for index, line in enumerate(chunk)
                   if line.startswith("section-y32\t"))
    section_row = chunk[section].split("\t")
    section_row[1] = "0"
    mutations["chunk-se-ef-order"] = {
        "kind": "chunk", "override": "chunk_override",
        "bytes": _replace_row(chunk, section, section_row)}
    for name, variant in (("chunk-array-order", "array-order"),
                          ("chunk-nibble-permutation", "nibble-permutation")):
        row = chunk[section].split("\t")
        row[5] = nsc.digest(_payload_variant(_chunk_case("section-y32"), variant))
        mutations[name] = {"kind": "chunk", "override": "chunk_override",
                           "bytes": _replace_row(chunk, section, row)}
    mutations["chunk-limit"] = {
        "kind": "chunk", "override": "chunk_override",
        "bytes": _encode(chunk + [chunk[-1]])}

    lz = next(index for index, line in enumerate(dispatch) if line.startswith("00\t"))
    mutations["dispatch-lz-handler"] = {
        "kind": "dispatch", "override": "dispatch_override",
        "bytes": _replace_row(dispatch, lz, ["00", "lz", "a(lz)", "lz"])}
    mutations["dispatch-limit"] = {
        "kind": "dispatch", "override": "dispatch_override",
        "bytes": _encode(dispatch + [dispatch[-1]])}
    return mutations


def report_mutations(report: dict) -> dict[str, dict]:
    """Synthetic substitutions of report fields; every one must be rejected."""
    def changed(**updates):
        return {**report, **updates}

    def document(name, **updates):
        return {**report, "documents": {**report["documents"],
                                        name: {**report["documents"][name], **updates}}}

    source = dict(report["source_hashes"])
    key = next(iter(source))
    source[key] = "0" * 64
    classes = dict(report["reference_class_sha256"])
    class_key = next(iter(classes))
    classes[class_key] = "0" * 64
    fixtures = dict(report["fixture_sha256"])
    fixture_key = next(iter(fixtures))
    fixtures[fixture_key] = "0" * 64
    counts = dict(report["counts"])
    counts["dispatch_rows"] += 1
    mismatch = report.get("mismatch_count")
    mutations = {
        "jar-hash": changed(reference_jar_sha256="0" * 64),
        "class-hash": changed(reference_class_sha256=classes),
        "fixture-hash": changed(fixture_sha256=fixtures),
        "counts": changed(counts=counts),
        "comparison-policy": changed(comparison_policy="line-set equality with tolerance"),
        "duration-negative": changed(duration_ms=-1),
        "source-hash": changed(source_hashes=source),
        "source-after-hash": changed(source_hashes_after=source),
        "mismatch-count": changed(mismatch_count=1 if mismatch is None else mismatch + 1),
        "first-mismatch": changed(first_mismatch={"line": 0, "native": "x", "rust": "y",
                                                 "byte_offset": 0}),
    }
    status = report.get("status")
    if status == "not_implemented":
        mutations["status-error"] = changed(status="error")
        mutations["status-pass"] = changed(status="pass")
        mutations["rust-revision"] = changed(rust_revision="")
    elif status == "error":
        mutations["status-pass"] = changed(status="pass")
    else:
        mutations["status-not-implemented"] = changed(status="not_implemented")
        mutations["status-fail"] = changed(status="fail")
        mutations["rust-revision"] = changed(rust_revision="")
        mutations["rust-dirty"] = changed(rust_dirty=None)
        mutations["build-duration-negative"] = changed(build_duration_ms=-1)
        mutations["probe-binary-hash"] = changed(probe_binary_sha256="0" * 64)
        mutations["log-escape"] = changed(
            log_paths={**report["log_paths"], "probe_binary": "../../escape"})
        mutations["missing-log"] = changed(
            log_paths={**report["log_paths"], "build_stdout": "missing.stdout"})
        loopback = report["documents"]["loopback"]
        mutations.update({
            "document-executions-once": document("loopback", executions=1),
            "document-output-hash": document("chunk", output_sha256="0" * 64),
            "document-repeat-hash": document("loopback", repeat_output_sha256="0" * 64),
            "document-mismatch": document("loopback", mismatch_count=1),
            "document-first-mismatch": document(
                "chunk", first_mismatch={"line": 0, "native": "x", "rust": "y",
                                         "byte_offset": 0}),
            "document-duration-negative": document("loopback", durations_ms=[-1, 0]),
            "document-log-escape": document(
                "loopback", log_paths={**loopback["log_paths"],
                                       "first": {"stdout": "../../escape",
                                                 "stderr": loopback["log_paths"]["first"]["stderr"]}}),
        })
    if report.get("probe_present"):
        mutations["probe-absent"] = changed(probe_present=False)
    if report.get("processes"):
        process_key = next(iter(report["processes"]))
        process = report["processes"][process_key]
        mutations["process-timeout"] = changed(
            processes={**report["processes"], process_key: {**process, "timeout": True}})
        mutations["process-returncode"] = changed(
            processes={**report["processes"], process_key: {**process, "returncode": 1}})
    return mutations


def _artifact_mutations() -> dict[str, tuple[str, str]]:
    """name -> (log path key, mutation kind) applied to a copied report tree."""
    return {
        "loopback-side": ("loopback-first", "side"),
        "loopback-reorder": ("loopback-first", "reorder"),
        "chunk-nibble": ("chunk-first", "payload-nibble"),
        "chunk-extra-row": ("chunk-second", "append"),
        "probe-binary-truncated": ("probe_binary", "truncate"),
        "build-stderr-appended": ("build_stderr", "append"),
    }


def _target(report: dict, report_path: Path, key: str) -> Path:
    if key in report["processes"]:
        return _artifact(report_path, report["processes"][key]["stdout"])
    if key == "probe_binary":
        return _artifact(report_path, report["log_paths"]["probe_binary"])
    if key in {"loopback-first", "chunk-first"}:
        name, repeat = key.split("-")
        return _artifact(report_path, report["documents"][name]["log_paths"][repeat]["stdout"])
    return _artifact(report_path, report["log_paths"][key])


def _mutate_artifact(target: Path, kind: str) -> bytes:
    original = target.read_bytes()
    if kind == "append":
        target.write_bytes(original + b"mutation\n")
    elif kind == "truncate":
        target.write_bytes(original[:-1])
    elif kind == "side":
        rows = _rows(original)
        index = next(index for index, line in enumerate(rows) if line.startswith("dispatch\t"))
        row = rows[index].split("\t")
        rows[index] = "\t".join([row[0], "04", "a(hg)", "hg"])
        target.write_bytes(_encode(rows))
    elif kind == "reorder":
        rows = _rows(original)
        indexes = [index for index, line in enumerate(rows) if line.startswith("dispatch\t")]
        rows[indexes[0]], rows[indexes[1]] = rows[indexes[1]], rows[indexes[0]]
        target.write_bytes(_encode(rows))
    elif kind == "payload-nibble":
        rows = _rows(original)
        row = rows[2].split("\t")
        value = row[5]
        row[5] = value[:-1] + format(int(value[-1], 16) ^ 1, "x")
        rows[2] = "\t".join(row)
        target.write_bytes(_encode(rows))
    else:
        raise ValueError("unknown artifact mutation")
    return original


def protocol_guards(report_path: Path, report: dict, root: Path = ROOT) -> dict:
    """Every mutation must be rejected; a guard only passes when it rejects."""
    results = []
    for name, mutated in report_mutations(report).items():
        try:
            verify_report(report_path, report=mutated, root=root, _quiet=True)
        except (OSError, ValueError):
            results.append({"kind": "report-" + name, "accepted": True})
        else:
            results.append({"kind": "report-" + name, "accepted": False})

    if report.get("status") in {"pass", "fail"}:
        copy = report_path.parent.parent / (report_path.parent.name + "-protocol")
        if copy.exists():
            shutil.rmtree(copy)
        shutil.copytree(report_path.parent, copy)
        try:
            copy_report = copy / "report.json"
            for name, (key, kind) in _artifact_mutations().items():
                target = _target(report, copy_report, key)
                original = _mutate_artifact(target, kind)
                try:
                    verify_report(copy_report, root=root, _quiet=True)
                except (OSError, ValueError):
                    results.append({"kind": "artifact-" + name, "accepted": True})
                else:
                    results.append({"kind": "artifact-" + name, "accepted": False})
                finally:
                    target.write_bytes(original)
        finally:
            shutil.rmtree(copy)

        reference = fixture_reference(root)
        retained = {name: _artifact(
            report_path, report["documents"][name]["log_paths"]["first"]["stdout"]
        ).read_bytes() for name in DOCUMENTS}
        for name, mutation in document_mutations(reference).items():
            raw, kind = mutation["bytes"], mutation["kind"]
            try:
                {"loopback": nsc.parse_loopback, "chunk": nsc.parse_chunk,
                 "dispatch": nsc.parse_dispatch}[kind](raw)
            except ValueError:
                semantic = True
            else:
                semantic = False
            try:
                nsc.fixture_check(**{mutation["override"]: raw})
            except ValueError:
                pinned = True
            else:
                pinned = False
            entry = {"kind": "document-" + name, "semantic": semantic, "pinned": pinned}
            if kind in DOCUMENTS:
                comparison = compare(retained[kind], raw)
                entry["mismatch_count"] = comparison["mismatch_count"]
                entry["accepted"] = semantic and pinned and comparison["mismatch_count"] > 0
            else:
                entry["accepted"] = semantic and pinned
            results.append(entry)

    summary = {"report": str(report_path), "results": results,
               "failures": [result for result in results if not result["accepted"]]}
    (report_path.parent / "protocol-review.json").write_text(
        json.dumps(summary, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    if summary["failures"]:
        raise ValueError("network-server protocol guard did not reject: "
                         + ", ".join(result["kind"] for result in summary["failures"]))
    return summary


def protocol(path, root: Path = ROOT) -> dict:
    report_path = Path(path).resolve(strict=True)
    report = json.loads(report_path.read_text(encoding="utf-8"))
    verify_report(report_path, root=root)
    summary = protocol_guards(report_path, report, root)
    print(f"PASS: saved network-server evidence; mutations rejected={len(summary['results'])}")
    return summary


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--protocol", action="store_true",
                        help="run the synthetic mutation rejection checks")
    args = parser.parse_args()
    try:
        verify_report(args.report, protocol=args.protocol)
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as error:
        print("invalid network-server report: " + str(error), file=sys.stderr)
        raise SystemExit(1)
    print("PASS: saved network-server evidence"
          + ("; every mutation rejected" if args.protocol else ""))
    raise SystemExit(0)
