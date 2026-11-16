#!/usr/bin/env python3
"""Verify ordered native birch sapling world calls in an isolated stub world.

The stub intentionally intercepts setters: no lighting or native neighbour
callbacks run, so this fixture is not evidence of complete world updates.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
FIXTURE = ROOT / "tests/fixtures/birch_sapling_callback/native.tsv"


def capture():
    jar = (ROOT / "../.local/minecraft/client-b1.7.3.jar").resolve(strict=True)
    if hashlib.sha256(jar.read_bytes()).hexdigest() != SHA:
        raise ValueError("pinned client JAR mismatch")
    with tempfile.TemporaryDirectory(prefix="birch-sapling-callback-") as temp:
        sources = [ROOT / "tools/oracle/src" / name for name in
                   ("PlacementOracle.java", "FoodOracle.java", "BirchSaplingCallbackOracle.java")]
        subprocess.run(["javac", "-cp", str(jar), "-d", temp, *map(str, sources)],
                       check=True, capture_output=True, timeout=40)
        return subprocess.run(["java", "-XX:-UsePerfData", "-cp", f"{temp}:{jar}",
                               "BirchSaplingCallbackOracle", str(jar)], check=True,
                              capture_output=True, timeout=60).stdout


def verify():
    first, second = capture(), capture()
    if first != second or first != FIXTURE.read_bytes():
        raise AssertionError("native birch sapling callback output differs")
    return {"cases": 192, "sha256": hashlib.sha256(first).hexdigest(),
            "repeat_identical": True, "jar_sha256": SHA}


if __name__ == "__main__":
    print(json.dumps(verify(), indent=2))
