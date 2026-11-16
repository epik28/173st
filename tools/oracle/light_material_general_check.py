#!/usr/bin/env python3
"""Reproduce experimental cumulative light diagnostics against native fixtures.

Production relight is not used. Native queue is not checked. Canopy leaf
metadata callbacks are missing (12 cells differ). Scope: only the recorded
stone, air, water, leaves, log and glowstone scenes, starting from native state.
Times are not game benchmarks.
"""
from collections import OrderedDict
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "tools/oracle/src"
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
MATERIAL = ROOT / "tests/fixtures/light_material/native_edits_settled_v1.tsv"


def material_input():
    cases = OrderedDict()
    for line in MATERIAL.read_text().splitlines(keepends=True):
        row = line.rstrip("\n").split("\t")
        if row[0] == "case":
            case = cases.setdefault(row[1], {"snap": {}, "edits": []})
        elif row[0] == "snapshot":
            case["snap"][row[2]] = [line]
        elif row[0] in ("state", "height"):
            case["snap"][row[2]].append(line)
        elif row[0] == "edit":
            case["edits"].append(row)
    output = []
    for name, case in cases.items():
        for edit in case["edits"]:
            output.append(f"phase\t{name}/{edit[2]}\n")
            output.append("edit\t" + "\t".join(edit[4:8]) + "\n")
            output.extend(case["snap"]["before"])
            output.extend(line.replace("\t" + edit[2] + "\t", "\tsettled\t", 1)
                          for line in case["snap"][edit[2]])
    return "".join(output).encode("ascii")


def roof_input():
    fixture = json.loads((ROOT / "tests/fixtures/light_roof_edit/summary.json").read_text())
    jar = JAR.resolve(strict=True)
    if hashlib.sha256(jar.read_bytes()).hexdigest() != fixture["jar_sha256"]:
        raise ValueError("wrong client JAR")
    with tempfile.TemporaryDirectory(prefix="light-general-roof-") as classes:
        subprocess.run(["javac", "-cp", str(jar), "-d", classes,
                        *(str(SRC / name) for name in ("LightUpdateOracle.java",
                          "LightRoofHoleOracle.java", "LightRoofEditStateOracle.java"))], check=True)
        cmd = ["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}",
               "LightRoofEditStateOracle", str(jar)]
        captures = [subprocess.run(cmd, check=True, stdout=subprocess.PIPE).stdout for _ in range(2)]
    if captures[0] != captures[1] or hashlib.sha256(captures[0]).hexdigest() != fixture["capture_sha256"]:
        raise ValueError("native roof capture mismatch")
    output = []
    for line in captures[0].decode("ascii").splitlines(keepends=True):
        row = line.split("\t")
        if row[0] == "phase":
            phase = row[1].strip()
            output.extend(("phase\troof/" + phase + "\n",
                           "edit\t8\t65\t8\t" + ("1" if phase == "close-hole" else "0") + "\n"))
        elif row[0] != "queue":
            output.append(line)
    return "".join(output).encode("ascii")


def run_case(input_bytes, expected):
    result = subprocess.run(["cargo", "run", "--quiet", "--release", "--locked", "--offline",
                             "-p", "beta-core", "--example", "light_material_general_experimental"],
                            cwd=ROOT, input=input_bytes, stdout=subprocess.PIPE, check=True)
    rows = result.stdout.decode("ascii").splitlines()
    if len(rows) != len(expected):
        raise ValueError("unexpected number of phases")
    for row, (phase, metadata) in zip(rows, expected):
        fields = dict(field.split("=", 1) for field in row.split())
        checks = {"phase": phase, "metadata_mismatches": str(metadata), "queue_match": "unverified",
                  "sky_mismatches": "0", "block_mismatches": "0", "id_mismatches": "0", "height_mismatches": "0"}
        if any(fields.get(k) != v for k, v in checks.items()):
            raise ValueError("unexpected experiment result: " + row)
        print(row)


def main():
    subprocess.run(["python3", "tools/oracle/light_material_edit_settled_audit.py"], cwd=ROOT, check=True)
    expected = []
    for name in ("canopy-log-sequence", "leaf-attenuation", "water-attenuation", "glowstone-loaded-chunk-edge"):
        expected.extend(((name + "/after-place", 0), (name + "/after-remove", 12 if name == "canopy-log-sequence" else 0)))
    run_case(material_input(), expected)
    run_case(roof_input(), (("roof/close-hole", 0), ("roof/reopen-hole", 0)))
    # Sparse is a different world topology and initial operation: verify the
    # existing dedicated experiment rather than claim this model covers it.
    subprocess.run(["python3", "tools/oracle/light_sparse_experimental_check.py"], cwd=ROOT, check=True)
    print("Diagnostic reproduced; 12 native leaf metadata differences remain, queues unverified for material/roof.")


if __name__ == "__main__":
    main()
