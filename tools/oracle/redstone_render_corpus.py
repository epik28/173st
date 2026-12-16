#!/usr/bin/env python3
"""Native Tessellator corpora for redstone blocks (REDSTONE-RENDER-001/002).

Two independent corpora share this entry point:

* ``redstone_render`` (v1, default) -- REDSTONE-RENDER-001-C01, frozen. The
  checker lives in ``tests/python/test_redstone_render_corpus.py`` and is
  imported read-only; this script never rewrites that fixture.
* ``redstone_render_002`` (``--v2``) -- REDSTONE-RENDER-002-C01: explicit
  neighbour scenes captured by ``RedstoneRender002Oracle``. ``input.tsv`` is
  the authoritative scene list, ``native.tsv`` the capture and ``audit.json``
  the pins.

Usage::

    python3 tools/oracle/redstone_render_corpus.py            # v1 offline check
    python3 tools/oracle/redstone_render_corpus.py --v2       # v2 offline check
    python3 tools/oracle/redstone_render_corpus.py --v2 --live [--write]

``--live`` compiles the oracle against the pinned JAR, runs it twice in fresh
JVM processes and requires byte-identical output. ``--write`` stores the v2
fixture only after both runs matched.
"""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES_V1 = ROOT / "tests/fixtures/redstone_render"
FIXTURES_V2 = ROOT / "tests/fixtures/redstone_render_002"
ORACLE_V1 = ROOT / "tools/oracle/src/RedstoneRenderOracle.java"
ORACLE_V2 = ROOT / "tools/oracle/src/RedstoneRender002Oracle.java"
STUB = ROOT / "tools/oracle/src/client_ui_stubs/org/lwjgl/LWJGLException.java"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
SCHEMA_V2 = "REDSTONE-RENDER-002-C01"
SETUP_V2 = ("synthetic xp proxy with native fd semantics; direct cv.b(uu,int,int,int); "
            "raw nw.g words; explicit neighbour cells from the frozen scene file; "
            "no native World/Chunk; no GL draw/flush")
CLASS_HASHES = {
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "cv": "ce8f363e1f7566530ac31680eabb8c715d9ddc7c97f31cf0a62f953e069a6863",
    "nw": "2facc45feb91d0fea0c5888ac6793a87ffa6e4cdf5b0cc4e418c6c162ca8bf33",
    "xp": "ea45eba1b7c4b08e8d8ad61c61d58b21b214b946d68e3a8c3cb6bcd08ef333d9",
    "sm": "8aab533178604f8388735bbb00b74bf2afaf2eeb49c98edd6822293e2dc0e903",
    "db": "3b8f2276ad485fe183685621090a5fbe2e1faf23ac51655021fe7596d8acf417",
    "xr": "bcc892e1884051f86d4d53fd3448c74bb0ce286fae025eb379e94230d470ca28",
    "oi": "72ef2ce5d99dd36f5326c7177ba8b01dba585d34a84a978add8908d4890e72c1",
    "wo": "fb6b2b888537451419659e59f4db5b4c2f0dd7b63a9f7f3ceb78a28e7e69c30f",
    "jq": "3f7ab2c288ea884e9aab49119a85e630d4f7638d45d8a84f0db2d397a3ef3c61",
    "h": "f2b289075389d12865e889f8ba07e6a929cbe5bca536617bc9c5b750926d268c",
    "ut": "ac595f9c5f91e535adcd68dac164adcd0b9fad5b42c32135206580b0e92dcc6f",
    "xq": "8b01667ccb849354193a77967360d08df120f79fed979dc23efdce6a98fc03cf",
    "e": "7710148b06f3c7706e634ffe9a9d0bfd93f975f2d7d1d54952f1e6c9c93eb852",
    "vm": "de491b271f4a805c89bf0132d8578f1fb22792959d1cd616ea68d9e0ffc1ae5c",
    "rw": "1f38ea082df026ac89fb6b5973fbaf848c3dceb742e0a0129feb139c8c2127cd",
    "ln": "2fc4925a07555360820ccc20648a7026ac13e5acafc643b3e0b039051c555d24",
    "jj": "05b8b6b39d8aeb61b53568921c1abdb51ddde664ee766383e0e72f1e4d9f5eec",
    "bt": "32018dcec6f1af1efa93baac09178456d9d2537367721875dae6547588a308f8",
}
SIDES = {"N": (0, 0, -1), "E": (1, 0, 0), "S": (0, 0, 1),
         "W": (-1, 0, 0), "U": (0, 1, 0), "D": (0, -1, 0)}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def _canonical_int(text, what):
    if not text or (text[0] == "0" and text != "0") or not text.isdigit():
        raise ValueError(f"non-canonical integer for {what}: {text!r}")
    return int(text)


def _configured_jar():
    configured = os.environ.get("MINECRAFT_BETA_173_JAR")
    if configured:
        return Path(configured).expanduser().resolve(strict=True)
    config = ROOT / "config/local.toml"
    for line in config.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line.startswith("client_jar") and "=" in line:
            return (ROOT / line.split("=", 1)[1].strip().strip('"')).resolve(strict=True)
    raise ValueError("config/local.toml has no client_jar")


def parse_scenes(raw):
    """Strictly parse ``input.tsv``; returns [(name, block, meta, {side: (id, meta)})]."""
    text = raw.decode("ascii", errors="strict")
    lines = text.splitlines()
    if len(lines) < 2 or lines[0] != f"#{SCHEMA_V2} input":
        raise ValueError("v2 scene header missing")
    if lines[1] != "#schema\tname\tblock\tmetadata\tneighbours":
        raise ValueError("v2 scene schema line missing")
    scenes = []
    names = set()
    for number, line in enumerate(lines[2:], start=3):
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 4:
            raise ValueError(f"v2 scene row {number} must have 4 fields")
        name = fields[0]
        if not name or any(not (ch.islower() or ch.isupper() or ch.isdigit() or ch == "-")
                          for ch in name):
            raise ValueError(f"invalid v2 scene name: {name!r}")
        if name in names:
            raise ValueError(f"duplicate v2 scene name: {name}")
        names.add(name)
        block = _canonical_int(fields[1], "scene block id")
        metadata = _canonical_int(fields[2], "scene metadata")
        if block > 255 or metadata > 15:
            raise ValueError(f"v2 scene block/meta out of range: {name}")
        neighbours = {}
        if fields[3]:
            for part in fields[3].split(","):
                side, _, cell = part.partition("=")
                if side in neighbours or side not in SIDES:
                    raise ValueError(f"invalid v2 neighbour side: {part!r}")
                id_text, _, meta_text = cell.partition(":")
                if ":" not in cell:
                    raise ValueError(f"v2 neighbour must be id:meta: {part!r}")
                neighbour_id = _canonical_int(id_text, "neighbour id")
                neighbour_meta = _canonical_int(meta_text, "neighbour metadata")
                if neighbour_id > 255 or neighbour_meta > 15:
                    raise ValueError(f"v2 neighbour out of range: {part!r}")
                neighbours[side] = (neighbour_id, neighbour_meta)
        scenes.append((name, block, metadata, neighbours))
    if not scenes:
        raise ValueError("v2 scene file has no rows")
    return scenes


def parse_native_v2(raw, scenes, input_sha):
    """Strictly parse the v2 oracle stdout and return its summary."""
    text = raw.decode("ascii", errors="strict")
    lines = text.splitlines()
    if not lines or not lines[0].startswith("#REDSTONE_RENDER_NATIVE_002\t1\t"):
        raise ValueError("native redstone-render-002 header missing")
    header = lines[0].split("\t")
    fields = [field.split("=", 1) for field in header[2:]]
    expected = [("jar", JAR_SHA), *CLASS_HASHES.items()]
    if [name for name, _ in fields] != [name for name, _ in expected] or \
            [value for _, value in fields] != [value for _, value in expected]:
        raise ValueError("pinned JAR or original render classes changed")
    if len(lines) < 6 or not lines[1].startswith("#bootstrap\t"):
        raise ValueError("native class-bootstrap audit missing")
    bootstrap_fields = dict(field.split("=", 1) for field in lines[1].split("\t")[1:])
    if set(bootstrap_fields) != {"bytes", "sha256", "base64"}:
        raise ValueError("malformed native bootstrap audit")
    bootstrap = base64.b64decode(bootstrap_fields["base64"], validate=True)
    if _canonical_int(bootstrap_fields["bytes"], "bootstrap bytes") != len(bootstrap) \
            or bootstrap_fields["sha256"] != digest(bootstrap):
        raise ValueError("native registry bootstrap audit mismatch")
    if lines[2] != f"#input\t{SCHEMA_V2}\tsha256={input_sha}":
        raise ValueError("native scene input hash differs from the frozen scene file")
    if lines[3] != f"#setup\t{SETUP_V2}":
        raise ValueError("native redstone-render invocation path is not documented")
    if lines[4] != f"#cases\t{len(scenes)}":
        raise ValueError("native case count mismatch")
    cursor = 5
    vertices = {}
    for index, (name, block_id, metadata, _) in enumerate(scenes):
        if cursor >= len(lines):
            raise ValueError("truncated native redstone-render-002 cases")
        row = lines[cursor].split("\t")
        if len(row) != 6 or row[0] != "case" or row[1] != name:
            raise ValueError(f"native case {index} is missing or out of order")
        if _canonical_int(row[2], "case block id") != block_id or \
                _canonical_int(row[3], "case metadata") != metadata:
            raise ValueError(f"native case {name} block/meta mismatch")
        rendered = _canonical_int(row[4], "case rendered flag")
        count = _canonical_int(row[5], "case vertex count")
        if rendered not in (0, 1):
            raise ValueError("case rendered flag must be 0/1")
        if rendered == 0 and count != 0:
            raise ValueError(f"unrendered case {name} still emitted vertices")
        cursor += 1
        for vertex_index in range(count):
            if cursor >= len(lines):
                raise ValueError("truncated native vertex rows")
            vertex = lines[cursor].split("\t")
            if len(vertex) != 11 or vertex[0] != "vertex" or vertex[1] != name:
                raise ValueError("native vertex row is not bound to its case")
            if _canonical_int(vertex[2], "vertex index") != vertex_index:
                raise ValueError("native vertex indices are not sequential")
            if any(len(word) != 8 or any(ch not in "0123456789abcdef" for ch in word)
                   for word in vertex[3:]):
                raise ValueError("native vertex words must be lowercase raw 32-bit hex")
            cursor += 1
        vertices[name] = count
    native_calls = (f"#native_calls\tcv.b(uu,int,int,int)={len(scenes)}"
                    "\tgl_draw=0\tgl_flush=0\tworld_native_loads=0")
    if cursor >= len(lines) or lines[cursor] != native_calls:
        raise ValueError("native renderer invocation/no-GL audit mismatch")
    cursor += 1
    world_calls = {}
    while cursor < len(lines) and lines[cursor].startswith("#world_call\t"):
        row = lines[cursor].split("\t")
        if len(row) != 3:
            raise ValueError("invalid native world-call audit")
        signature, count_text = row[1], row[2]
        name, _, arity = signature.partition("/")
        if not name.isalpha() or not arity.isdigit() or int(arity) == 0:
            raise ValueError("invalid native world-call signature")
        if signature in world_calls:
            raise ValueError("duplicate native world-call audit")
        if list(world_calls) and signature < list(world_calls)[-1]:
            raise ValueError("native world-call audit is not sorted")
        world_calls[signature] = _canonical_int(count_text, "world-call count")
        if world_calls[signature] <= 0:
            raise ValueError("native world-call count must be positive")
        cursor += 1
    if not world_calls or cursor != len(lines):
        raise ValueError("native world-call audit missing or has extra output")
    return {"cases": len(scenes), "vertices": sum(vertices.values()),
            "per_case_vertices": vertices, "world_calls": world_calls,
            "bootstrap_sha256": bootstrap_fields["sha256"],
            "native_sha256": digest(raw), "repeatable": True}


def fixture_check_v2(raw_override=None, input_override=None):
    raw = (FIXTURES_V2 / "native.tsv").read_bytes() if raw_override is None else raw_override
    input_raw = (FIXTURES_V2 / "input.tsv").read_bytes() if input_override is None else input_override
    scenes = parse_scenes(input_raw)
    result = parse_native_v2(raw, scenes, digest(input_raw))
    audit = json.loads((FIXTURES_V2 / "audit.json").read_text(encoding="utf-8"))
    if audit.get("schema") != SCHEMA_V2:
        raise ValueError("saved redstone-render-002 audit schema mismatch")
    if audit.get("jar_sha256") != JAR_SHA or audit.get("class_sha256") != CLASS_HASHES:
        raise ValueError("saved redstone-render-002 audit does not bind the JAR and classes")
    if audit.get("input_sha256") != digest(input_raw):
        raise ValueError("saved redstone-render-002 audit does not bind the scene input")
    if audit.get("native_sha256") != digest(raw) or \
            audit.get("native_sha256_runs") != [digest(raw), digest(raw)]:
        raise ValueError("saved redstone-render-002 audit does not bind native fixture and two runs")
    if audit.get("cases") != result["cases"] or audit.get("vertices") != result["vertices"]:
        raise ValueError("saved redstone-render-002 audit counts mismatch")
    if audit.get("per_case_vertices") != result["per_case_vertices"]:
        raise ValueError("saved redstone-render-002 audit per-case counts mismatch")
    if audit.get("world_calls") != result["world_calls"]:
        raise ValueError("saved redstone-render-002 audit world calls mismatch")
    if audit.get("bootstrap_sha256") != result["bootstrap_sha256"]:
        raise ValueError("saved redstone-render-002 audit bootstrap mismatch")
    if audit.get("oracle_source_sha256") != digest(ORACLE_V2.read_bytes()):
        raise ValueError("saved redstone-render-002 audit does not bind the oracle source")
    if audit.get("stub_source_sha256") != digest(STUB.read_bytes()):
        raise ValueError("saved redstone-render-002 audit does not bind the LWJGL stub source")
    if audit.get("repeatable") is not True:
        raise ValueError("saved redstone-render-002 audit does not prove two identical captures")
    return result


def _one_live_v2(jar, run_dir, scenes_path):
    classes = run_dir / "classes"
    classes.mkdir(parents=True)
    compiled = subprocess.run(
        ["javac", "-cp", str(jar), "-d", str(classes), str(ORACLE_V2), str(STUB)],
        capture_output=True, timeout=60)
    if compiled.returncode:
        raise RuntimeError(compiled.stderr.decode(errors="replace")[-3000:])
    result = subprocess.run(
        ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
         os.pathsep.join((str(classes), str(jar))), "RedstoneRender002Oracle",
         str(jar), str(scenes_path)],
        capture_output=True, timeout=120)
    if result.returncode or result.stderr:
        raise RuntimeError("native redstone-render-002 oracle failed/noisy: "
                           + result.stderr.decode(errors="replace")[-3000:])
    return result.stdout


def verify_live_v2(write=False):
    if not all(shutil.which(name) for name in ("javac", "java")):
        raise RuntimeError("live redstone-render-002 capture requires javac and java")
    jar = _configured_jar()
    if digest(jar.read_bytes()) != JAR_SHA:
        raise ValueError("configured original client JAR hash mismatch")
    scenes_path = FIXTURES_V2 / "input.tsv"
    scenes_raw = scenes_path.read_bytes()
    scenes = parse_scenes(scenes_raw)
    with tempfile.TemporaryDirectory(prefix="redstone-render-002-native-") as temp_name:
        temp = Path(temp_name)
        first_dir, second_dir = temp / "first", temp / "second"
        first_dir.mkdir()
        second_dir.mkdir()
        first = _one_live_v2(jar, first_dir, scenes_path)
        second = _one_live_v2(jar, second_dir, scenes_path)
        if first != second:
            raise AssertionError("independent original-client redstone-render-002 captures differ")
    result = parse_native_v2(first, scenes, digest(scenes_raw))
    audit = {**result, "schema": SCHEMA_V2, "jar_sha256": JAR_SHA,
             "class_sha256": CLASS_HASHES, "input_sha256": digest(scenes_raw),
             "native_sha256_runs": [digest(first), digest(second)],
             "oracle_source_sha256": digest(ORACLE_V2.read_bytes()),
             "stub_source_sha256": digest(STUB.read_bytes()), "repeatable": True}
    if write:
        (FIXTURES_V2 / "native.tsv").write_bytes(first)
        (FIXTURES_V2 / "audit.json").write_text(
            json.dumps(audit, indent=2) + "\n", encoding="utf-8")
    elif first != (FIXTURES_V2 / "native.tsv").read_bytes():
        raise AssertionError("live redstone-render-002 output differs from committed fixture")
    return audit


def _v1():
    sys.path.insert(0, str(ROOT / "tests/python"))
    import test_redstone_render_corpus as v1

    return v1


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--v2", action="store_true",
                        help="check the REDSTONE-RENDER-002 neighbour corpus")
    parser.add_argument("--live", action="store_true",
                        help="opt into running the pinned original client")
    parser.add_argument("--write", action="store_true",
                        help="write the v2 fixture after two identical live captures")
    args = parser.parse_args(argv)
    if args.write and not (args.live and args.v2):
        parser.error("--write requires --v2 --live")
    if args.v2:
        if args.live:
            report = verify_live_v2(write=args.write)
        else:
            report = fixture_check_v2()
        print(json.dumps(report, indent=2))
        return 0
    if args.live:
        report = _v1().verify_live(write=args.write)
    else:
        report = _v1().fixture_check()
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
