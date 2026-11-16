#!/usr/bin/env python3
"""Compare frozen armor-slot clicks against original aa/pv twice."""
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
    expected = (ROOT / "tests/fixtures/armor_click/native.tsv").read_bytes()
    with tempfile.TemporaryDirectory(prefix="armor-click-", dir="/tmp") as temp:
        subprocess.run(["javac", "-cp", str(jar), "-d", temp, str(ROOT / "tools/oracle/src/ArmorClickOracle.java")], cwd=ROOT, check=True, timeout=60)
        for _ in range(2):
            result = subprocess.run(["java", "-XX:-UsePerfData", "-cp", f"{temp}:{jar}", "ArmorClickOracle", str(jar)], cwd=ROOT, check=True, capture_output=True, timeout=60).stdout
            if result != expected:
                raise RuntimeError("armor click fixture differs from native")
    print("PASS: 192 native armor equip/unequip/replace rows, two runs")

if __name__ == "__main__":
    main()
