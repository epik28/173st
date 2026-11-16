#!/usr/bin/env python3
"""Check native player armor inventory serialization and restoration twice."""
import hashlib
from pathlib import Path
import subprocess
import tempfile
import tomllib
ROOT = Path(__file__).resolve().parents[2]
SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"

def main():
    jar = (ROOT / tomllib.loads((ROOT / "config/local.toml").read_text())["paths"]["client_jar"]).resolve(strict=True)
    if hashlib.sha256(jar.read_bytes()).hexdigest() != SHA:
        raise RuntimeError("wrong Beta 1.7.3 jar")
    expected = (ROOT / "tests/fixtures/armor_save/native.tsv").read_bytes()
    with tempfile.TemporaryDirectory(prefix="armor-save-", dir="/tmp") as temp:
        subprocess.run(["javac", "-cp", str(jar), "-d", temp, str(ROOT / "tools/oracle/src/PlayerArmorSaveOracle.java")], cwd=ROOT, check=True, timeout=60)
        for _ in range(2):
            actual = subprocess.run(["java", "-XX:-UsePerfData", "-cp", f"{temp}:{jar}", "PlayerArmorSaveOracle", str(jar)], cwd=ROOT, check=True, capture_output=True, timeout=60).stdout
            if actual != expected:
                raise RuntimeError(f"native armor fixture mismatch: {actual!r}")
    print("PASS: native armor serialization and restoration, two runs")

if __name__ == "__main__":
    main()
