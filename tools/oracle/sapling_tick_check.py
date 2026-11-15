#!/usr/bin/env python3
"""Verify a captured native sapling tick before tree generation."""
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
FIXTURE = ROOT / "tests/fixtures/sapling_tick/native.tsv"


def capture():
    jar = (ROOT / "../.local/minecraft/client-b1.7.3.jar").resolve(strict=True)
    if hashlib.sha256(jar.read_bytes()).hexdigest() != SHA:
        raise ValueError("pinned client JAR mismatch")
    with tempfile.TemporaryDirectory(prefix="sapling-tick-") as temp:
        sources = [ROOT / "tools/oracle/src" / name for name in
                   ("PlacementOracle.java", "FoodOracle.java", "SaplingTickOracle.java")]
        subprocess.run(["javac", "-cp", str(jar), "-d", temp, *map(str, sources)],
                       check=True, capture_output=True, timeout=40)
        return subprocess.run(["java", "-XX:-UsePerfData", "-cp", f"{temp}:{jar}",
                               "SaplingTickOracle", str(jar)], check=True,
                              capture_output=True, timeout=60).stdout


def verify():
    first, second = capture(), capture()
    if first != second or first != FIXTURE.read_bytes():
        raise AssertionError("native sapling tick output differs")
    return {"cases": 384, "sha256": hashlib.sha256(first).hexdigest(),
            "repeat_identical": True, "jar_sha256": SHA}


if __name__ == "__main__":
    print(json.dumps(verify(), indent=2))
