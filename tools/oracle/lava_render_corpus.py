#!/usr/bin/env python3
"""Verify/replay the pinned Beta client lava-geometry corpus.

The corpus is the accepted water matrix with IDs 8/9 replaced by lava 10/11,
plus Nether-context scenes recorded with dimension -1. The synthetic world is
an ``xp`` proxy: ``cv.b(uu,int,int,int)`` is the real pinned client renderer and
the eight raw Tessellator words per vertex are read from ``nw.g``/``nw.o``.

Dimension -1 cannot change this render path: the ``xp`` interface exposes no
dimension accessor. Nether rows therefore pin the recorded dimension and
exercise Nether-typical coordinates/neighbours, not dimension-dependent
branching (there is none in ``cv.b``).
"""
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fixtures/lava_render"
ORACLE = ROOT / "tools/oracle/src/LavaOracle.java"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
SUITE = ("LAVA-RENDER-001-C01\tids=10,11\tmetadata=0..15\tneighbors="
         "east-source,west-flow,north-source,south-flow,diagonal-lava,four-sources,"
         "lava-above,flow-column,solid-east,solid-west,solid-north,solid-south"
         "\tdimensions=0,-1")
SAMPLES = ([f"level-{block_id}-{meta}" for block_id in (10, 11) for meta in range(16)] + [
    "east-source", "west-flow", "north-source", "south-flow", "diagonal-lava",
    "four-sources", "lava-above", "flow-column", "solid-east", "solid-west",
    "solid-north", "solid-south",
])
NETHER_SAMPLES = ["nether-lava-sea", "nether-lava-fall", "nether-lava-ceiling",
                  "nether-lava-bottom"]
EXPECTED_CASES = {name: tuple(int(part) for part in name.split("-")[1:])
                  for name in SAMPLES[:32]}
EXPECTED_CASES.update({
    "east-source": (11, 0), "west-flow": (11, 0), "north-source": (11, 0),
    "south-flow": (11, 0), "diagonal-lava": (11, 0), "four-sources": (11, 0),
    "lava-above": (11, 0), "flow-column": (10, 8), "solid-east": (11, 0),
    "solid-west": (11, 0), "solid-north": (11, 0), "solid-south": (11, 0),
})
EXPECTED_NETHER = {
    "nether-lava-sea": (10, 0), "nether-lava-fall": (10, 0),
    "nether-lava-ceiling": (11, 0), "nether-lava-bottom": (10, 3),
}
EXPECTED_CLASSES = {
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "cv": "ce8f363e1f7566530ac31680eabb8c715d9ddc7c97f31cf0a62f953e069a6863",
    "nw": "2facc45feb91d0fea0c5888ac6793a87ffa6e4cdf5b0cc4e418c6c162ca8bf33",
}
SETUP = ("synthetic xp proxy; direct cv.b(uu,x,y,z); raw nw.g words; "
         "no native World/Chunk; no GL draw/flush")
EXPECTED_WORLD_CALLS = [
    ["#world_call", "c/3", "432"],
    ["#world_call", "e/3", "355"],
    ["#world_call", "f/3", "2603"],
    ["#world_call", "g/3", "227"],
]
HEX = frozenset("0123456789abcdef")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def _canonical_int(value, context):
    if not value or not value.isdigit() or str(int(value)) != value:
        raise ValueError(f"{context}: non-canonical integer {value!r}")
    return int(value)


def _fields(line, count, context, prefix=None):
    row = line.split("\t")
    if len(row) != count:
        raise ValueError(f"{context}: expected {count} fields, got {len(row)}")
    if prefix is not None and row[0] != prefix:
        raise ValueError(f"{context}: row tag {row[0]!r}")
    return row


def _keyed(fields, context):
    result = {}
    for field in fields:
        if "=" not in field:
            raise ValueError(f"{context}: field without '=': {field!r}")
        key, value = field.split("=", 1)
        if not key or not value or key in result:
            raise ValueError(f"{context}: empty or duplicate field {key!r}")
        result[key] = value
    return result


def _vertex(row, tag, name, context):
    if len(row) != 10 or row[0] != tag or row[1] != name:
        raise ValueError(f"{context}: vertex row is not bound to its case")
    for word in row[2:]:
        if len(word) != 8 or any(ch not in HEX for ch in word):
            raise ValueError(f"{context}: vertex words must be lowercase raw 32-bit hex")


def parse_native(raw):
    if not isinstance(raw, bytes) or not raw or not raw.endswith(b"\n"):
        raise ValueError("native lava document must be non-empty and newline-terminated")
    if b"\r" in raw or b"\x00" in raw:
        raise ValueError("native lava document must be LF-only ASCII without NUL")
    text = raw.decode("ascii", errors="strict")
    lines = text.split("\n")[:-1]
    if any(not line for line in lines):
        raise ValueError("native lava document contains an empty line")
    if not lines or not lines[0].startswith("#LAVA_NATIVE\t1\t"):
        raise ValueError("native lava header missing")
    header = _keyed(lines[0].split("\t")[2:], "native lava header")
    if header != {"jar": JAR_SHA, **EXPECTED_CLASSES}:
        raise ValueError("pinned lava source or original classes changed")
    if lines[0].split("\t")[2:] != [f"jar={JAR_SHA}"] + [
            f"{name}={value}" for name, value in EXPECTED_CLASSES.items()]:
        raise ValueError("native lava header fields are reordered")
    if len(lines) < 6 or not lines[1].startswith("#bootstrap\t"):
        raise ValueError("native class-bootstrap audit missing")
    bootstrap_fields = _keyed(lines[1].split("\t")[1:], "native bootstrap")
    if list(bootstrap_fields) != ["bytes", "sha256", "base64"]:
        raise ValueError("native bootstrap fields are missing or out of order")
    _canonical_int(bootstrap_fields["bytes"], "native bootstrap")
    try:
        bootstrap = base64.b64decode(bootstrap_fields["base64"], validate=True)
    except Exception as error:
        raise ValueError("native bootstrap base64 is invalid") from error
    if int(bootstrap_fields["bytes"]) != len(bootstrap):
        raise ValueError("native bootstrap byte count mismatch")
    if bootstrap_fields["sha256"] != digest(bootstrap):
        raise ValueError("native registry bootstrap audit mismatch")
    suite_hash = digest(SUITE.encode("ascii"))
    if lines[2] != f"#input\t{SUITE}\tsha256={suite_hash}":
        raise ValueError("native suite input differs from the frozen C01 matrix")
    if lines[3] != f"#setup\t{SETUP}":
        raise ValueError("native lava invocation path is not documented")
    if lines[4] != f"#cases\t{len(SAMPLES)}":
        raise ValueError("native case count mismatch")
    cursor = 5
    cases = []
    vertices = {name: 0 for name in SAMPLES}
    for name in SAMPLES:
        if cursor >= len(lines):
            raise ValueError("truncated native lava case section")
        row = _fields(lines[cursor], 6, f"native case {name}", "case")
        if row[1] != name:
            raise ValueError("native lava cases are incomplete or out of order")
        if (_canonical_int(row[2], f"native case {name} id"),
                _canonical_int(row[3], f"native case {name} meta")) != EXPECTED_CASES[name]:
            raise ValueError(f"native case {name} has unexpected block id/metadata")
        if row[4] != "1":
            raise ValueError("original lava renderer rejected a required case")
        count = _canonical_int(row[5], f"native case {name}")
        if count == 0:
            raise ValueError("native lava case emitted no vertices")
        cases.append(row)
        cursor += 1
        for _ in range(count):
            if cursor >= len(lines):
                raise ValueError("truncated native vertex rows")
            _vertex(lines[cursor].split("\t"), "vertex", name, "native vertex")
            vertices[name] += 1
            cursor += 1
    if cursor >= len(lines) or lines[cursor] != f"#nether_cases\t{len(NETHER_SAMPLES)}":
        raise ValueError("native Nether case count mismatch")
    cursor += 1
    nether_cases = []
    nether_vertices = {name: 0 for name in NETHER_SAMPLES}
    for name in NETHER_SAMPLES:
        if cursor >= len(lines):
            raise ValueError("truncated native Nether case section")
        row = _fields(lines[cursor], 7, f"native Nether case {name}", "nether_case")
        if row[1] != name:
            raise ValueError("native Nether cases are incomplete or out of order")
        if (_canonical_int(row[2], f"native Nether case {name} id"),
                _canonical_int(row[3], f"native Nether case {name} meta")) != EXPECTED_NETHER[name]:
            raise ValueError(f"native Nether case {name} has unexpected block id/metadata")
        if row[4] != "1":
            raise ValueError("original lava renderer rejected a required Nether case")
        count = _canonical_int(row[5], f"native Nether case {name}")
        if count == 0 or row[6] != "-1":
            raise ValueError("native Nether case must be non-empty and dimension -1")
        nether_cases.append(row)
        cursor += 1
        for _ in range(count):
            if cursor >= len(lines):
                raise ValueError("truncated native Nether vertex rows")
            _vertex(lines[cursor].split("\t"), "nether_vertex", name, "native Nether vertex")
            nether_vertices[name] += 1
            cursor += 1
    calls = len(SAMPLES) + len(NETHER_SAMPLES)
    if cursor >= len(lines) or lines[cursor] != (
            f"#native_calls\tcv.b(uu,int,int,int)={calls}\tgl_draw=0\tgl_flush=0\tworld_native_loads=0"):
        raise ValueError("native renderer invocation/no-GL audit mismatch")
    cursor += 1
    world_calls = []
    while cursor < len(lines) and lines[cursor].startswith("#world_call\t"):
        row = lines[cursor].split("\t")
        if len(row) != 3 or _canonical_int(row[2], "native world call") <= 0:
            raise ValueError("invalid native world-call audit")
        world_calls.append(row)
        cursor += 1
    if cursor != len(lines):
        raise ValueError("native lava document has extra output")
    if world_calls != EXPECTED_WORLD_CALLS:
        raise ValueError("native world-call audit differs from the pinned matrix")
    return {"cases": len(cases), "vertices": sum(vertices.values()),
            "per_case_vertices": vertices, "nether_cases": len(nether_cases),
            "nether_vertices": sum(nether_vertices.values()),
            "per_nether_vertices": nether_vertices, "native_calls": world_calls,
            "native_sha256": digest(raw), "repeatable": True}


def configured_jar():
    configured = os.environ.get("MINECRAFT_BETA_173_JAR")
    if configured:
        return Path(configured).expanduser().resolve(strict=True)
    config = ROOT / "config/local.toml"
    for line in config.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line.startswith("client_jar") and "=" in line:
            return (ROOT / line.split("=", 1)[1].strip().strip('"')).resolve(strict=True)
    raise ValueError("config/local.toml has no client_jar")


def one_live(jar, run_dir):
    classes = run_dir / "classes"
    classes.mkdir(parents=True)
    compiled = subprocess.run(["javac", "-cp", str(jar), "-d", str(classes), str(ORACLE)],
                              capture_output=True, timeout=40)
    if compiled.returncode:
        raise RuntimeError(compiled.stderr.decode(errors="replace")[-3000:])
    result = subprocess.run(["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
                             os.pathsep.join((str(classes), str(jar))), "LavaOracle", str(jar)],
                            capture_output=True, timeout=90)
    if result.returncode or result.stderr:
        raise RuntimeError("native lava oracle failed/noisy: " + result.stderr.decode(errors="replace")[-3000:])
    parse_native(result.stdout)
    return result.stdout


def audit_for(raw):
    result = parse_native(raw)
    return {**result, "jar_sha256": JAR_SHA, "suite_sha256": digest(SUITE.encode("ascii")),
            "oracle_source_sha256": digest(ORACLE.read_bytes()), "repeatable": True}


def fixture_check(raw_override=None, audit_override=None):
    raw = ((FIXTURES / "native.tsv").read_bytes() if raw_override is None else raw_override)
    result = parse_native(raw)
    audit_raw = ((FIXTURES / "audit.json").read_bytes() if audit_override is None else audit_override)
    try:
        audit = json.loads(audit_raw.decode("utf-8"))
    except (UnicodeError, json.JSONDecodeError) as error:
        raise ValueError("saved lava audit is not valid JSON") from error
    if audit != audit_for(raw):
        raise ValueError("saved lava audit does not bind native fixture, JAR, suite and oracle")
    if (FIXTURES / "input.tsv").read_text("ascii") != SUITE + "\n":
        raise ValueError("saved lava input matrix differs from the frozen C01 suite")
    return result


def provenance(raw):
    result = parse_native(raw)
    return f"""# LAVA-RENDER-001 C01 native source and geometry corpus

`native.tsv` was captured twice by `LavaOracle` against the pinned Beta 1.7.3
client JAR (`{JAR_SHA}`). The adapter directly calls
`cv.b(uu,int,int,int)` for {result['cases']} isolated synthetic lava scenes and
records the actual eight integer words written per vertex in original `nw.g`.
These rows are native output, not values computed by a Java reimplementation.

The primary matrix is the accepted water corpus shape with water IDs 8/9
replaced by lava 10/11: metadata 0..15 for both IDs plus {len(SAMPLES) - 32}
neighbour arrangements (cardinal source/flow/solid, diagonal lava, four sources,
lava above, and a falling column), for {result['vertices']} submitted vertices.
{len(NETHER_SAMPLES)} additional Nether-context scenes are recorded with dimension -1
(Nether lava sea at y=32, falling lava, ceiling at y=126/127, world bottom at
y=0) for {result['nether_vertices']} more vertices; `xp` exposes no dimension
accessor, so these rows pin the dimension and Nether coordinates rather than
dimension-dependent branching, which does not exist in `cv.b`. Both independent
JVM executions matched byte-for-byte; the output SHA-256 is recorded in
`audit.json`.

The synthetic `xp` proxy provides a tiny block/material/light environment. It
does not instantiate a native World or Chunk. The adapter does not call GL draw
or flush; it resets only the original Tessellator's private batch counters
between direct renderer calls so the native vertex words can be read without
submitting a frame. This corpus establishes renderer geometry and vertex
attributes only. It does not establish GPU blending, full-scene lava parity,
fluid simulation, lava movement, or light/particle behaviour.
"""


def verify_live(write=False):
    if not all(shutil.which(name) for name in ("javac", "java")):
        raise RuntimeError("live lava capture requires javac and java")
    jar = configured_jar()
    if digest(jar.read_bytes()) != JAR_SHA:
        raise ValueError("configured original client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="lava-native-") as temp_name:
        temp = Path(temp_name)
        first_dir, second_dir = temp / "first", temp / "second"
        first_dir.mkdir(); second_dir.mkdir()
        first, second = one_live(jar, first_dir), one_live(jar, second_dir)
        if first != second:
            raise AssertionError("independent original-client lava captures differ")
    audit = audit_for(first)
    if write:
        FIXTURES.mkdir(parents=True, exist_ok=True)
        (FIXTURES / "input.tsv").write_text(SUITE + "\n", encoding="ascii")
        (FIXTURES / "native.tsv").write_bytes(first)
        (FIXTURES / "audit.json").write_text(json.dumps(audit, indent=2) + "\n", encoding="utf-8")
        (FIXTURES / "provenance.md").write_text(provenance(first), encoding="ascii")
    elif first != (FIXTURES / "native.tsv").read_bytes():
        raise AssertionError("live lava output differs from committed fixture")
    return audit


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true", help="opt into running the pinned original client")
    parser.add_argument("--write", action="store_true", help="write fixture after two identical live captures")
    args = parser.parse_args()
    if args.write and not args.live:
        parser.error("--write requires --live")
    print(json.dumps(verify_live(write=args.write) if args.live else fixture_check(), indent=2))
