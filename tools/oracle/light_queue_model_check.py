#!/usr/bin/env python3
"""Verify independent synthetic native queue operations and their fixture."""
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "tools/oracle/src"
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
FIX = ROOT / "tests/fixtures/light_queue_model/native.tsv"


def main():
    expected = json.loads((ROOT / "tests/fixtures/light_roof_hole/summary.json").read_text())
    jar = JAR.resolve(strict=True)
    if hashlib.sha256(jar.read_bytes()).hexdigest() != expected["jar_sha256"]:
        raise ValueError("client JAR hash mismatch")
    if hashlib.sha256((SOURCE / "LightUpdateOracle.java").read_bytes()).hexdigest() != expected["light_update_helper_sha256"]:
        raise ValueError("light helper hash mismatch")
    with tempfile.TemporaryDirectory(prefix="light-queue-model-") as classes:
        subprocess.run(["javac", "-cp", str(jar), "-d", classes,
                        str(SOURCE / "LightUpdateOracle.java"),
                        str(SOURCE / "LightQueueModelOracle.java")], check=True)
        cmd = ["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}",
               "LightQueueModelOracle", str(jar)]
        captures = [subprocess.run(cmd, check=True, stdout=subprocess.PIPE).stdout for _ in range(2)]
        if captures[0] != captures[1] or captures[0] != FIX.read_bytes():
            raise ValueError("native queue captures differ from fixture")
    print("PASS: 1500 native queue operations reproduce fixture in two JVMs")


if __name__ == "__main__":
    main()
