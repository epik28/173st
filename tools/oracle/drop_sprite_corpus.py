#!/usr/bin/env python3
"""Capture the original Beta dropped-item sprite vertices through recording stubs."""
from __future__ import annotations

import hashlib
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
SOURCE = ROOT / "tools/oracle/src/DropSpriteOracle.java"
STUBS = tuple(sorted((ROOT / "tools/oracle/drop_sprite_stub").rglob("*.java")))
FIXTURE = ROOT / "tests/fixtures/dropped_item_sprite/native.tsv"


def sha(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def capture() -> bytes:
    jar = (ROOT / "../.local/minecraft/client-b1.7.3.jar").resolve(strict=True)
    if sha(jar.read_bytes()) != JAR_SHA:
        raise ValueError("pinned Beta 1.7.3 client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="drop-sprite-") as temp:
        classes = Path(temp) / "classes"
        classes.mkdir()
        subprocess.run(
            ["javac", "-cp", str(jar), "-d", str(classes), *(str(path) for path in STUBS), str(SOURCE)],
            check=True, capture_output=True, timeout=40,
        )
        result = subprocess.run(
            ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp", f"{classes}:{jar}",
             "DropSpriteOracle", str(jar)],
            check=True, capture_output=True, timeout=60,
        )
    raw = result.stdout
    if not raw.endswith(b"\n") or b"\r" in raw or not raw.isascii():
        raise ValueError("native sprite output must be ASCII TSV")
    lines = raw.decode("ascii").splitlines()
    if not any(line == "texture\t/gui/items.png" for line in lines):
        raise ValueError("native renderer did not select gui/items atlas")
    if not any(line.startswith("rotate\t0x1.1dp7\t") for line in lines):
        raise ValueError("native camera-facing rotation missing")
    if sum(line.startswith("vertex\t") for line in lines) != 4:
        raise ValueError("native sprite must emit four ordered vertices")
    if sum(line == "draw" for line in lines) != 1:
        raise ValueError("expected one sprite tessellator draw")
    return raw


def verify(write: bool = False) -> dict[str, object]:
    first, second = capture(), capture()
    if first != second:
        raise AssertionError("independent native dropped-sprite captures differ")
    if write:
        FIXTURE.parent.mkdir(parents=True, exist_ok=True)
        FIXTURE.write_bytes(first)
    elif not FIXTURE.exists() or FIXTURE.read_bytes() != first:
        raise AssertionError("native dropped sprite differs from retained fixture")
    return {"vertices": 4, "sha256": sha(first), "independent_repeat_identical": True,
            "jar_sha256": JAR_SHA}


if __name__ == "__main__":
    import argparse
    import json

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="write two-run-verified native fixture")
    print(json.dumps(verify(parser.parse_args().write), indent=2))
