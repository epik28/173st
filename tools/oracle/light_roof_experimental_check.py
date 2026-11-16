#!/usr/bin/env python3
"""Compare isolated Rust roof queue processing with native prequeued snapshots.

Native, not Rust, performs each edit and creates the initial light-update queue.
The experiment therefore does not validate the end-to-end Rust relight path.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "tools/oracle/src"
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def main():
    ref = json.loads((ROOT / "tests/fixtures/light_roof_hole/summary.json").read_text())
    fixture = json.loads((ROOT / "tests/fixtures/light_roof_queued/summary.json").read_text())
    jar = JAR.resolve(strict=True)
    if sha(jar.read_bytes()) != fixture["jar_sha256"] or fixture["jar_sha256"] != ref["jar_sha256"]:
        raise ValueError("client JAR hash mismatch")
    for file, expected in (("LightUpdateOracle.java", ref["light_update_helper_sha256"]),
                           ("LightRoofHoleOracle.java", ref["source_sha256"]),
                           ("LightRoofQueuedOracle.java", fixture["source_sha256"])):
        if sha((SOURCE / file).read_bytes()) != expected:
            raise ValueError(f"{file} hash mismatch")
    with tempfile.TemporaryDirectory(prefix="light-roof-queued-") as classes:
        subprocess.run(["javac", "-cp", str(jar), "-d", classes,
                        *(str(SOURCE / name) for name in ("LightUpdateOracle.java",
                          "LightRoofHoleOracle.java", "LightRoofQueuedOracle.java"))], check=True)
        cmd = ["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}",
               "LightRoofQueuedOracle", str(jar)]
        captures = [subprocess.run(cmd, check=True, stdout=subprocess.PIPE).stdout for _ in range(2)]
        if captures[0] != captures[1] or len(captures[0]) != fixture["capture_bytes"] or sha(captures[0]) != fixture["capture_sha256"]:
            raise ValueError("native captures differ from frozen digest")
        snapshots = [line for line in captures[0].decode("ascii").splitlines()
                     if line.startswith("snapshot\troof\tsettled\t")]
        expected = [line.split("\t")[-1] for line in ref["rows"]
                    if line.startswith("snapshot\t")][1:]
        if [line.split("\t")[-1] for line in snapshots] != expected:
            raise ValueError("settled state differs from independent native fixture")
        result = subprocess.run(["cargo", "run", "--quiet", "--release", "--locked", "--offline",
                                 "-p", "beta-core", "--example", "light_roof_experimental"],
                                cwd=ROOT, input=captures[0], stdout=subprocess.PIPE, check=True)
        lines = result.stdout.decode("ascii").splitlines()
        if len(lines) != 2:
            raise ValueError("unexpected Rust diagnostic result")
        for line, phase, ops in zip(lines, ("close-hole", "reopen-hole"), ("3408", "534")):
            values = dict(field.split("=", 1) for field in line.split())
            if any(values.get(k) != v for k, v in (("phase", phase), ("operations", ops),
                    ("sky_mismatches", "0"), ("block_mismatches", "0"), ("id_mismatches", "0"))):
                raise ValueError(f"native mismatch: {line}")
            print(line)
    print("PASS: native prequeued roof propagation matches Rust; native edit required")


if __name__ == "__main__":
    main()
