"""Capture native metadata-bearing ItemBlock placements in memory chunks."""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
SOURCE = ROOT / "tools/oracle/src/PlacementVariantOracle.java"
FIXTURE = ROOT / "tests/fixtures/block-placement/variants-native.tsv"
AUDIT = ROOT / "tests/fixtures/block-placement/variants-audit.json"
FIELDS = ("case", "item_id", "item_damage", "side", "action", "target_after",
          "adjacent_after", "count_before", "count_after", "damage_before", "damage_after")
CASES = (
    ("log_meta2_top", "17", "2", "1", "true", "1:0", "17:2", "4", "3", "2", "2"),
    ("log_meta3_south", "17", "3", "3", "true", "1:0", "17:3", "4", "3", "3", "3"),
    ("wool_meta14_east", "35", "14", "5", "true", "1:0", "35:14", "4", "3", "14", "14"),
)
CLASSES = {
    "fd": "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100",
    "lm": "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2",
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "gm": "f9d971a83efa0c6399f1fc4bc0bc06c6a6249908afc6b46f5889a49365c190c7",
    "ck": "fe3d757cd56ac42ef8e0c0aaecf5fc7878406fe66db88ecf8061456f50cdd2eb",
    "iz": "3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6",
    "ob": "c367f0a0b4467234a3d30690106b2adde8ad74f7c80db285fefe1f75101c3147",
    "gs": "52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202",
}


def sha(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def parse(raw: bytes) -> list[tuple[str, ...]]:
    if len(raw) > 8192 or not raw.endswith(b"\n") or b"\r" in raw:
        raise ValueError("placement variant TSV size or line endings invalid")
    lines = raw.decode("ascii").splitlines()
    if lines[0] != f"#BLOCK_PLACE_VARIANT_NATIVE\t1\t{JAR_SHA}" or len(lines) != len(CASES) + 2:
        raise ValueError("placement variant header or case count mismatch")
    if tuple(lines[1].removeprefix("#").split("\t")) != FIELDS:
        raise ValueError("placement variant field schema mismatch")
    rows = [tuple(line.split("\t")) for line in lines[2:]]
    if rows != list(CASES):
        raise ValueError(f"native variant rows differ: {rows!r}")
    return rows


def capture() -> tuple[bytes, dict]:
    jar = (ROOT / "../.local/minecraft/client-b1.7.3.jar").resolve(strict=True)
    if sha(jar.read_bytes()) != JAR_SHA:
        raise ValueError("pinned Beta 1.7.3 client JAR hash mismatch")
    source_sha = sha(SOURCE.read_bytes())
    with tempfile.TemporaryDirectory(prefix="placement-variants-") as temp:
        classes = Path(temp) / "classes"
        classes.mkdir()
        subprocess.run(["javac", "-cp", str(jar), "-d", str(classes), str(SOURCE)],
                       check=True, capture_output=True, timeout=40)
        proc = subprocess.run(["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
                               f"{classes}:{jar}", "PlacementVariantOracle", str(jar)],
                              check=True, capture_output=True, timeout=60)
    parse(proc.stdout)
    audit = json.loads(proc.stderr.decode("utf-8"))
    if (audit.get("jar_sha256") != JAR_SHA or audit.get("classes") != CLASSES
            or audit.get("native_cases") != len(CASES) or audit.get("captures") != 2
            or audit.get("repeat_identical") is not True or audit.get("world_constructors") != 0
            or audit.get("save_access") is not False
            or audit.get("method") != "ob.a(gs,fd,iz,x,y,z,side)"):
        raise ValueError("placement variant native provenance/isolation audit mismatch")
    audit["oracle_source_sha256"] = source_sha
    return proc.stdout, audit


def verify(write: bool = False) -> dict:
    first, audit = capture()
    second, repeat_audit = capture()
    if first != second or audit != repeat_audit:
        raise AssertionError("independent native variant captures differ")
    audit["output_sha256"] = sha(first)
    audit["independent_repeat_identical"] = True
    if write:
        FIXTURE.write_bytes(first)
        AUDIT.write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n")
    elif not FIXTURE.exists() or FIXTURE.read_bytes() != first:
        raise AssertionError("native placement variant differs from retained fixture")
    elif not AUDIT.exists() or json.loads(AUDIT.read_text()) != audit:
        raise AssertionError("native placement variant audit differs from retained provenance")
    return {"cases": len(parse(first)), "sha256": sha(first), "repeat_identical": True,
            "jar_sha256": JAR_SHA}


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    print(json.dumps(verify(parser.parse_args().write), indent=2))
