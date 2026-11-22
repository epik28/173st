"""Strict Rust/native comparison for the bounded Beta 1.7.3 fluid tick corpus.

Probe protocol (frozen for the future Rust implementation):
  input  : case <name>; meta <id> <meta> <dim> <trigger> <action>; seed <seed>;
           100 ordered cell rows; zero or more queue rows; run <world_time>;
           optional direct <kind> <x> <y> <z> <id> row before `step`.
  output : result pending=<0/1>; ordered event rows; queue_after <entries>;
           100 ordered state rows; rng <count> <draw1;draw2;...>.
Comparison is exact ordered byte equality; there is no tolerance or normalization.
"""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.oracle import fluids_tick_corpus

ROOT = fluids_tick_corpus.ROOT
PROBE = Path("crates/beta-core/examples/fluids_tick_probe.rs")
SOURCES = (
    Path("crates/beta-core/src/lib.rs"),
    Path("crates/beta-core/src/fluids.rs"),
    Path("crates/beta-core/src/water.rs"),
    PROBE,
    Path("crates/beta-core/tests/fluids_tick_fixture.rs"),
    Path("tools/parity/fluids_tick_run.py"),
    Path("tools/parity/fluids_tick_review.py"),
    Path("tools/parity/run.py"),
    Path("Cargo.toml"),
    Path("Cargo.lock"),
    Path("config/local.toml"),
    Path("tools/oracle/fluids_tick_corpus.py"),
    Path("tools/oracle/src/FluidsTickOracle.java"),
    Path("tests/fixtures/fluids_tick/native.tsv"),
    Path("tests/fixtures/fluids_tick/input.tsv"),
    Path("tests/fixtures/fluids_tick/audit.json"),
)


class FluidsTickRunError(ValueError):
    pass


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def source_snapshot(root: Path) -> dict[str, str | None]:
    return {str(path): sha256((root / path).read_bytes()) if (root / path).is_file() else None
            for path in SOURCES}


def _initial_cells(case: dict) -> dict[str, tuple[int, int]]:
    cx = int(case["attrs"]["cx"])
    cy = int(case["attrs"]["cy"])
    cz = int(case["attrs"]["cz"])
    cells: dict[str, tuple[int, int]] = {}
    for y in range(cy + 1, cy - 3, -1):
        for z in range(cz - 2, cz + 3):
            for x in range(cx - 2, cx + 3):
                cells[f"{x},{y},{z}"] = (0, 0)
    for x, y, z, block_id, meta in case["inputs"]:
        cells[f"{x},{y},{z}"] = (block_id, meta)
    return cells


def _ordered(cells: dict[str, tuple[int, int]], case: dict) -> list[str]:
    cx, cy, cz = (int(case["attrs"][key]) for key in ("cx", "cy", "cz"))
    keys = [(x, y, z) for y in range(cy + 1, cy - 3, -1)
            for z in range(cz - 2, cz + 3) for x in range(cx - 2, cx + 3)]
    return [f"cell\t{x}\t{y}\t{z}\t{cells[f'{x},{y},{z}'][0]}\t{cells[f'{x},{y},{z}'][1]}"
            for x, y, z in keys]


def _input_bytes(case: dict, step: dict, previous: dict[str, tuple[int, int]] | None) -> bytes:
    attrs = case["attrs"]
    cells = _initial_cells(case) if previous is None else previous
    lines = [f"case\t{case['name']}",
             f"meta\t{attrs['id']}\t{attrs['meta']}\t{attrs['dim']}\t{attrs['trigger']}\t{attrs['action']}",
             f"seed\t{attrs['seed']}"]
    lines.extend(_ordered(cells, case))
    for tick in step["queue_before"]:
        lines.append("queue\t" + "\t".join(str(value) for value in tick))
    lines.append(f"run\t{step['world_time']}")
    if case["direct"] is not None:
        lines.append("direct\t" + "\t".join(str(value) for value in case["direct"][1:]))
    return ("\n".join(lines) + "\n").encode("ascii")


def _expected_bytes(case: dict, step: dict) -> bytes:
    lines = [f"result\tpending={1 if step['pending'] else 0}"]
    lines.extend("\t".join(event) for event in step["events"])
    queue = ",".join(":".join(str(value) for value in tick) for tick in step["queue_after"])
    lines.append(f"queue_after\t{queue}")
    attrs = case["attrs"]
    cx, cy, cz = (int(attrs[key]) for key in ("cx", "cy", "cz"))
    for y in range(cy + 1, cy - 3, -1):
        for z in range(cz - 2, cz + 3):
            for x in range(cx - 2, cx + 3):
                block_id, meta = step["state"][f"{x},{y},{z}"]
                lines.append(f"state\t{x}\t{y}\t{z}\t{block_id}\t{meta}")
    draws = ";".join(str(value) for value in step["rng_draws"])
    lines.append(f"rng\t{len(step['rng_draws'])}\t{draws}")
    return ("\n".join(lines) + "\n").encode("ascii")


def run_fluids_tick(root: Path = ROOT, timeout: int = 120) -> tuple[dict, Path]:
    root = root.resolve()
    reference = fluids_tick_corpus.fixture_check()
    before = source_snapshot(root)
    parent = root / "artifacts/parity/fluids-tick"
    parent.mkdir(parents=True, exist_ok=True)
    run_dir = Path(tempfile.mkdtemp(prefix="run-", dir=parent))
    report_path = run_dir / "report.json"
    report = {
        "schema_version": 1,
        "suite": "fluids-tick",
        "scenario_id": "FLUIDS-001-bounded-v1",
        "scope": "bounded native om/nx/fd water+lava block ticks on synthetic in-memory chunks; no Rust engine integration",
        "reference_side": "Original Beta 1.7.3 client om/nx/fd native fluid ticks",
        "reference_jar_sha256": fluids_tick_corpus.JAR_SHA,
        "native_fixture_sha256": reference["native_sha256"],
        "native_input_sha256": reference["input_sha256"],
        "native_event_count": reference["events"],
        "case_count": reference["case_count"],
        "state_count": reference["state_count"],
        "case_groups": {group: sum(1 for name in fluids_tick_corpus.SCENES
                                    if fluids_tick_corpus.GROUP_BY_SCENE[name] == group)
                        for group in ("water", "lava", "queue", "boundary")},
        "input_fixture_sha256": sha256((root / "tests/fixtures/fluids_tick/input.tsv").read_bytes()),
        "comparison_policy": "exact ordered bytes; no tolerance or normalization",
        "source_hashes": before,
        "source_hashes_after": None,
        "probe_present": (root / PROBE).is_file(),
        "status": "error",
        "reason": "comparison not completed",
        "rust_revision": None,
        "rust_dirty": None,
        "rust_binary_sha256": None,
        "reference_output_sha256": None,
        "rust_output_sha256": None,
        "mismatch_count": None,
        "first_mismatch": None,
        "tick_count": 0,
        "duration_ms": None,
        "log_paths": {"report": str(report_path)},
    }
    started = time.monotonic()
    try:
        if not report["probe_present"]:
            report.update(status="not_implemented",
                          reason="Rust fluids_tick_probe source is absent; native fixture audited but no comparison performed")
            return report, report_path

        # A probe exists: exercise the live native side and the strict comparison.
        native = fluids_tick_corpus.verify_live(write=False)
        report["native_live"] = native
        report["reference_output_sha256"] = reference["native_sha256"]
        logs = run_dir / "logs"
        logs.mkdir()
        build = subprocess.run(
            ["cargo", "build", "--quiet", "--locked", "--offline", "-p", "beta-core",
             "--example", "fluids_tick_probe"],
            cwd=root, capture_output=True, timeout=timeout)
        (logs / "build.stdout").write_bytes(build.stdout)
        (logs / "build.stderr").write_bytes(build.stderr)
        if build.returncode or build.stderr:
            raise FluidsTickRunError("probe build failed: " + build.stderr.decode(errors="replace")[-2000:])
        binary = root / "target/debug/examples/fluids_tick_probe"
        if not binary.is_file():
            raise FluidsTickRunError("probe binary missing after successful build")
        report["rust_binary_sha256"] = sha256(binary.read_bytes())
        # Retain the exact binary beside the report so an independent verifier
        # can re-hash it without depending on a later rebuild of target/.
        retained_binary = logs / "fluids_tick_probe"
        shutil.copyfile(binary, retained_binary)
        retained_binary.chmod(0o700)
        report["log_paths"]["probe_binary"] = "logs/fluids_tick_probe"

        mismatches = []
        executions = 0
        for case in reference["cases"]:
            previous = None
            for index, step in enumerate(case["steps"]):
                data = _input_bytes(case, step, previous)
                output = subprocess.run([str(binary)], cwd=root, input=data,
                                        capture_output=True, timeout=timeout)
                executions += 1
                label = "%s-%02d" % (case["name"], index)
                (logs / (label + ".stdin")).write_bytes(data)
                (logs / (label + ".stdout")).write_bytes(output.stdout)
                (logs / (label + ".stderr")).write_bytes(output.stderr)
                expected = _expected_bytes(case, step)
                if output.returncode or output.stderr or output.stdout != expected:
                    first = next((i for i, pair in enumerate(zip(output.stdout, expected))
                                  if pair[0] != pair[1]), min(len(output.stdout), len(expected)))
                    mismatches.append({"case": case["name"], "step": index,
                                       "returncode": output.returncode,
                                       "first_differing_byte": first,
                                       "expected_bytes": len(expected),
                                       "actual_bytes": len(output.stdout)})
                previous = step["state"]
        report["tick_count"] = executions
        report["mismatch_count"] = len(mismatches)
        report["first_mismatch"] = mismatches[0] if mismatches else None
        report.update(status="fail" if mismatches else "pass",
                      reason=("%d fluid tick mismatch(es)" % len(mismatches)) if mismatches
                      else "all bounded fluid tick transcripts match")
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        report.update(status="error", reason=str(error))
    finally:
        try:
            after = source_snapshot(root)
            report["source_hashes_after"] = after
            if after != before:
                report.update(status="error", reason="sources or pinned fixtures changed during comparison")
        except OSError as error:
            report.update(status="error", reason="cannot verify sources after comparison: " + str(error))
        report["duration_ms"] = round((time.monotonic() - started) * 1000, 3)
        report_path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    if report["status"] in {"fail", "error"}:
        raise FluidsTickRunError(report["reason"] + "; inspect " + str(report_path))
    return report, report_path


def probe_status(root: Path = ROOT) -> tuple[str, str]:
    """Pure probe-availability classification (no native execution required)."""
    if (root / PROBE).is_file():
        return "available", "Rust fluids_tick_probe source is present"
    return "not_implemented", "Rust fluids_tick_probe source is absent; a strict comparison cannot be performed"


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--timeout", type=float, default=120)
    args = parser.parse_args()
    report, path = run_fluids_tick(timeout=args.timeout)
    print("%s: %s\nreport: %s" % (report["status"], report["reason"], path))
    raise SystemExit(int(report["status"] not in {"pass", "not_implemented"}))
