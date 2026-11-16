#!/usr/bin/env python3
"""Confirm the native height map cannot always be recovered from block IDs.

Native lm.c rebuild and native incremental setter leave identical Blocks and
Data but heights 0 and 128 for a stone at y=127. Synthetic in-memory worlds;
no saved world is read or changed.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "tools/oracle/src"
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
ORACLE_SHA = "34585ab58d090e891b99b4feb3c0f29155510840a1878522034babf735b79003"
EXPECTED = b"same_blocks\ttrue\nrebuilt_height\t0\nincremental_height\t128\n"


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    reference = json.loads((ROOT / "tests/fixtures/light_roof_hole/summary.json").read_text())
    jar = JAR.resolve(strict=True)
    for path, digest in ((jar, reference["jar_sha256"]),
                         (SRC / "LightUpdateOracle.java", reference["light_update_helper_sha256"]),
                         (SRC / "LightHeightHistoryOracle.java", ORACLE_SHA)):
        if sha(path) != digest:
            raise ValueError(f"{path.name} hash mismatch")
    with tempfile.TemporaryDirectory(prefix="light-height-history-") as classes:
        subprocess.run(["javac", "-cp", str(jar), "-d", classes,
                        str(SRC / "LightUpdateOracle.java"),
                        str(SRC / "LightHeightHistoryOracle.java")], check=True)
        cmd = ["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}",
               "LightHeightHistoryOracle", str(jar)]
        captures = [subprocess.run(cmd, check=True, stdout=subprocess.PIPE).stdout for _ in range(2)]
        if captures[0] != captures[1] or captures[0] != EXPECTED:
            raise ValueError("native height-history capture changed")
    print("PASS: same native blocks/metadata, height 0 after rebuild and 128 after edit (two runs)")


if __name__ == "__main__":
    main()
