#!/usr/bin/env python3
"""Verify original-client sapling neighbour callbacks on synthetic worlds."""
from __future__ import annotations

import hashlib
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
FIXTURE = ROOT / "tests/fixtures/sapling_support/native.tsv"
SOURCES = [ROOT / "tools/oracle/src/LightUpdateOracle.java",
           ROOT / "tools/oracle/src/SaplingSupportOracle.java"]


def capture() -> bytes:
    jar = (ROOT / "../.local/minecraft/client-b1.7.3.jar").resolve(strict=True)
    if hashlib.sha256(jar.read_bytes()).hexdigest() != JAR_SHA:
        raise ValueError("pinned Beta 1.7.3 client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="sapling-support-") as temp:
        classes = Path(temp) / "classes"
        classes.mkdir()
        subprocess.run(["javac", "-cp", str(jar), "-d", str(classes),
                        *(str(source) for source in SOURCES)], check=True,
                       capture_output=True, timeout=40)
        return subprocess.run(["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
                               f"{classes}:{jar}", "SaplingSupportOracle", str(jar)],
                              check=True, capture_output=True, timeout=90).stdout


def verify() -> dict[str, object]:
    first, second = capture(), capture()
    if first != second:
        raise AssertionError("independent native sapling support captures differ")
    if not FIXTURE.exists() or FIXTURE.read_bytes() != first:
        raise AssertionError("native sapling support capture differs from retained fixture")
    return {"cases": 96, "sha256": hashlib.sha256(first).hexdigest(),
            "repeat_identical": True, "jar_sha256": JAR_SHA}


if __name__ == "__main__":
    import json
    print(json.dumps(verify(), indent=2))
