#!/usr/bin/env python3
"""Exercise actual multi-region transaction output with pinned native qj and NBT."""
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
        raise RuntimeError("wrong pinned Beta 1.7.3 client jar")
    with tempfile.TemporaryDirectory(prefix="save-transaction-native-", dir="/tmp") as tmp:
        path = Path(tmp)
        classes = path / "classes"
        classes.mkdir()
        subprocess.run(["javac", "-cp", str(jar), "-d", str(classes),
                        str(ROOT / "tools/oracle/src/RegionOracle.java"),
                        str(ROOT / "tools/oracle/src/SaveTransactionVerify.java")], cwd=ROOT, check=True, timeout=60)
        subprocess.run(["cargo", "run", "--quiet", "--locked", "--offline", "-p", "beta-viewer", "--example", "save_transaction_native", "--", str(path)], cwd=ROOT, check=True, timeout=120)
        payload = path / "payload"
        rows = b"a\tr.-1.0.mcr\t-1\t1\nb\tr.-1.0.mcr\t-2\t1\nna\tr.-1.0.mcr\t-3\t1\nc\tr.1.-1.mcr\t32\t-1\nnb\tr.1.-1.mcr\t33\t-1\n"
        result = subprocess.run(["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}", "RegionOracle", str(jar), str(path / "input"), str(payload), str(path / "audit.json")], cwd=ROOT, input=rows, capture_output=True, check=True, timeout=60)
        lines = {row.split("\t")[0]: row.split("\t") for row in result.stdout.decode().splitlines() if not row.startswith("#")}
        for name, stamp in [("a", "101"), ("b", "102"), ("c", "103"), ("na", "7"), ("nb", "8")]:
            if lines[name][1:3] != ["present", stamp]:
                raise AssertionError(f"wrong native slot/timestamp: {lines[name]}")
        for name, original in [("na", "neighbor_a.nbt"), ("nb", "neighbor_b.nbt")]:
            if (payload / f"{name}.nbt").read_bytes() != (path / original).read_bytes():
                raise AssertionError(f"neighbor {name} changed")
        audit = json.loads((path / "audit.json").read_text())
        if (audit["native_reads"], audit["present"], audit["absent"]) != (5, 5, 0):
            raise AssertionError(audit)
        subprocess.run(["java", "-XX:-UsePerfData", "-cp", f"{classes}:{jar}", "SaveTransactionVerify", str(payload), str(path / "level.nbt")], cwd=ROOT, check=True, timeout=60)
        print("PASS: native qj read three modified slots and two byte-identical neighbors across two regions")


if __name__ == "__main__":
    run()
