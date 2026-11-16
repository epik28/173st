#!/usr/bin/env python3
"""Native Beta chest writes, Rust updates, native chest reads/resaves twice."""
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
        raise RuntimeError("wrong Beta 1.7.3 JAR")
    with tempfile.TemporaryDirectory(prefix="chest-nbt-native-", dir="/tmp") as tmp:
        root = Path(tmp)
        classes = root / "classes"
        classes.mkdir()
        subprocess.run(["javac", "-cp", str(jar), "-d", str(classes), str(ROOT / "tools/oracle/src/ChestNativeOracle.java")], cwd=ROOT, check=True, timeout=60)
        source = root / "source.nbt"
        subprocess.run(["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}", "ChestNativeOracle", "write", str(source)], cwd=ROOT, check=True, timeout=60)
        before = source.read_bytes()
        outputs = []
        for index in range(2):
            result = root / f"result{index}.nbt"
            subprocess.run(["cargo", "run", "--quiet", "--locked", "--offline", "-p", "beta-core", "--example", "chest_nbt_native", "--", str(source), str(result)], cwd=ROOT, check=True, timeout=120)
            subprocess.run(["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}", "ChestNativeOracle", "check", str(result)], cwd=ROOT, check=True, timeout=60)
            outputs.append(result.read_bytes())
        if source.read_bytes() != before or outputs[0] != outputs[1]:
            raise RuntimeError("source changed or output not repeatable")
        print("PASS: native chest → Rust codec → native chest, two identical runs")


if __name__ == "__main__":
    run()
