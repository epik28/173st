#!/usr/bin/env python3
"""Capture native Beta player save tags twice and compare with their fixture."""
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
FIXTURE_DIR = ROOT / "tests/fixtures/player_save_state"
FIXTURE = FIXTURE_DIR / "native.tsv"
AUDIT = FIXTURE_DIR / "native.audit.json"
ORACLE = ROOT / "tools/oracle/src/PlayerSaveStateOracle.java"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
CLASSES = ("sn", "ls", "gs", "fd", "ei", "nu", "sp", "sz", "iz")


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def capture(jar: Path) -> tuple[bytes, dict]:
    jar = jar.resolve(strict=True)
    jar_data = jar.read_bytes()
    jar_hash = sha(jar_data)
    if jar_hash != JAR_SHA:
        raise ValueError(f"pinned Beta 1.7.3 JAR hash mismatch: {jar_hash}")

    with tempfile.TemporaryDirectory(prefix="player-save-state-") as temp:
        classes = Path(temp) / "classes"
        classes.mkdir()
        subprocess.run(
            ["javac", "-cp", str(jar), "-d", str(classes), str(ORACLE)],
            check=True,
            capture_output=True,
            timeout=40,
        )
        classpath = os.pathsep.join((str(classes), str(jar)))
        command = ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp", classpath,
                   "PlayerSaveStateOracle", str(jar)]
        first = subprocess.run(command, check=True, capture_output=True, timeout=60).stdout
        second = subprocess.run(command, check=True, capture_output=True, timeout=60).stdout
    if first != second:
        raise AssertionError("independent native player-save captures differ")

    lines = first.decode("ascii").splitlines()
    if not lines or lines[0] != "# native player saver: sn.d -> ls.b -> gs.b; memory-only synthetic player":
        raise ValueError("native player-save fixture header mismatch")
    expected = {
        "list\tPos\t6\t3",
        "pos\t0\t6\tbfb999999999999a",
        "pos\t1\t6\t4050400000000000",
        "pos\t2\t6\t403019999999999a",
        "short\tHealth\t2\t17",
        "short\tAir\t2\t321",
        "short\tFire\t2\t-80",
        "list\tInventory\t10\t3",
        "item\t1\t0\t2\t1\t1\t5\t2\t0",
        "item\t1\t35\t2\t17\t1\t2\t2\t3",
        "item\t1\t100\t2\t298\t1\t1\t2\t7",
    }
    if set(lines[1:]) != expected or len(lines[1:]) != len(expected):
        raise AssertionError("native player-save tags differ from the pinned schema fixture")

    with zipfile.ZipFile(jar) as archive:
        class_hashes = {name: sha(archive.read(f"{name}.class")) for name in CLASSES}
    audit = {
        "jar_sha256": jar_hash,
        "native_class_sha256": class_hashes,
        "oracle_source_sha256": sha(ORACLE.read_bytes()),
        "capture_sha256": sha(first),
        "capture_runs": 2,
        "repeat_identical": True,
        "native_methods": ["sn.d(nu)", "ls.b(nu)", "gs.b(nu)"],
        "field_types": {
            "Pos": "List<Double>[3]",
            "Health": "Short",
            "Air": "Short",
            "Fire": "Short",
            "Inventory": "List<Compound>; Slot/Count=Byte, id/Damage=Short",
        },
        "synthetic_state": {
            "position": [-0.1, 65.0, 16.1],
            "health": 17,
            "air": 321,
            "fire": -80,
            "inventory_slots": [0, 35, 100],
        },
        "world_file_access": False,
        "world_constructor_calls": 0,
        "rows": len(expected),
        "limitations": [
            "capture verifies native player NBT serialization, not a level.dat file writer",
            "Rust updater models 36 main inventory slots; existing armor entries are preserved opaquely",
        ],
    }
    return first, audit


def verify(jar: Path, write: bool = False) -> dict:
    output, audit = capture(jar)
    if write:
        FIXTURE_DIR.mkdir(parents=True, exist_ok=True)
        FIXTURE.write_bytes(output)
        audit["fixture_sha256"] = sha(FIXTURE.read_bytes())
        AUDIT.write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    else:
        if not FIXTURE.exists() or FIXTURE.read_bytes() != output:
            raise AssertionError("native player-save output differs from retained fixture")
        audit["fixture_sha256"] = sha(FIXTURE.read_bytes())
        if not AUDIT.exists() or json.loads(AUDIT.read_text(encoding="utf-8")) != audit:
            raise AssertionError("native player-save provenance differs from retained audit")
    return audit


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "jar", nargs="?", type=Path,
        default=ROOT.parent / ".local/minecraft/client-b1.7.3.jar",
        help="pinned Beta 1.7.3 client JAR (default: repository sibling .local path)",
    )
    parser.add_argument("--write", action="store_true", help="write fixture and metadata from this capture")
    args = parser.parse_args()
    print(json.dumps(verify(args.jar, args.write), indent=2, sort_keys=True))
