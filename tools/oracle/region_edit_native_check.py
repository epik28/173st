#!/usr/bin/env python3
"""Check region_edit::replace_local output with the original Beta qj reader."""

import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[2]
MARKER = "REGION-001 copied inputs\n"
FIXTURE = ROOT / "tests/fixtures/region_edit/payloads.tsv"
ORACLE = ROOT / "tools/oracle/src/RegionOracle.java"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def payloads():
    result = {}
    for line in FIXTURE.read_text().splitlines():
        if not line or line.startswith("#"):
            continue
        name, encoded = line.split("\t")
        result[name] = bytes.fromhex(encoded)
    if set(result) != {"neighbor", "replacement"}:
        raise ValueError("unexpected fixture payload names")
    return result


def run():
    config = tomllib.loads((ROOT / "config/local.toml").read_text())["paths"]
    jar = (ROOT / config["client_jar"]).resolve(strict=True)
    if sha256(jar.read_bytes()) != "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c":
        raise RuntimeError("configured JAR does not match pinned Beta 1.7.3 client")
    expected = payloads()

    # Keep every generated file under /tmp; do not inspect or open a user world.
    with tempfile.TemporaryDirectory(prefix="region-edit-native-", dir="/tmp") as temp_name:
        run_dir = Path(temp_name)
        classes = run_dir / "classes"
        classes.mkdir()
        subprocess.run(["javac", "-cp", str(jar), "-d", str(classes), str(ORACLE)],
                       cwd=ROOT, check=True, timeout=60)
        command = [
            "cargo", "run", "--quiet", "--locked", "--offline", "-p", "beta-core",
            "--example", "region_edit_native",
        ]
        first = subprocess.run(command, cwd=ROOT, check=True, capture_output=True, timeout=120).stdout
        second = subprocess.run(command, cwd=ROOT, check=True, capture_output=True, timeout=120).stdout
        if first != second:
            raise RuntimeError("repeated Rust replace_local outputs differ")
        if len(first) < 3 * 4096 or len(first) % 4096:
            raise RuntimeError("Rust output is not sector-aligned McRegion data")

        input_dir = run_dir / "input"
        input_dir.mkdir()
        (input_dir / ".region-input-copy").write_text(MARKER)
        region_path = input_dir / "r.0.0.mcr"
        region_path.write_bytes(first)
        before_hash = sha256(region_path.read_bytes())
        rows = b"replacement\tr.0.0.mcr\t0\t0\nneighbor\tr.0.0.mcr\t1\t0\n"
        java_output = []
        for iteration in (1, 2):
            payload_dir = run_dir / f"payloads-{iteration}"
            audit = run_dir / f"audit-{iteration}.json"
            result = subprocess.run(
                ["java", "-XX:-UsePerfData", "-Xmx256m", "-cp", f"{classes}:{jar}",
                 "RegionOracle", str(jar), str(input_dir), str(payload_dir), str(audit)],
                cwd=ROOT, input=rows, capture_output=True, check=True, timeout=60,
            )
            java_output.append(result.stdout)
            observed = {name: (payload_dir / f"{name}.nbt").read_bytes() for name in expected}
            if observed != expected:
                raise RuntimeError(f"qj payload bytes differ from fixtures on run {iteration}")
            audit_data = json.loads(audit.read_text())
            if audit_data["native_reads"] != 2 or audit_data["present"] != 2 or audit_data["absent"] != 0:
                raise RuntimeError(f"unexpected qj audit counts: {audit_data}")
            if sha256(region_path.read_bytes()) != before_hash:
                raise RuntimeError("qj modified the synthetic copied region")
        if java_output[0] != java_output[1]:
            raise RuntimeError("repeated qj read outputs differ")

        print("PASS: pinned qj read replacement and untouched neighbor payload bytes exactly")
        print(f"PASS: repeated replace_local region sha256 {before_hash}")
        print("PASS: repeated native qj TSV output; input copy remained unchanged")


if __name__ == "__main__":
    run()
