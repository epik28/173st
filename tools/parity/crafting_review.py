"""Verify retained CRAFTS-001 evidence and prove mutation sensitivity.

``verify_crafting`` re-checks a saved report against the frozen fixture, the
pinned JAR, the retained process logs and a fresh execution of the comparator.
``mutation_checks`` applies synthetic tampering (changed field, reordered,
missing and extra rows, wrong hashes and a missing process) and requires every
mutation to be rejected; none of these checks weakens the comparison.
"""
import argparse
import json
from pathlib import Path
import shutil
import sys
import tempfile

try:
    from crafting_run import (CASE_COUNT, INPUT, JAR_SHA, NATIVE, PROBE,
                              PROVENANCE, ROOT, SCENARIO_ID, SOURCE, AUDIT,
                              CraftingError, compare, expected_commands,
                              sha256, source_snapshot)
except ImportError:  # pragma: no cover - imported as tools.parity.crafting_review
    from tools.parity.crafting_run import (CASE_COUNT, INPUT, JAR_SHA, NATIVE,
                                           PROBE, PROVENANCE, ROOT, SCENARIO_ID,
                                           SOURCE, AUDIT, CraftingError, compare,
                                           expected_commands, sha256, source_snapshot)


def _artifact(report_path, value):
    path = Path(value)
    if not path.is_absolute():
        path = report_path.parent / path
    resolved = path.resolve(strict=True)
    if not resolved.is_relative_to(report_path.parent.resolve()):
        raise CraftingError("retained artifact escapes its report directory")
    return resolved


def _relocate(value, old, new):
    if isinstance(value, str):
        return value.replace(str(old), str(new))
    if isinstance(value, dict):
        return {key: _relocate(item, old, new) for key, item in value.items()}
    if isinstance(value, list):
        return [_relocate(item, old, new) for item in value]
    return value


def verify_crafting(report_path, root=ROOT):
    """Verify a saved report; raise CraftingError/ValueError on any defect."""
    report_path = Path(report_path).resolve(strict=True)
    report = json.loads(report_path.read_text(encoding="utf-8"))
    _verify(report_path, report, Path(root))
    return {
        "status": report["status"],
        "case_count": report["case_count"],
        "mismatch_count": report["mismatch_count"],
        "reference_sha256": report["reference_output_sha256"],
        "rust_sha256": report["rust_output_sha256"],
        "verified_processes": len(report["processes"]),
    }


def _verify(report_path, report, root):
    root = Path(root).resolve()
    expected_root = (root / "artifacts/parity/crafting").resolve()
    if not report_path.is_relative_to(expected_root) or report_path.name != "report.json":
        raise CraftingError("report is outside the retained crafting artifact tree")
    if (report.get("schema_version") != 1 or report.get("suite") != "crafting"
            or report.get("scenario_id") != SCENARIO_ID):
        raise CraftingError("unsupported crafting report schema/scenario")
    if report.get("status") != "pass":
        raise CraftingError("a completed, passing crafting report is required")
    if (report.get("case_count") != CASE_COUNT or report.get("mismatch_count") != 0
            or report.get("variant_disagreement_count") != 0):
        raise CraftingError("report coverage or mismatch count differs from the frozen contract")
    if report.get("first_mismatch") is not None or report.get("first_variant_disagreement") is not None:
        raise CraftingError("passing report unexpectedly records a mismatch")

    before, after = report.get("source_hashes"), report.get("source_hashes_after")
    if not isinstance(before, dict) or before != after or before != source_snapshot(root):
        raise CraftingError("tracked inputs/sources differ from the recorded snapshot")
    for relative, digest in before.items():
        if digest is not None:
            source = root / relative
            if not source.is_file() or sha256(source.read_bytes()) != digest:
                raise CraftingError("recorded source digest differs: " + relative)

    processes = report.get("processes")
    if not isinstance(processes, dict) or not processes:
        raise CraftingError("report process audit missing")
    commands = expected_commands(root, report_path.parent, None)
    for label in commands:
        process = processes.get(label)
        if not isinstance(process, dict):
            raise CraftingError("required process is missing: " + label)
        if (process.get("returncode") != 0 or process.get("error") is not None
                or process.get("timeout") is not False or process.get("cwd") != str(root)):
            raise CraftingError("process did not complete cleanly: " + label)
        if process.get("command") != commands[label]:
            raise CraftingError("recorded command differs: " + label)
        for stream in ("stdout", "stderr"):
            expected = str(report_path.parent / f"{label}.{stream}")
            if process.get(stream) != expected or report.get("log_paths", {}).get(label + "." + stream) != expected:
                raise CraftingError("process log path differs: " + label + "." + stream)
            raw = _artifact(report_path, process[stream]).read_bytes()
            if sha256(raw) != process.get(stream + "_sha256"):
                raise CraftingError("process log hash differs: " + label + "." + stream)
    if b"PASS:" not in Path(processes["java-check"]["stdout"]).read_bytes():
        raise CraftingError("native checker did not report PASS")

    runtime = report.get("runtime_versions", {})
    for tool in ("python", "java", "javac", "rustc", "cargo"):
        label = "version-" + tool
        if label not in processes or tool not in runtime or not runtime[tool]:
            raise CraftingError("runtime version evidence missing: " + tool)

    if report.get("reference_jar_sha256") != JAR_SHA:
        raise CraftingError("report is not bound to the pinned client JAR")
    jar = root.parent / ".local/minecraft/client-b1.7.3.jar"
    if not jar.is_file() or sha256(jar.read_bytes()) != JAR_SHA:
        raise CraftingError("pinned client JAR is absent or changed")
    audit = json.loads((root / AUDIT).read_text(encoding="utf-8"))
    if (report.get("class_sha256") != audit.get("class_sha256")
            or report.get("adapter_sha256") != audit.get("source_sha256")):
        raise CraftingError("native class/adapter hashes differ from the C01 audit")
    if report.get("probe_sha256") != sha256((root / PROBE).read_bytes()):
        raise CraftingError("Rust probe source hash differs")
    native = (root / NATIVE).read_bytes()
    input_data = (root / INPUT).read_bytes()
    if (native != input_data or report.get("fixture_sha256") != sha256(native)
            or sha256(native) != "fd43f11455c9d138fc7dadc9595485bd1fc0341ae4aae4aef87888ccf4c47c49"):
        raise CraftingError("native fixture or byte-copy differs from the frozen C01 input")
    if report.get("input_sha256") != sha256(input_data):
        raise CraftingError("report input hash differs")
    if not (root / PROVENANCE).is_file():
        raise CraftingError("C01 provenance is missing")

    reference = _artifact(report_path, report.get("log_paths", {}).get("reference_output", "")).read_bytes()
    if reference != native or sha256(reference) != report.get("reference_output_sha256"):
        raise CraftingError("retained native reference output differs from the frozen fixture")
    binary = _artifact(report_path, report.get("log_paths", {}).get("rust_binary", ""))
    if sha256(binary.read_bytes()) != report.get("rust_binary_sha256"):
        raise CraftingError("retained Rust binary digest differs")
    rust = _artifact(report_path, report.get("log_paths", {}).get("rust_output", "")).read_bytes()
    repeat = _artifact(report_path, report["log_paths"]["rust-repeat.stdout"]).read_bytes()
    if (rust != repeat or sha256(rust) != report.get("rust_output_sha256")
            or sha256(repeat) != report.get("rust_repeat_output_sha256")):
        raise CraftingError("Rust output is not deterministic or its hash differs")
    if sha256(input_data) != report.get("input_sha256") or sha256(native) != report.get("reference_output_sha256"):
        raise CraftingError("fixture/result digests disagree")

    comparison = compare(native, rust)
    for key in ("case_count", "mismatch_count", "first_mismatch", "probe_case_count",
                "variant_counts", "variant_disagreement_count", "first_variant_disagreement"):
        if report.get(key) != comparison[key]:
            raise CraftingError("stored comparison summary differs: " + key)
    if (comparison["mismatch_count"] != 0 or comparison["first_mismatch"] is not None
            or comparison["variant_disagreement_count"] != 0
            or comparison["first_variant_disagreement"] is not None):
        raise CraftingError("recomputed comparison is not a clean pass")
    if report.get("rust_dirty") is not False or not isinstance(report.get("rust_revision"), str) or len(report["rust_revision"]) != 40:
        raise CraftingError("comparison is not bound to a clean committed Rust revision")


def mutation_checks(report_path):
    """Prove the verifier rejects six synthetic evidence mutations."""
    report_path = Path(report_path).resolve(strict=True)
    original = report_path.parent
    original_report = json.loads(report_path.read_text(encoding="utf-8"))
    parent = original.parent
    with tempfile.TemporaryDirectory(prefix="mutation-", dir=parent) as temporary:
        directory = Path(temporary)
        shutil.copytree(original, directory, dirs_exist_ok=True)
        base = _relocate(original_report, original, directory)
        (directory / "report.json").write_text(json.dumps(base, indent=2) + "\n", encoding="utf-8")
        verify_crafting(directory / "report.json")  # baseline must be valid

        def attempt(name, mutate):
            shutil.rmtree(directory)
            shutil.copytree(original, directory)
            report = _relocate(original_report, original, directory)
            mutate(directory, report)
            (directory / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
            try:
                verify_crafting(directory / "report.json")
            except (CraftingError, ValueError, KeyError, OSError, json.JSONDecodeError):
                return True
            raise AssertionError(f"mutation was accepted: {name}")

        def positive_rows(data):
            rows = data.splitlines(keepends=True)
            return [index for index, row in enumerate(rows[2:], 2)
                    if row.split(b"\t")[1] == b"positive"]

        def resolve_outputs(directory, report, mutate):
            for label in ("rust-run", "rust-repeat"):
                path = Path(report["processes"][label]["stdout"])
                data = path.read_bytes()
                data = mutate(data)
                path.write_bytes(data)
                report["processes"][label]["stdout_sha256"] = sha256(data)
                report["rust_output_sha256"] = sha256(data)
                report["rust_repeat_output_sha256"] = sha256(data)

        def changed_field(directory, report):
            def edit(data):
                rows = data.splitlines(keepends=True)
                index = positive_rows(data)[0]
                fields = rows[index].rstrip(b"\n").split(b"\t")
                fields[5] = str(int(fields[5]) + 1).encode("ascii")
                rows[index] = b"\t".join(fields) + b"\n"
                return b"".join(rows)
            resolve_outputs(directory, report, edit)

        def reordered_row(directory, report):
            def edit(data):
                rows = data.splitlines(keepends=True)
                first, second = positive_rows(data)[:2]
                rows[first], rows[second] = rows[second], rows[first]
                return b"".join(rows)
            resolve_outputs(directory, report, edit)

        def missing_row(directory, report):
            def edit(data):
                rows = data.splitlines(keepends=True)
                del rows[positive_rows(data)[0]]
                return b"".join(rows)
            resolve_outputs(directory, report, edit)

        def extra_row(directory, report):
            def edit(data):
                rows = data.splitlines(keepends=True)
                index = positive_rows(data)[0]
                rows.insert(index + 1, rows[index])
                return b"".join(rows)
            resolve_outputs(directory, report, edit)

        def wrong_hash(directory, report):
            report["reference_output_sha256"] = "0" * 64

        def missing_process(directory, report):
            del report["processes"]["rust-run"]

        checks = [
            attempt("changed field", changed_field),
            attempt("reordered row", reordered_row),
            attempt("missing row", missing_row),
            attempt("extra row", extra_row),
            attempt("wrong hash", wrong_hash),
            attempt("missing process", missing_process),
        ]
    return sum(checks)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--mutations", action="store_true",
                        help="also run synthetic mutation-rejection checks")
    args = parser.parse_args(argv)
    try:
        summary = verify_crafting(args.report)
        count = mutation_checks(args.report) if args.mutations else 0
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as error:
        print(f"invalid crafting evidence: {error}", file=sys.stderr)
        return 1
    print(f"PASS: saved crafting evidence; mutations rejected={count}; "
          f"cases={summary['case_count']}; mismatches={summary['mismatch_count']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
