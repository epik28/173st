#!/usr/bin/env python3
"""Capture and verify pinned Beta 1.7.3 sapling ray-selection bounds."""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
SOURCE = ROOT / "tools/oracle/src/SaplingRayShapeOracle.java"
FIXTURE = ROOT / "tests/fixtures/sapling_ray_shape/native.tsv"
AUDIT = ROOT / "tests/fixtures/sapling_ray_shape/native.audit.json"


def sha(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def capture() -> tuple[bytes, dict]:
    jar = (ROOT / "../.local/minecraft/client-b1.7.3.jar").resolve(strict=True)
    if sha(jar.read_bytes()) != JAR_SHA:
        raise ValueError("pinned Beta 1.7.3 client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="sapling-ray-shape-") as temp:
        classes = Path(temp) / "classes"
        classes.mkdir()
        subprocess.run(
            ["javac", "-cp", str(jar), "-d", str(classes), str(SOURCE)],
            check=True,
            capture_output=True,
            timeout=40,
        )
        proc = subprocess.run(
            ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp", f"{classes}:{jar}",
             "SaplingRayShapeOracle", str(jar)],
            check=True,
            capture_output=True,
            timeout=60,
        )
    expected_header = (
        f"#SAPLING_RAY_SHAPE_NATIVE\t1\t{JAR_SHA}",
        "#metadata\tmin_x_f32\tmin_y_f32\tmin_z_f32\tmax_x_f32\tmax_y_f32\tmax_z_f32"
        "\tcenter_probe\tphysical_collision_box\t+x\t-x\t+y\t-y\t+z\t-z",
    )
    lines = proc.stdout.decode("ascii").splitlines()
    if len(lines) != 18 or tuple(lines[:2]) != expected_header:
        raise ValueError("native sapling ray output has an unexpected header or row count")
    for metadata, line in enumerate(lines[2:]):
        fields = line.split("\t")
        if len(fields) != 15 or fields[0] != str(metadata):
            raise ValueError(f"malformed native sapling row {metadata}: {line!r}")
        if fields[8] != "none":
            raise ValueError(f"native sapling has unexpected physical collision bounds: {fields[8]}")
        if any(field == "miss" or len(field.split(",")) != 4 for field in fields[9:]):
            raise ValueError(f"native sapling axis probe missed for metadata {metadata}")
    native = json.loads(proc.stderr.decode("utf-8"))
    if (native.get("jar_sha256") != JAR_SHA or native.get("metadata_cases") != 16
            or native.get("ray_probes") != 6 or native.get("captures") != 2
            or native.get("repeat_identical") is not True
            or native.get("world_constructor_calls") != 0
            or native.get("save_access") is not False
            or native.get("native_method") != "uu.a(fd,III,bt,bt)"):
        raise ValueError("native sapling ray provenance/isolation audit mismatch")
    audit = {
        **native,
        "oracle_source_sha256": sha(SOURCE.read_bytes()),
        "output_sha256": sha(proc.stdout),
    }
    return proc.stdout, audit


def verify(write: bool = False) -> dict:
    first, audit = capture()
    second, second_audit = capture()
    if first != second or audit != second_audit:
        raise AssertionError("independent native sapling captures differ")
    if write:
        FIXTURE.parent.mkdir(parents=True, exist_ok=True)
        FIXTURE.write_bytes(first)
        AUDIT.write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n")
    elif not FIXTURE.exists() or FIXTURE.read_bytes() != first:
        raise AssertionError("native sapling ray bounds differ from retained fixture")
    elif json.loads(AUDIT.read_text()) != audit:
        raise AssertionError("native sapling ray provenance differs from retained audit")
    return {
        "metadata_cases": 16,
        "ray_probes_per_case": 6,
        "output_sha256": sha(first),
        "jar_sha256": JAR_SHA,
        "repeat_identical": True,
    }


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    print(json.dumps(verify(parser.parse_args().write), indent=2))
