#!/usr/bin/env python3
"""Re-run the pinned Beta 1.7.3 torch placement oracle and check its fixture."""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
SOURCE = ROOT / "tools/oracle/src/TorchPlacementOracle.java"
LIGHT_SOURCE = ROOT / "tools/oracle/src/LightUpdateOracle.java"
FIXTURE = ROOT / "tests/fixtures/torch_placement/native.tsv"
CASES = (
    ("stone_down", "1", "0", "false", "0:0", "4"),
    ("stone_up", "1", "1", "true", "50:5", "3"),
    ("stone_north", "1", "2", "true", "50:4", "3"),
    ("stone_south", "1", "3", "true", "50:3", "3"),
    ("stone_west", "1", "4", "true", "50:2", "3"),
    ("stone_east", "1", "5", "true", "50:1", "3"),
    *((f"glass_{name}", "20", str(side), "false", "0:0", "4")
      for name, side in (("down", 0), ("up", 1), ("north", 2), ("south", 3), ("west", 4), ("east", 5))),
    ("leaves_up", "18", "1", "false", "0:0", "4"),
    ("fence_up", "85", "1", "true", "50:5", "3"),
    ("slab_up", "44", "1", "false", "0:0", "4"),
    ("snow_up", "78", "1", "false", "0:0", "4"),
    ("air_up", "0", "1", "false", "0:0", "4"),
)
LIGHTS = {
    "stone_down": (0, 0, 0, 0, 0, 0, 0),
    "stone_up": (14, 13, 13, 0, 13, 13, 13),
    "stone_north": (14, 13, 13, 13, 13, 13, 0),
    "stone_south": (14, 13, 13, 13, 13, 0, 13),
    "stone_west": (14, 13, 0, 13, 13, 13, 13),
    "stone_east": (14, 0, 13, 13, 13, 13, 13),
    **{f"glass_{name}": (0, 0, 0, 0, 0, 0, 0)
       for name in ("down", "up", "north", "south", "west", "east")},
    "leaves_up": (0, 0, 0, 0, 0, 0, 0),
    "fence_up": (14, 13, 13, 13, 13, 13, 13),
    "slab_up": (0, 0, 0, 0, 0, 0, 0),
    "snow_up": (0, 0, 0, 0, 0, 0, 0),
    "air_up": (0, 0, 0, 0, 0, 0, 0),
}


def sha(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def capture() -> tuple[bytes, dict]:
    jar = (ROOT / "../.local/minecraft/client-b1.7.3.jar").resolve(strict=True)
    if sha(jar.read_bytes()) != JAR_SHA:
        raise ValueError("pinned Beta 1.7.3 client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="torch-placement-") as temp:
        classes = Path(temp) / "classes"
        classes.mkdir()
        subprocess.run(["javac", "-cp", str(jar), "-d", str(classes), str(LIGHT_SOURCE), str(SOURCE)],
                       check=True, capture_output=True, timeout=40)
        proc = subprocess.run(["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
                               f"{classes}:{jar}", "TorchPlacementOracle", str(jar)],
                              check=True, capture_output=True, timeout=60)
    lines = proc.stdout.decode("ascii").splitlines()
    expected = [f"#TORCH_PLACE_NATIVE\t1\t{JAR_SHA}",
                "#case\tsupport_id\tside\taction\tplaced_state\tstack_after\tlight_source\tlight_west\tlight_east\tlight_down\tlight_up\tlight_north\tlight_south",
                *("\t".join((*row, *(str(v) for v in LIGHTS[row[0]]))) for row in CASES)]
    if lines != expected:
        raise ValueError(f"native torch placement output differs: {lines!r}")
    audit = json.loads(proc.stderr.decode("utf-8"))
    if (audit.get("jar_sha256") != JAR_SHA or audit.get("native_cases") != len(CASES)
            or audit.get("captures") != 2 or audit.get("repeat_identical") is not True
            or audit.get("world_constructors") != 0 or audit.get("save_access") is not False
            or audit.get("method") != "ob.a(gs,fd,iz,x,y,z,side) with held block 50"
            or set(audit.get("classes", {})) != {"fd", "lm", "wi", "uu", "eb", "st"}
            or not all(len(value) == 64 for value in audit.get("classes", {}).values())):
        raise ValueError("native torch oracle provenance/isolation audit mismatch")
    audit["oracle_source_sha256"] = sha(SOURCE.read_bytes())
    audit["light_oracle_source_sha256"] = sha(LIGHT_SOURCE.read_bytes())
    return proc.stdout, audit


def verify(write: bool = False) -> dict:
    first, audit = capture()
    second, second_audit = capture()
    if first != second or audit != second_audit:
        raise AssertionError("independent native torch captures differ")
    audit["independent_repeat_identical"] = True
    audit["output_sha256"] = sha(first)
    if write:
        FIXTURE.parent.mkdir(parents=True, exist_ok=True)
        FIXTURE.write_bytes(first)
        FIXTURE.with_suffix(".audit.json").write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n")
    elif not FIXTURE.exists() or FIXTURE.read_bytes() != first:
        raise AssertionError("native torch placement differs from retained fixture")
    elif json.loads(FIXTURE.with_suffix(".audit.json").read_text()) != audit:
        raise AssertionError("native torch placement provenance differs from retained audit")
    return {"cases": len(CASES), "sha256": sha(first), "repeat_identical": True,
            "jar_sha256": JAR_SHA}


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    print(json.dumps(verify(parser.parse_args().write), indent=2))
