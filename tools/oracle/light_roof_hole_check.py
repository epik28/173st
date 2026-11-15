#!/usr/bin/env python3
"""Diagnose skylight propagation after closing and reopening a roof hole.

The default comparison exits nonzero while Rust differs from the pinned native
capture. Use --native-only to check the deterministic reference independently.
No user save files are read.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
FIXTURE = ROOT / "tests/fixtures/light_roof_hole/summary.json"
SOURCE = ROOT / "tools/oracle/src"
REQUEST = b"material-edits-v2\n"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def run(native_only):
    expected = json.loads(FIXTURE.read_text())
    jar = JAR.resolve(strict=True)
    if sha(jar.read_bytes()) != expected["jar_sha256"]:
        raise ValueError("pinned Beta 1.7.3 client JAR SHA-256 mismatch")
    oracle = SOURCE / "LightRoofHoleOracle.java"
    helper = SOURCE / "LightUpdateOracle.java"
    if sha(oracle.read_bytes()) != expected["source_sha256"]:
        raise ValueError("roof-hole oracle source SHA-256 mismatch")
    if sha(helper.read_bytes()) != expected["light_update_helper_sha256"]:
        raise ValueError("light-update helper source SHA-256 mismatch")
    with tempfile.TemporaryDirectory(prefix="light-roof-hole-") as classes:
        subprocess.run(["javac", "-cp", str(jar), "-d", classes,
                        str(helper), str(oracle)], check=True)
        command = ["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}",
                   "LightRoofHoleOracle", str(jar)]
        captures = [subprocess.run(command, input=REQUEST, stdout=subprocess.PIPE,
                                   check=True).stdout for _ in range(2)]
        if captures[0] != captures[1]:
            raise ValueError("native captures differ across independent JVM runs")
        capture = captures[0]
        if len(capture) != expected["capture_bytes"] or sha(capture) != expected["capture_sha256"]:
            raise ValueError("native full capture mismatch")
        rows = [line for line in capture.decode("ascii").splitlines()
                if line.startswith(("snapshot\t", "sample\t"))]
        if rows != expected["rows"]:
            raise ValueError("native snapshot/sample rows mismatch")
        print("PASS: two original-client captures match the pinned synthetic fixture", flush=True)
        if native_only:
            return 0
        probe = subprocess.run(["cargo", "run", "--quiet", "--release", "--locked", "--offline",
                                "-p", "beta-core", "--example", "light_snapshot_probe"],
                               cwd=ROOT, input=capture, stdout=subprocess.PIPE,
                               stderr=subprocess.PIPE)
        print(probe.stdout.decode("utf-8"), end="")
        if probe.returncode:
            print(probe.stderr.decode("utf-8"), end="", file=sys.stderr)
            print("DIAGNOSTIC FAIL: Rust differs from the native capture", file=sys.stderr)
            return probe.returncode
        print("PASS: Rust matches native cell states for both independent edits")
        return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native-only", action="store_true")
    args = parser.parse_args()
    return run(args.native_only)


if __name__ == "__main__":
    sys.exit(main())
