#!/usr/bin/env python3
"""Compare native single-chest shift transfers against the Rust state model."""
import hashlib
from pathlib import Path
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[2]
SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"


def run():
    jar = (ROOT / tomllib.loads((ROOT / "config/local.toml").read_text())["paths"]["client_jar"]).resolve(strict=True)
    if hashlib.sha256(jar.read_bytes()).hexdigest() != SHA:
        raise RuntimeError("wrong Beta 1.7.3 jar")
    with tempfile.TemporaryDirectory(prefix="chest-transfer-", dir="/tmp") as tmp:
        classes = Path(tmp)
        subprocess.run(["javac", "-cp", str(jar), "-d", str(classes), str(ROOT / "tools/oracle/src/ChestTransferOracle.java")], cwd=ROOT, check=True, timeout=60)
        pairs = []
        for _ in range(2):
            native = subprocess.run(["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}", "ChestTransferOracle", str(jar)], cwd=ROOT, check=True, capture_output=True, timeout=60).stdout
            rust = subprocess.run(["cargo", "run", "--quiet", "--locked", "--offline", "-p", "beta-core", "--example", "chest_transfer_native"], cwd=ROOT, check=True, capture_output=True, timeout=120).stdout
            if native != rust:
                raise RuntimeError(f"native and Rust differ:\n{native.decode()}\n{rust.decode()}")
            pairs.append(native)
        if pairs[0] != pairs[1]:
            raise RuntimeError("non-deterministic output")
        print("PASS: 8 single-chest shift-transfer scenarios, 2 native/Rust runs")


if __name__ == "__main__":
    run()
