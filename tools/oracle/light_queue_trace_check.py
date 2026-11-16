#!/usr/bin/env python3
"""Verify observed original-client light-queue operations on two synthetic scenes.

The observer replaces only fd.C with an ArrayList subclass. Native enqueue,
merge, fd.j processing and st.a propagation still execute unmodified. A
mutation is counted when a queue entry differs when next observed; intermediate
mutations may be coalesced. No saved world is opened.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "tools/oracle/src"
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
EXPECTED = ROOT / "tests/fixtures/light_queue_trace/expected.tsv"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    roof = json.loads((ROOT / "tests/fixtures/light_roof_hole/summary.json").read_text())
    sparse = json.loads((ROOT / "tests/fixtures/light_sparse/summary.json").read_text())
    jar = JAR.resolve(strict=True)
    if digest(jar) != roof["jar_sha256"] or digest(jar) != sparse["jar_sha256"]:
        raise ValueError("client JAR digest mismatch")
    if digest(SOURCE / "LightUpdateOracle.java") != roof["light_update_helper_sha256"]:
        raise ValueError("light helper source digest mismatch")
    if digest(SOURCE / "LightRoofHoleOracle.java") != roof["source_sha256"]:
        raise ValueError("roof source digest mismatch")
    expected = EXPECTED.read_text().splitlines()
    roof_states = [line.split("\t")[-1].removeprefix("sha256=")
                   for line in roof["rows"] if line.startswith("snapshot\t")]
    if [expected[i].split("\t")[-1] for i in (0, 2, 4)] != roof_states:
        raise ValueError("roof state does not match established independent fixture")
    if expected[-1].split("\t")[-1] != sparse["expected"]["sky_sha256"]:
        raise ValueError("sparse sky does not match established independent fixture")
    with tempfile.TemporaryDirectory(prefix="light-queue-trace-") as classes:
        subprocess.run(["javac", "-cp", str(jar), "-d", classes,
                        *(str(SOURCE / p) for p in ("LightUpdateOracle.java",
                          "LightRoofHoleOracle.java", "LightQueueTrace.java"))], check=True)
        observed = []
        for scenario in ("roof", "sparse"):
            command = ["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}",
                       "LightQueueTrace", str(jar), scenario]
            runs = [subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout
                    for _ in range(2)]
            if runs[0] != runs[1]:
                raise ValueError(f"{scenario}: native queue trace not reproducible")
            observed.extend(runs[0].decode("ascii").splitlines())
        if observed != expected:
            raise ValueError("native queue trace differs from frozen fixture")
    print("PASS: native queue traces and final states match for roof and sparse (two runs each)")


if __name__ == "__main__":
    main()
