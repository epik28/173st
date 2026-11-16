#!/usr/bin/env python3
"""Compare isolated all-air sparse propagation with the pinned native capture.

This experiment does not implement opaque materials, player edits or production
relight. Its runtime is illustrative only and is not a game benchmark.
"""
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]


def main():
    subprocess.run(["python3", "tools/oracle/light_sparse_check.py", "--native-only"],
                   cwd=ROOT, check=True)
    result = subprocess.run(["cargo", "run", "--quiet", "--release", "--locked", "--offline",
                             "-p", "beta-core", "--example", "light_sparse_experimental"],
                            cwd=ROOT, stdout=subprocess.PIPE, check=True, text=True)
    actual = dict(field.split("=", 1) for field in result.stdout.split())
    native = json.loads((ROOT / "tests/fixtures/light_sparse/summary.json").read_text())["expected"]
    for key in ("sky_sha256", "negative_nonzero", "nonnegative_nonzero"):
        if actual.get(key) != native[key]:
            raise ValueError(f"{key}: native {native[key]}, experimental {actual.get(key)}")
    if actual.get("operations") != "685":
        raise ValueError("operation count differs from independently traced native queue")
    print("PASS: experimental sparse sky state and queue operation count match native")
    print(f"experimental runtime: {actual['elapsed_us']} us (not a game benchmark)")


if __name__ == "__main__":
    main()
