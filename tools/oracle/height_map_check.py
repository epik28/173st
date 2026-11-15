#!/usr/bin/env python3
"""Capture twice and verify incremental HeightMap results against the fixture."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURE_DIR = ROOT / "tests/fixtures/height_map"
FIXTURE = FIXTURE_DIR / "native.tsv"
AUDIT = FIXTURE_DIR / "native.audit.json"
ORACLE = ROOT / "tools/oracle/src/HeightMapOracle.java"
HELPER = ROOT / "tools/oracle/src/LightUpdateOracle.java"
PINNED_JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
NATIVE_CLASSES = ("fd", "lm", "uu", "wi")


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def fixture_expectations() -> tuple[bytes, list[list[str]]]:
    raw = FIXTURE.read_bytes()
    rows: list[list[str]] = []
    names: set[str] = set()
    for line_no, line in enumerate(raw.decode("ascii").splitlines(), start=1):
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 9:
            raise ValueError(f"invalid HeightMap fixture row {line_no}: expected 9 fields")
        name, x, y, z, old_height, new_id, edits, expected, native = fields
        if name in names:
            raise ValueError(f"duplicate HeightMap fixture scenario {name}")
        names.add(name)
        values = [int(value) for value in (x, y, z, old_height, new_id, expected, native)]
        x, y, z, old_height, new_id, expected, native = values
        if not (0 <= x < 16 and 0 <= z < 16 and 0 <= y < 128):
            raise ValueError(f"fixture coordinates out of bounds for {name}")
        if not (0 <= old_height <= 128 and expected == native and 0 <= native <= 128):
            raise ValueError(f"fixture result/provenance mismatch for {name}")
        if edits != "-":
            for edit in edits.split(";"):
                parts = edit.split(",")
                if len(parts) != 4:
                    raise ValueError(f"malformed post-edit cell list for {name}")
                ex, ey, ez, eid = map(int, parts)
                if not (0 <= ex < 16 and 0 <= ez < 16 and 0 <= ey < 128 and 0 <= eid <= 255):
                    raise ValueError(f"post-edit cell out of bounds for {name}")
        rows.append([name, str(x), str(y), str(z), str(old_height), str(new_id), str(native)])
    if not rows:
        raise ValueError("HeightMap fixture has no cases")
    return raw, rows


def run_once(jar: Path, classes: Path) -> bytes:
    classpath = os.pathsep.join((str(classes), str(jar)))
    proc = subprocess.run(
        ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp", classpath,
         "HeightMapOracle", str(jar)],
        check=True,
        capture_output=True,
        timeout=60,
    )
    return proc.stdout


def validate_capture(raw: bytes, expected_rows: list[list[str]]) -> None:
    lines = raw.decode("ascii").splitlines()
    expected_header = [
        f"# jar_sha256={PINNED_JAR_SHA}",
        "# source=lm.a block edit -> lm.g column recompute; synthetic LightUpdateOracle world; no file backend",
    ]
    if lines[:2] != expected_header:
        raise ValueError("native HeightMap capture header does not match pinned provenance")
    actual_rows: list[list[str]] = []
    for line in lines[2:]:
        fields = line.split("\t")
        if len(fields) != 8 or fields[0] != "edit":
            raise ValueError(f"malformed native HeightMap row: {line!r}")
        actual_rows.append(fields[1:7] + [fields[7]])
    if actual_rows != expected_rows:
        raise AssertionError("native HeightMap values differ from the checked fixture projection")


def capture(jar: Path) -> tuple[bytes, dict]:
    jar = jar.resolve(strict=True)
    jar_bytes = jar.read_bytes()
    jar_hash = sha(jar_bytes)
    if jar_hash != PINNED_JAR_SHA:
        raise ValueError(f"pinned Beta 1.7.3 client JAR hash mismatch: {jar_hash}")

    with tempfile.TemporaryDirectory(prefix="height-map-oracle-") as temp:
        classes = Path(temp) / "classes"
        classes.mkdir()
        subprocess.run(
            ["javac", "-cp", str(jar), "-d", str(classes), str(HELPER), str(ORACLE)],
            check=True,
            capture_output=True,
            timeout=40,
        )
        first = run_once(jar, classes)
        second = run_once(jar, classes)

    if first != second:
        raise AssertionError("two independent native HeightMap captures differ")
    fixture, expected_rows = fixture_expectations()
    validate_capture(first, expected_rows)
    with zipfile.ZipFile(jar) as archive:
        class_hashes = {name: sha(archive.read(f"{name}.class")) for name in NATIVE_CLASSES}
    audit = {
        "jar_sha256": jar_hash,
        "native_class_sha256": class_hashes,
        "oracle_source_sha256": sha(ORACLE.read_bytes()),
        "helper_source_sha256": sha(HELPER.read_bytes()),
        "checker_source_sha256": sha(Path(__file__).read_bytes()),
        "fixture_sha256": sha(fixture),
        "capture_sha256": sha(first),
        "capture_runs": 2,
        "repeat_identical": True,
        "native_path": "lm.a(int,int,int,int,int) -> lm.g(int,int,int)",
        "world": "synthetic in-memory LightUpdateOracle.W with nine initialized chunks; native file/save backend unused",
        "rows": len(expected_rows),
        "limitations": [
            "models the incremental block-edit HeightMap path only",
            "does not model full lm.c() rebuild, lighting persistence, block entities, or world-file writes",
        ],
    }
    return first, audit


def verify(jar: Path, write_audit: bool = False) -> dict:
    output, audit = capture(jar)
    if write_audit:
        AUDIT.write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    else:
        if not AUDIT.exists() or json.loads(AUDIT.read_text(encoding="utf-8")) != audit:
            raise AssertionError("native HeightMap provenance differs from retained audit metadata")
    return audit


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "jar",
        nargs="?",
        type=Path,
        default=(ROOT.parent / ".local/minecraft/client-b1.7.3.jar"),
        help="pinned Beta 1.7.3 client JAR (defaults to the repository sibling .local path)",
    )
    parser.add_argument("--write-audit", action="store_true", help="write provenance metadata after fixture verification")
    args = parser.parse_args()
    print(json.dumps(verify(args.jar, args.write_audit), indent=2, sort_keys=True))
