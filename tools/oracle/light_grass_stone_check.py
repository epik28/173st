#!/usr/bin/env python3
"""Compare original and production relight for a synthetic grass/stone row.

Comparison intentionally exits nonzero while differences remain; --native-only
checks two native captures. This scene does not reproduce a user's exact world.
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
SOURCE = ROOT / "tools/oracle/src"
FIXTURE = ROOT / "tests/fixtures/light_grass_stone/summary.json"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native-only", action="store_true")
    parser.add_argument("--experimental", action="store_true", help="compare cumulative experimental model")
    args = parser.parse_args()
    expected = json.loads(FIXTURE.read_text())
    jar = JAR.resolve(strict=True)
    for path, key in ((jar, "jar_sha256"),
                      (SOURCE / "LightUpdateOracle.java", "light_update_helper_sha256"),
                      (SOURCE / "LightGrassStoneOracle.java", "source_sha256")):
        if sha(path.read_bytes()) != expected[key]:
            raise ValueError(f"{path.name} SHA-256 mismatch")
    with tempfile.TemporaryDirectory(prefix="light-grass-stone-") as classes:
        subprocess.run(["javac", "-cp", str(jar), "-d", classes,
                        str(SOURCE / "LightUpdateOracle.java"),
                        str(SOURCE / "LightGrassStoneOracle.java")], check=True)
        command = ["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}",
                   "LightGrassStoneOracle", str(jar)]
        captures = [subprocess.run(command, input=b"material-edits-v2\n",
                                   stdout=subprocess.PIPE, check=True).stdout for _ in range(2)]
        if captures[0] != captures[1] or len(captures[0]) != expected["capture_bytes"] or sha(captures[0]) != expected["capture_sha256"]:
            raise ValueError("native capture differs from frozen digest")
    print("PASS: two native grass/stone captures match the pinned digest", flush=True)
    if args.native_only:
        return 0
    if args.experimental:
        snapshots = {}
        edits = []
        for line in captures[0].decode("ascii").splitlines(keepends=True):
            row = line.rstrip("\n").split("\t")
            if row[0] == "snapshot":
                snapshots[row[2]] = [line]
            elif row[0] in ("state", "height"):
                snapshots[row[2]].append(line)
            elif row[0] == "edit":
                edits.append(row)
        normalized = []
        for edit in edits:
            phase = "after-place" if edit[2] == "place-5" else edit[2]
            normalized.append("phase\troof/" + phase + "\n")
            normalized.append("edit\t" + "\t".join(edit[4:8]) + "\n")
            normalized.extend(snapshots["before"])
            normalized.extend(line.replace("\t" + edit[2] + "\t", "\tsettled\t", 1)
                              for line in snapshots[edit[2]])
        result = subprocess.run(["cargo", "run", "--quiet", "--release", "--locked", "--offline",
                                 "-p", "beta-core", "--example", "light_material_leaf_callback_experimental"],
                                cwd=ROOT, input="".join(normalized).encode("ascii"),
                                stdout=subprocess.PIPE, check=True)
        rows = result.stdout.decode("ascii").splitlines()
        if len(rows) != 7:
            raise ValueError("unexpected number of experimental edit phases")
        for row in rows:
            fields = dict(item.split("=", 1) for item in row.split())
            for key in ("sky_mismatches", "block_mismatches", "id_mismatches", "metadata_mismatches", "height_mismatches"):
                if fields.get(key) != "0":
                    raise ValueError("experimental mismatch: " + row)
            print(row)
        print("PASS: cumulative experimental scene matches native cell and height states; queue unverified")
        return 0
    probe = subprocess.run(["cargo", "run", "--quiet", "--release", "--locked", "--offline",
                            "-p", "beta-core", "--example", "light_snapshot_probe"],
                           cwd=ROOT, input=captures[0], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    print(probe.stdout.decode(), end="")
    print(probe.stderr.decode(), end="", file=sys.stderr)
    if probe.returncode:
        print("DIAGNOSTIC FAIL: production relight differs from native", file=sys.stderr)
    return probe.returncode


if __name__ == "__main__":
    sys.exit(main())
