#!/usr/bin/env python3
"""Run two synthetic metadata compositions through pinned native qj and NBT."""
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[2]
SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"


def run():
    jar = (ROOT / tomllib.loads((ROOT / "config/local.toml").read_text())["paths"]["client_jar"]).resolve(strict=True)
    if hashlib.sha256(jar.read_bytes()).hexdigest() != SHA:
        raise RuntimeError("wrong pinned Beta 1.7.3 jar")
    with tempfile.TemporaryDirectory(prefix="save-metadata-native-", dir="/tmp") as temp:
        base = Path(temp)
        classes = base / "classes"
        classes.mkdir()
        subprocess.run(["javac", "-cp", str(jar), "-d", str(classes),
                        str(ROOT / "tools/oracle/src/RegionOracle.java"),
                        str(ROOT / "tools/oracle/src/MetadataSaveNativeOracle.java")], check=True, cwd=ROOT, timeout=60)
        images = []
        outputs = []
        for i in range(2):
            run_dir = base / f"input{i}"
            run_dir.mkdir()
            subprocess.run(["cargo", "run", "--quiet", "--locked", "--offline", "-p", "beta-viewer", "--example", "save_metadata_native", "--", str(run_dir)], check=True, cwd=ROOT, timeout=120)
            data = (run_dir / "r.0.0.mcr").read_bytes()
            images.append(data)
            payload = base / f"payload{i}"
            audit = base / f"audit{i}.json"
            result = subprocess.run(["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}", "RegionOracle", str(jar), str(run_dir), str(payload), str(audit)], input=b"a\tr.0.0.mcr\t0\t0\nneighbor\tr.0.0.mcr\t1\t0\n", check=True, capture_output=True, cwd=ROOT, timeout=60)
            outputs.append(result.stdout)
            if (payload / "neighbor.nbt").read_bytes() != b"unmodified-neighbor":
                raise RuntimeError("neighbor payload changed")
            stats = json.loads(audit.read_text())
            if (stats["native_reads"], stats["present"], stats["absent"]) != (2, 2, 0):
                raise RuntimeError(f"unexpected native audit: {stats}")
            subprocess.run(["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}", "MetadataSaveNativeOracle", str(payload / "a.nbt")], check=True, cwd=ROOT, timeout=60)
            if data != (run_dir / "r.0.0.mcr").read_bytes():
                raise RuntimeError("native read modified synthetic region")
        if images[0] != images[1] or outputs[0] != outputs[1]:
            raise RuntimeError("repeated output was not deterministic")
        print("PASS: two identical metadata compositions and native qj/NBT reads; neighbor retained")


if __name__ == "__main__":
    run()
