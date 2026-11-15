"""Verify in-memory native sapling placement against retained fixture."""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
JAR = ROOT / "../.local/minecraft/client-b1.7.3.jar"
FIXTURE = ROOT / "tests/fixtures/sapling_placement/native.tsv"
AUDIT = ROOT / "tests/fixtures/sapling_placement/audit.json"
SOURCES = [ROOT / "tools/oracle/src/SaplingPlacementOracle.java", ROOT / "tools/oracle/src/PlacementVariantOracle.java"]
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def capture() -> tuple[bytes, dict]:
    jar = JAR.resolve(strict=True)
    if sha(jar.read_bytes()) != JAR_SHA:
        raise ValueError("pinned client mismatch")
    with tempfile.TemporaryDirectory(prefix="sapling-placement-") as temp:
        subprocess.run(["javac", "-cp", str(jar), "-d", temp, *map(str, SOURCES)], check=True, capture_output=True, timeout=40)
        result = subprocess.run(["java", "-XX:-UsePerfData", "-Xmx512m", "-cp", f"{temp}:{jar}", "SaplingPlacementOracle", str(jar)], check=True, capture_output=True, timeout=120)
    audit = json.loads(result.stderr)
    if audit.get("jar_sha256") != JAR_SHA or audit.get("native_cases") != 1800 or not audit.get("repeat_identical") or audit.get("save_access") is not False:
        raise ValueError("invalid provenance")
    if set(audit.get("classes", {})) != {"fd", "lm", "uu", "gm", "ck", "iz", "ob", "gs"}:
        raise ValueError("missing native classes")
    if len(result.stdout.splitlines()) != 1801:
        raise ValueError("invalid fixture size")
    audit["sources_sha256"] = {s.name: sha(s.read_bytes()) for s in SOURCES}
    audit["output_sha256"] = sha(result.stdout)
    return result.stdout, audit


def main() -> None:
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    first, audit = capture()
    second, audit2 = capture()
    if first != second or audit != audit2:
        raise ValueError("independent captures differ")
    if args.write:
        FIXTURE.parent.mkdir(parents=True, exist_ok=True)
        FIXTURE.write_bytes(first)
        AUDIT.write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n")
    elif FIXTURE.read_bytes() != first or json.loads(AUDIT.read_text()) != audit:
        raise ValueError("fixture or provenance changed")
    print(json.dumps({"cases": 1800, "repeat_identical": True, "sha256": audit["output_sha256"]}))


if __name__ == "__main__":
    main()
