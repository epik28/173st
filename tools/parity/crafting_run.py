"""Strict CRAFTS-001 crafting registry parity runner.

Two independent native captures of the original recipe registry are produced by
``tools/oracle/crafting_registry_check.py`` (which compiles and runs the pinned
Java adapter twice and re-verifies the frozen fixture).  The very same frozen
TSV is then fed to the Rust ``crafting_registry_probe`` and the 151 ordered
positive results are compared byte-for-byte with the native registry results.
No comparison is weakened to obtain ``pass``.
"""
import argparse
from collections import Counter
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import time

try:
    import run as parity
except ImportError:  # pragma: no cover - imported as tools.parity.crafting_run
    from tools.parity import run as parity

try:
    from tools.oracle import crafting_registry_check as checker
except ImportError:  # pragma: no cover - direct script execution
    sys.path.insert(0, str(parity.ROOT / "tools/oracle"))
    import crafting_registry_check as checker

ROOT = parity.ROOT
FIXTURES = Path("tests/fixtures/crafting_registry")
NATIVE = FIXTURES / "native.tsv"
INPUT = FIXTURES / "input.tsv"
LIMITS = FIXTURES / "limits.tsv"
AUDIT = FIXTURES / "audit.json"
PROVENANCE = FIXTURES / "provenance.md"
CHECKER = Path("tools/oracle/crafting_registry_check.py")
SOURCE = Path("tools/oracle/src/RecipeRegistryOracle.java")
PROBE = Path("crates/beta-core/examples/crafting_registry_probe.rs")
EXAMPLE = "crafting_registry_probe"

JAR_SHA = checker.JAR_SHA
PROBE_HEADER = "#CRAFTING_REGISTRY_PROBE"
ROW_HEADER = "#case\tvariant\twidth\theight\tcells\tresult_id\tresult_count\tresult_damage"
CASE_COUNT = 151  # native recipe rows compared for parity
EXPECTED_PROBE_ROWS = 683
VARIANTS = frozenset({"positive", "count_one", "wildcard_alt",
                      "extra_item", "wrong_metadata", "wrong_position"})
VARIANT_ORDER = ("positive", "count_one", "wildcard_alt",
                 "extra_item", "wrong_metadata", "wrong_position")
REQUIRED_PROCESSES = ("java-check", "rust-build", "rust-run", "rust-repeat",
                      "git-revision", "git-dirty")
SCENARIO_ID = "CRAFTS-001-native-recipe-registry"


class CraftingError(ValueError):
    """Malformed protocol input or a failed structural invariant."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def source_snapshot(root=ROOT):
    root = Path(root)
    paths = {NATIVE, INPUT, LIMITS, AUDIT, PROVENANCE, CHECKER, SOURCE, PROBE,
             Path("tools/parity/run.py"), Path("tools/parity/crafting_run.py"),
             Path("tools/parity/crafting_review.py"), Path("config/local.toml"),
             Path("Cargo.toml"), Path("Cargo.lock"), Path("rust-toolchain.toml")}
    for folder, patterns in (("crates", ("*.rs", "Cargo.toml")),
                             ("tools/oracle", ("*.java", "*.py")),
                             ("tools/parity", ("*.py",)),
                             (str(FIXTURES), ("*",))):
        for pattern in patterns:
            paths.update(p.relative_to(root) for p in (root / folder).rglob(pattern)
                         if p.is_file())
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in sorted(paths)}


def expected_commands(root, directory, binary):
    root, directory = Path(root), Path(directory)
    return {
        "java-check": [sys.executable, str(root / CHECKER)],
        "rust-build": ["cargo", "build", "--locked", "--offline", "-p", "beta-core",
                       "--example", EXAMPLE, "--message-format=json-render-diagnostics"],
        "rust-run": ["cargo", "run", "--locked", "--offline", "-p", "beta-core",
                     "--example", EXAMPLE],
        "rust-repeat": ["cargo", "run", "--locked", "--offline", "-p", "beta-core",
                        "--example", EXAMPLE],
        "git-revision": ["git", "rev-parse", "HEAD"],
        "git-dirty": ["git", "status", "--porcelain"],
    }


def parse_probe(output):
    """Parse and structurally validate the self-describing Rust probe output."""
    if not output or len(output) > 16 * 1024 * 1024:
        raise CraftingError("probe output is empty or exceeds the byte limit")
    try:
        text = output.decode("ascii")
    except UnicodeDecodeError as error:
        raise CraftingError("probe output must be ASCII") from error
    if "\r" in text or not text.endswith("\n"):
        raise CraftingError("probe output requires canonical LF endings and a final LF")
    lines = text[:-1].split("\n")
    if len(lines) != 2 + EXPECTED_PROBE_ROWS:
        raise CraftingError(f"probe output needs {2 + EXPECTED_PROBE_ROWS} lines, got {len(lines)}")
    header = lines[0].split("\t")
    if len(header) != 4 or header[0] != PROBE_HEADER or header[1] != "1":
        raise CraftingError("probe header is malformed")
    if not re.fullmatch(r"[0-9a-f]{64}", header[2]):
        raise CraftingError("probe native SHA field is malformed")
    if not header[3].isdecimal() or int(header[3]) != EXPECTED_PROBE_ROWS:
        raise CraftingError("probe case count differs from the frozen contract")
    if lines[1] != ROW_HEADER:
        raise CraftingError("probe row header differs")
    cases = []
    for position, line in enumerate(lines[2:]):
        fields = line.split("\t")
        if len(fields) != 8:
            raise CraftingError(f"probe row {position}: expected eight fields")
        index, variant, width, height, cells, rid, rcount, rdamage = fields
        if not index.isdecimal() or int(index) >= CASE_COUNT:
            raise CraftingError(f"probe row {position}: recipe index out of range")
        if variant not in VARIANTS:
            raise CraftingError(f"probe row {position}: unknown variant {variant!r}")
        if not width.isdecimal() or not height.isdecimal():
            raise CraftingError(f"probe row {position}: non-decimal grid size")
        grid_width, grid_height = int(width), int(height)
        if grid_width not in (2, 3) or grid_height not in (2, 3):
            raise CraftingError(f"probe row {position}: unsupported grid size")
        cell_values = cells.split(",")
        if len(cell_values) != grid_width * grid_height:
            raise CraftingError(f"probe row {position}: cells do not fill the declared grid")
        for cell in cell_values:
            if cell == "-":
                continue
            parts = cell.split(":")
            if len(parts) != 3 or not all(part.isdecimal() for part in parts):
                raise CraftingError(f"probe row {position}: malformed cell {cell!r}")
            if not 1 <= int(parts[0]) <= 65535 or not 1 <= int(parts[1]) <= 255 or int(parts[2]) > 15:
                raise CraftingError(f"probe row {position}: cell outside native domain")
        if (rid, rcount, rdamage) == ("-", "-", "-"):
            result = None
        elif all(field.isdecimal() for field in (rid, rcount, rdamage)):
            result = (rid, rcount, rdamage)
        else:
            raise CraftingError(f"probe row {position}: malformed result fields")
        cases.append({"index": int(index), "variant": variant, "width": grid_width,
                      "height": grid_height, "cells": cells, "result": result})
    previous = None
    for case in cases:
        order = (case["index"], VARIANT_ORDER.index(case["variant"]))
        if previous is not None and order <= previous:
            raise CraftingError("probe rows are not in canonical recipe/variant order")
        previous = order
    return header, cases


def compare(native_bytes, probe_output, native_rows=None):
    """Strict ordered comparison of 151 native rows with the Rust probe results.

    The native rows come from the freshly re-captured and verified C01 TSV.  The
    Rust side's ``positive`` rows are matched by recipe index, in order, and the
    ``result_id/result_count/result_damage`` fields must be exactly equal.
    ``count_one`` and ``wildcard_alt`` rows must agree with their positive
    counterpart (a Rust-side semantic invariant, not a native comparison).
    """
    rows = checker.parse_native(native_bytes) if native_rows is None else native_rows
    if len(rows) != CASE_COUNT:
        raise CraftingError(f"native registry must have {CASE_COUNT} rows")
    header, cases = parse_probe(probe_output)
    if header[2] != sha256(native_bytes):
        raise CraftingError("probe header native SHA differs from the verified fixture")
    positives = [case for case in cases if case["variant"] == "positive"]
    if len(positives) != CASE_COUNT:
        raise CraftingError(f"expected {CASE_COUNT} positive rows, got {len(positives)}")
    by_index = {}
    for case in positives:
        if case["index"] in by_index:
            raise CraftingError(f"duplicate positive row for recipe {case['index']}")
        by_index[case["index"]] = case
    mismatches, first = 0, None
    for recipe_index, recipe in enumerate(rows):
        case = positives[recipe_index]
        if case["index"] != recipe_index:
            raise CraftingError(f"positive rows are not in native order at {recipe_index}")
        expected = tuple(str(value) for value in recipe[5])
        observed = case["result"]
        if observed is None or observed != expected:
            mismatches += 1
            if first is None:
                first = {"recipe": recipe_index, "kind": recipe[1],
                         "reference": ":".join(expected),
                         "rust": None if observed is None else ":".join(observed)}
    variant_disagreements, first_variant = 0, None
    for case in cases:
        if case["variant"] in ("count_one", "wildcard_alt"):
            counterpart = by_index.get(case["index"])
            if counterpart is None or case["result"] != counterpart["result"]:
                variant_disagreements += 1
                if first_variant is None:
                    first_variant = {"recipe": case["index"], "variant": case["variant"],
                                     "positive": None if counterpart is None else counterpart["result"],
                                     "observed": case["result"]}
    return {
        "case_count": CASE_COUNT,
        "probe_case_count": len(cases),
        "mismatch_count": mismatches,
        "first_mismatch": first,
        "variant_disagreement_count": variant_disagreements,
        "first_variant_disagreement": first_variant,
        "variant_counts": dict(sorted(Counter(case["variant"] for case in cases).items())),
    }


def _record(directory, report, label, command, timeout, root, input_data=None):
    process = parity.run_process(command, cwd=root, directory=directory,
                                 label=label, timeout=timeout, input_data=input_data)
    report["processes"][label] = process
    for stream in ("stdout", "stderr"):
        report["log_paths"][label + "." + stream] = process[stream]
    if process["error"] or process["returncode"] != 0:
        raise parity.RunError(f"{label}: {process['error'] or 'exit ' + str(process['returncode'])}")
    return Path(process["stdout"]).read_bytes()


def run_crafting(root=ROOT, timeout=60):
    root = Path(root).resolve()
    started = time.monotonic()
    parent = parity.artifacts_root(root) / "parity/crafting"
    parent.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    report_path = directory / "report.json"
    report = {
        "schema_version": 1, "suite": "crafting", "scenario_id": SCENARIO_ID,
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "error", "reason": "comparison incomplete",
        "scope": "151 native Beta 1.7.3 recipe rows: ordered positive results, wildcard/count variants and near misses; no smelting, durability, hunger, save or GUI parity",
        "reference_side": "Pinned Beta 1.7.3 hk/is/tt/iz registry via reflective Java adapter",
        "reference_version": "Beta 1.7.3 client",
        "reference_jar_sha256": JAR_SHA,
        "runtime_versions": {}, "platform": platform.platform(),
        "toolchain": {"python": sys.version.split()[0]},
        "source_hashes": {}, "source_hashes_after": {},
        "input_sha256": None, "fixture_sha256": None, "probe_sha256": None,
        "class_sha256": {}, "adapter_sha256": {}, "rust_revision": None,
        "rust_dirty": None, "rust_binary_sha256": None,
        "case_count": CASE_COUNT, "mismatch_count": None, "first_mismatch": None,
        "reference_output_sha256": None, "rust_output_sha256": None,
        "rust_repeat_output_sha256": None,
        "comparison_policy": "exact ordered tab-separated result fields; positive probe rows matched to native recipe indices 0..150; no tolerance, normalization or subset selection",
        "fixture_origin": "tests/fixtures/crafting_registry/native.tsv (frozen C01 capture, verified by two fresh native runs)",
        "seed": None, "event_schedule": None,
        "processes": {}, "log_paths": {"report": str(report_path)},
        "duration_ms": None,
    }
    snapshot = {}
    try:
        snapshot = source_snapshot(root)
        report["source_hashes"] = snapshot
        native_bytes = (root / NATIVE).read_bytes()
        input_bytes = (root / INPUT).read_bytes()
        if native_bytes != input_bytes:
            raise parity.RunError("input.tsv is not a byte-identical copy of native.tsv")
        fixture_sha = sha256(native_bytes)
        if fixture_sha != checker.sha(native_bytes):
            raise parity.RunError("native fixture SHA disagrees")
        if fixture_sha != "fd43f11455c9d138fc7dadc9595485bd1fc0341ae4aae4aef87888ccf4c47c49":
            raise parity.RunError("native fixture SHA is not the frozen C01 SHA")
        audit = json.loads((root / AUDIT).read_bytes())
        if (audit.get("jar_sha256") != JAR_SHA
                or audit.get("recipe_count") != CASE_COUNT
                or audit.get("output_sha256") != fixture_sha
                or audit.get("capture_output_sha256") != [fixture_sha, fixture_sha]
                or audit.get("source_sha256", {}).get(SOURCE.name) != sha256((root / SOURCE).read_bytes())):
            raise parity.RunError("C01 audit does not bind the frozen native fixture")
        jar = checker.pinned_jar(checker.JAR)
        native_rows = checker.parse_native(native_bytes)
        report.update(fixture_sha256=fixture_sha, input_sha256=sha256(input_bytes),
                      jar_path=str(jar), class_sha256=dict(audit["class_sha256"]),
                      adapter_sha256=audit["source_sha256"],
                      probe_sha256=sha256((root / PROBE).read_bytes()))
        report["log_paths"].update(native_fixture=str(root / NATIVE),
                                   input=str(root / INPUT),
                                   audit=str(root / AUDIT))
        (directory / "input.tsv").write_bytes(input_bytes)
        (directory / "native.tsv").write_bytes(native_bytes)

        commands = expected_commands(root, directory, None)
        check_output = _record(directory, report, "java-check", commands["java-check"],
                               max(timeout, 120), root)
        if b"PASS:" not in check_output:
            raise parity.RunError("native checker did not report PASS")
        if sha256(jar.read_bytes()) != JAR_SHA:
            raise parity.RunError("pinned client JAR changed during the native check")

        report["rust_revision"] = _record(directory, report, "git-revision",
                                          commands["git-revision"], timeout, root).decode().strip()
        dirty = _record(directory, report, "git-dirty", commands["git-dirty"], timeout, root)
        report["rust_dirty"] = bool(dirty.strip())
        for tool, command in (("python", [sys.executable, "--version"]),
                              ("java", ["java", "-version"]),
                              ("javac", ["javac", "-version"]),
                              ("rustc", ["rustc", "--version"]),
                              ("cargo", ["cargo", "--version"])):
            raw = _record(directory, report, "version-" + tool, command, timeout, root)
            stderr = Path(report["processes"]["version-" + tool]["stderr"]).read_bytes()
            report["runtime_versions"][tool] = (raw + stderr).decode(errors="replace").strip()

        build = _record(directory, report, "rust-build", commands["rust-build"], timeout, root)
        binaries = [Path(obj["executable"]) for line in build.splitlines()
                    if (obj := json.loads(line)).get("reason") == "compiler-artifact"
                    and obj.get("target", {}).get("name") == EXAMPLE and obj.get("executable")]
        if len(binaries) != 1:
            raise parity.RunError("cargo did not identify exactly one crafting registry probe")
        binary = directory / EXAMPLE
        shutil.copy2(binaries[0], binary)
        report["rust_binary_sha256"] = sha256(binary.read_bytes())
        report["log_paths"]["rust_binary"] = str(binary)

        reference = native_bytes
        report["reference_output_sha256"] = sha256(reference)
        actual = _record(directory, report, "rust-run", commands["rust-run"],
                         timeout, root, input_data=input_bytes)
        repeat = _record(directory, report, "rust-repeat", commands["rust-repeat"],
                         timeout, root, input_data=input_bytes)
        report["rust_output_sha256"] = sha256(actual)
        report["rust_repeat_output_sha256"] = sha256(repeat)
        if actual != repeat:
            raise parity.RunError("Rust probe output is not deterministic across two runs")
        comparison = compare(native_bytes, actual, native_rows)
        report.update(comparison)
        clean = (comparison["mismatch_count"] == 0
                 and comparison["variant_disagreement_count"] == 0)
        report["status"] = "pass" if clean else "fail"
        report["reason"] = ("all 151 native recipe results match the Rust probe exactly"
                            if clean else "native crafting registry or probe variant mismatch")
        report["log_paths"].update(reference_output=str(directory / "native.tsv"),
                                   rust_output=str(directory / "rust-run.stdout"))
        if sha256(jar.read_bytes()) != JAR_SHA:
            raise parity.RunError("pinned client JAR changed during the Rust run")
    except (parity.RunError, OSError, ValueError, KeyError, TypeError,
            json.JSONDecodeError, subprocess.SubprocessError, checker.zipfile.BadZipFile) as error:
        report.update(status="error", reason=str(error))
    finally:
        after = source_snapshot(root)
        report["source_hashes_after"] = after
        if after != snapshot:
            report.update(status="error", reason="tracked inputs/sources changed during the run")
        for relative, digest in snapshot.items():
            if digest is not None:
                destination = directory / "sources" / relative
                destination.parent.mkdir(parents=True, exist_ok=True)
                source = root / relative
                if source.is_file():
                    destination.write_bytes(source.read_bytes())
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        report_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n",
                               encoding="utf-8")
    return report, report_path


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--timeout", type=float, default=60)
    parser.add_argument("--strict", action="store_true")
    args = parser.parse_args(argv)
    if not 0 < args.timeout < float("inf"):
        parser.error("--timeout must be positive and finite")
    report, path = run_crafting(timeout=args.timeout)
    print(f"{report['status']}: {report['reason']}\nreport: {path}")
    return parity.exit_code(report["status"], args.strict)


if __name__ == "__main__":
    raise SystemExit(main())
