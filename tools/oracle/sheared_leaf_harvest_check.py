#!/usr/bin/env python3
"""Repeat native tall grass harvest callback capture with injected collision."""
from __future__ import annotations
import hashlib
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
FIXTURE = ROOT / "tests/fixtures/sheared_leaf_harvest/native.tsv"


def capture() -> bytes:
    jar = (ROOT / "../.local/minecraft/client-b1.7.3.jar").resolve(strict=True)
    if hashlib.sha256(jar.read_bytes()).hexdigest() != JAR_SHA:
        raise ValueError("pinned client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="sheared-leaf-harvest-") as temporary:
        sources = [ROOT / "tools/oracle/src/LightUpdateOracle.java",
                   ROOT / "tools/oracle/src/ShearedLeafHarvestOracle.java"]
        subprocess.run(["javac", "-cp", str(jar), "-d", temporary,
                        *(str(source) for source in sources)], check=True,
                       capture_output=True, timeout=40)
        return subprocess.run(["java", "-XX:-UsePerfData", "-cp", f"{temporary}:{jar}",
                               "ShearedLeafHarvestOracle", str(jar)], check=True,
                              capture_output=True, timeout=60).stdout


def verify() -> dict[str, object]:
    first, second = capture(), capture()
    if first != second or first != FIXTURE.read_bytes():
        raise AssertionError("native tall grass harvest capture differs from fixture")
    return {"cases": len(first.splitlines()) - 1,
            "sha256": hashlib.sha256(first).hexdigest(), "repeat_identical": True}


if __name__ == "__main__":
    import json
    print(json.dumps(verify(), indent=2))
