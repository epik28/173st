#!/usr/bin/env python3
"""REDSTONE-RENDER-001-C01 native Tessellator geometry corpus for redstone blocks.

The fixture is captured by calling the real Beta 1.7.3 ``cv.b(uu,int,int,int)``
renderer on a synthetic ``xp`` world (see ``tools/oracle/src/RedstoneRenderOracle.java``).
This module is both the offline checker and the unittest source:

    python3 tests/python/test_redstone_render_corpus.py --live --write
    python3 tests/python/test_redstone_render_corpus.py
    python3 -m unittest tests.python.test_redstone_render_corpus -v
"""
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fixtures/redstone_render"
ORACLE = ROOT / "tools/oracle/src/RedstoneRenderOracle.java"
STUB = ROOT / "tools/oracle/src/client_ui_stubs/org/lwjgl/LWJGLException.java"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
SCHEMA = "REDSTONE-RENDER-001-C01"
SUITE = ("REDSTONE-RENDER-001-C01\tids=55,75,76,69,77,93,94,33,29,34,36,23,54"
         "\twire=meta0..15x{isolated,north,east,south,west,cross-wire,cross-solid}"
         "\ttorch=75,76xmeta1..5\tlever=69xmeta1..6\tbutton=77xmeta1..6"
         "\trepeater=93,94xmeta0..3\tpiston=33,29xmeta0..5,8..13"
         "\thead=34,36xmeta0..5\tdispenser=23xmeta0..5\tchest=54xmeta0..3")
SETUP = ("synthetic xp proxy with native fd semantics; direct cv.b(uu,int,int,int); "
         "raw nw.g words; no native World/Chunk; no GL draw/flush")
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


def _cases():
    cases = []
    for meta in range(16):
        for side in ("isolated", "north", "east", "south", "west",
                     "cross-wire", "cross-solid"):
            cases.append((f"wire-{meta}-{side}", 55, meta))
    for block_id in (75, 76):
        for meta in range(1, 6):
            cases.append((f"torch-{block_id}-{meta}", block_id, meta))
    for meta in range(1, 7):
        cases.append((f"lever-{meta}", 69, meta))
        cases.append((f"button-{meta}", 77, meta))
    for block_id in (93, 94):
        for meta in range(4):
            cases.append((f"repeater-{block_id}-{meta}", block_id, meta))
    for block_id in (33, 29):
        for meta in (0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13):
            cases.append((f"piston-{block_id}-{meta}", block_id, meta))
    for block_id in (34, 36):
        for meta in range(6):
            cases.append((f"head-{block_id}-{meta}", block_id, meta))
    for meta in range(6):
        cases.append((f"dispenser-{meta}", 23, meta))
    for meta in range(4):
        cases.append((f"chest-{meta}", 54, meta))
    return tuple(cases)


CASES = _cases()
# cv.b(uu,33,III) has render type -1 (moving piston piece); it returns false and
# emits nothing. These are the only pinned empty cases.
EMPTY_CASES = frozenset(f"head-36-{meta}" for meta in range(6))
EXPECTED_CASES = 188
EXPECTED_VERTICES = 4362


def digest(data):
    return hashlib.sha256(data).hexdigest()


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


def _canonical_int(text, what):
    if not text or (text[0] == "0" and text != "0") or not text.isdigit():
        raise ValueError(f"non-canonical integer for {what}: {text!r}")
    return int(text)


def parse_native(raw):
    """Strictly parse the raw oracle stdout and return its summary."""
    text = raw.decode("ascii", errors="strict")
    lines = text.splitlines()
    if not lines or not lines[0].startswith("#REDSTONE_RENDER_NATIVE\t1\t"):
        raise ValueError("native redstone-render header missing")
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
    if lines[2] != f"#input\t{SUITE}\tsha256={digest(SUITE.encode('ascii'))}":
        raise ValueError("native suite input differs from the frozen C01 matrix")
    if lines[3] != f"#setup\t{SETUP}":
        raise ValueError("native redstone-render invocation path is not documented")
    if lines[4] != f"#cases\t{len(CASES)}":
        raise ValueError("native case count mismatch")
    cursor = 5
    vertices = {name: 0 for name, _, _ in CASES}
    for index, (name, block_id, meta) in enumerate(CASES):
        if cursor >= len(lines):
            raise ValueError("truncated native redstone-render cases")
        row = lines[cursor].split("\t")
        if len(row) != 6 or row[0] != "case" or row[1] != name:
            raise ValueError(f"native case {index} is missing or out of order")
        if _canonical_int(row[2], "case block id") != block_id or \
                _canonical_int(row[3], "case metadata") != meta:
            raise ValueError(f"native case {name} block/meta mismatch")
        rendered = _canonical_int(row[4], "case rendered flag")
        count = _canonical_int(row[5], "case vertex count")
        if rendered not in (0, 1):
            raise ValueError("case rendered flag must be 0/1")
        if name in EMPTY_CASES:
            if rendered != 0 or count != 0:
                raise ValueError(f"pinned empty case {name} is not empty")
        elif rendered != 1 or count == 0:
            raise ValueError(f"original renderer rejected a required case: {name}")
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
    native_calls = (f"#native_calls\tcv.b(uu,int,int,int)={len(CASES)}"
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
    return {"cases": len(CASES), "vertices": sum(vertices.values()),
            "per_case_vertices": vertices, "world_calls": world_calls,
            "bootstrap_sha256": bootstrap_fields["sha256"],
            "native_sha256": digest(raw), "repeatable": True}


def fixture_check(raw_override=None):
    raw = (FIXTURES / "native.tsv").read_bytes() if raw_override is None else raw_override
    result = parse_native(raw)
    audit = json.loads((FIXTURES / "audit.json").read_text(encoding="utf-8"))
    if audit.get("schema") != SCHEMA:
        raise ValueError("saved redstone-render audit schema mismatch")
    if audit.get("jar_sha256") != JAR_SHA or audit.get("class_sha256") != CLASS_HASHES:
        raise ValueError("saved redstone-render audit does not bind the JAR and classes")
    if audit.get("suite") != SUITE or audit.get("suite_sha256") != digest(SUITE.encode("ascii")):
        raise ValueError("saved redstone-render audit does not bind the suite")
    if audit.get("native_sha256") != digest(raw) or \
            audit.get("native_sha256_runs") != [digest(raw), digest(raw)]:
        raise ValueError("saved redstone-render audit does not bind native fixture and two runs")
    if audit.get("cases") != result["cases"] or audit.get("vertices") != result["vertices"]:
        raise ValueError("saved redstone-render audit counts mismatch")
    if audit.get("per_case_vertices") != result["per_case_vertices"]:
        raise ValueError("saved redstone-render audit per-case counts mismatch")
    if audit.get("world_calls") != result["world_calls"]:
        raise ValueError("saved redstone-render audit world calls mismatch")
    if audit.get("bootstrap_sha256") != result["bootstrap_sha256"]:
        raise ValueError("saved redstone-render audit bootstrap mismatch")
    if audit.get("oracle_source_sha256") != digest(ORACLE.read_bytes()):
        raise ValueError("saved redstone-render audit does not bind the oracle source")
    if audit.get("stub_source_sha256") != digest(STUB.read_bytes()):
        raise ValueError("saved redstone-render audit does not bind the LWJGL stub source")
    if audit.get("repeatable") is not True:
        raise ValueError("saved redstone-render audit does not prove two identical captures")
    if (FIXTURES / "input.tsv").read_text(encoding="ascii") != SUITE + "\n":
        raise ValueError("saved redstone-render input.tsv differs from the suite")
    return result


def one_live(jar, run_dir):
    classes = run_dir / "classes"
    classes.mkdir(parents=True)
    compiled = subprocess.run(
        ["javac", "-cp", str(jar), "-d", str(classes), str(ORACLE), str(STUB)],
        capture_output=True, timeout=60)
    if compiled.returncode:
        raise RuntimeError(compiled.stderr.decode(errors="replace")[-3000:])
    result = subprocess.run(
        ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
         os.pathsep.join((str(classes), str(jar))), "RedstoneRenderOracle", str(jar)],
        capture_output=True, timeout=120)
    if result.returncode or result.stderr:
        raise RuntimeError("native redstone-render oracle failed/noisy: "
                           + result.stderr.decode(errors="replace")[-3000:])
    parse_native(result.stdout)
    return result.stdout


def verify_live(write=False):
    if not all(shutil.which(name) for name in ("javac", "java")):
        raise RuntimeError("live redstone-render capture requires javac and java")
    jar = configured_jar()
    if digest(jar.read_bytes()) != JAR_SHA:
        raise ValueError("configured original client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="redstone-render-native-") as temp_name:
        temp = Path(temp_name)
        first_dir, second_dir = temp / "first", temp / "second"
        first_dir.mkdir()
        second_dir.mkdir()
        first, second = one_live(jar, first_dir), one_live(jar, second_dir)
        if first != second:
            raise AssertionError("independent original-client redstone-render captures differ")
    result = parse_native(first)
    audit = {**result, "schema": SCHEMA, "jar_sha256": JAR_SHA,
             "class_sha256": CLASS_HASHES, "suite": SUITE,
             "suite_sha256": digest(SUITE.encode("ascii")),
             "native_sha256_runs": [digest(first), digest(second)],
             "oracle_source_sha256": digest(ORACLE.read_bytes()),
             "stub_source_sha256": digest(STUB.read_bytes()), "repeatable": True}
    if write:
        FIXTURES.mkdir(parents=True, exist_ok=True)
        (FIXTURES / "input.tsv").write_text(SUITE + "\n", encoding="ascii")
        (FIXTURES / "native.tsv").write_bytes(first)
        (FIXTURES / "audit.json").write_text(
            json.dumps(audit, indent=2) + "\n", encoding="utf-8")
    elif first != (FIXTURES / "native.tsv").read_bytes():
        raise AssertionError("live redstone-render output differs from committed fixture")
    return audit


class RedstoneRenderFixtureTests(unittest.TestCase):
    def test_committed_native_vertices_are_well_formed(self):
        report = fixture_check()
        self.assertEqual(report["cases"], EXPECTED_CASES)
        self.assertEqual(report["vertices"], EXPECTED_VERTICES)
        per = report["per_case_vertices"]
        self.assertEqual(set(per), {name for name, _, _ in CASES})
        self.assertEqual(per["wire-0-isolated"], 12)
        self.assertEqual(per["wire-0-cross-wire"], 12)
        self.assertEqual(per["torch-75-5"], 30)
        self.assertEqual(per["torch-76-1"], 30)
        self.assertEqual(per["lever-1"], 72)
        self.assertEqual(per["button-1"], 36)
        self.assertEqual(per["repeater-93-0"], 90)
        self.assertEqual(per["piston-33-0"], 30)
        self.assertEqual(per["piston-29-13"], 30)
        self.assertEqual(per["head-34-0"], 54)
        self.assertEqual(per["head-36-0"], 0)
        self.assertEqual(per["dispenser-0"], 30)
        self.assertEqual(per["chest-0"], 30)

    def test_mutated_native_vertex_is_rejected(self):
        raw = (FIXTURES / "native.tsv").read_bytes()
        marker = b"vertex\twire-0-isolated\t0\t"
        offset = raw.index(marker) + len(marker)
        changed = bytearray(raw)
        changed[offset] = ord("1") if changed[offset] != ord("1") else ord("2")
        with self.assertRaisesRegex(ValueError, "does not bind native fixture"):
            fixture_check(bytes(changed))

    def test_reordered_cases_are_rejected(self):
        lines = (FIXTURES / "native.tsv").read_bytes().splitlines(keepends=True)

        def block(name):
            start = next(i for i, line in enumerate(lines)
                         if line.startswith(f"case\t{name}\t".encode()))
            end = next(i for i in range(start + 1, len(lines))
                       if lines[i].startswith(b"case\t")
                       or lines[i].startswith(b"#native_calls"))
            return start, end

        first, second = block("wire-0-isolated"), block("wire-0-north")
        changed = (lines[:first[0]] + lines[second[0]:second[1]]
                   + lines[first[1]:second[0]] + lines[first[0]:first[1]]
                   + lines[second[1]:])
        with self.assertRaisesRegex(ValueError, "missing or out of order"):
            fixture_check(b"".join(changed))

    def test_truncated_vertex_rows_are_rejected(self):
        lines = (FIXTURES / "native.tsv").read_bytes().splitlines(keepends=True)
        end = next(i for i, line in enumerate(lines) if line.startswith(b"#native_calls"))
        with self.assertRaises(ValueError):
            fixture_check(b"".join(lines[:end - 1] + lines[end:]))

    def test_header_jar_mutation_is_rejected(self):
        raw = (FIXTURES / "native.tsv").read_bytes()
        with self.assertRaisesRegex(ValueError, "pinned JAR"):
            parse_native(raw.replace(JAR_SHA.encode(), b"0" * 64, 1))

    def test_world_call_mutation_is_rejected(self):
        raw = (FIXTURES / "native.tsv").read_bytes()
        marker = b"#world_call\th/3\t"
        start = raw.index(marker) + len(marker)
        end = raw.index(b"\n", start)
        count = int(raw[start:end])
        with self.assertRaises(ValueError):
            fixture_check(raw[:start] + str(count + 1).encode() + raw[end:])

    def test_uppercase_vertex_word_is_rejected(self):
        raw = (FIXTURES / "native.tsv").read_bytes()
        marker = b"vertex\twire-0-isolated\t0\t"
        offset = raw.index(marker) + len(marker)
        changed = bytearray(raw)
        changed[offset:offset + 8] = b"3EE00000"
        with self.assertRaisesRegex(ValueError, "lowercase raw 32-bit hex"):
            parse_native(bytes(changed))

    def test_non_canonical_vertex_count_is_rejected(self):
        raw = (FIXTURES / "native.tsv").read_bytes()
        marker = b"case\twire-0-isolated\t55\t0\t1\t12\n"
        with self.assertRaisesRegex(ValueError, "non-canonical integer"):
            parse_native(raw.replace(marker, marker.replace(b"\t12\n", b"\t012\n"), 1))

    def test_duplicated_vertex_row_is_rejected(self):
        lines = (FIXTURES / "native.tsv").read_bytes().splitlines(keepends=True)
        start = next(i for i, line in enumerate(lines)
                     if line.startswith(b"vertex\twire-0-isolated\t0\t"))
        with self.assertRaises(ValueError):
            fixture_check(b"".join(lines[:start + 1] + [lines[start]] + lines[start + 1:]))

    def test_extra_case_is_rejected(self):
        lines = (FIXTURES / "native.tsv").read_bytes().splitlines(keepends=True)
        first = next(i for i, line in enumerate(lines) if line.startswith(b"case\t"))
        with self.assertRaises(ValueError):
            fixture_check(b"".join(lines[:first] + [lines[first]] + lines[first:]))


@unittest.skipUnless(os.environ.get("BETA_LIVE_REDSTONE_RENDER") == "1",
                     "set BETA_LIVE_REDSTONE_RENDER=1 to invoke the pinned original client")
class LiveRedstoneRenderTests(unittest.TestCase):
    def test_two_native_captures_match_committed_reference(self):
        report = verify_live()
        self.assertEqual(report["cases"], EXPECTED_CASES)
        self.assertEqual(report["vertices"], fixture_check()["vertices"])


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true",
                        help="opt into running the pinned original client")
    parser.add_argument("--write", action="store_true",
                        help="write fixture after two identical live captures")
    args = parser.parse_args()
    if args.write and not args.live:
        parser.error("--write requires --live")
    print(json.dumps(verify_live(write=args.write) if args.live else fixture_check(),
                     indent=2))
