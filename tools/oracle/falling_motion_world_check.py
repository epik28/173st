#!/usr/bin/env python3
"""Repeat actual native falling motion against a synthetic full-block floor."""
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
SRC = ROOT / "tools/oracle/src"
FIX = ROOT / "tests/fixtures/falling_motion_world/native.tsv"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def main():
    reference = json.loads((ROOT / "tests/fixtures/light_roof_hole/summary.json").read_text())
    jar = JAR.resolve(strict=True)
    if sha(jar.read_bytes()) != reference["jar_sha256"]:
        raise ValueError("wrong JAR")
    if sha((SRC / "LightUpdateOracle.java").read_bytes()) != reference["light_update_helper_sha256"]:
        raise ValueError("helper hash mismatch")
    if sha((SRC / "FallingMotionWorldOracle.java").read_bytes()) != "a74e84df991607bb69e7b9238a0a9b622f6f3e587c1f10ff78e1d41893bf2a59":
        raise ValueError("oracle hash mismatch")
    with tempfile.TemporaryDirectory(prefix="falling-motion-world-") as classes:
        subprocess.run(["javac", "-cp", str(jar), "-d", classes,
                        str(SRC / "LightUpdateOracle.java"), str(SRC / "FallingMotionWorldOracle.java")],
                       check=True, capture_output=True)
        cmd = ["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}",
               "FallingMotionWorldOracle", str(jar)]
        captures = [subprocess.run(cmd, check=True, stdout=subprocess.PIPE).stdout for _ in range(2)]
        if captures[0] != captures[1] or captures[0] != FIX.read_bytes():
            raise ValueError("native motion captures differ from fixture")
    print(f"PASS: 42 original falling motion ticks match twice; sha256={sha(captures[0])}")


if __name__ == "__main__":
    main()
