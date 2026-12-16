#!/usr/bin/env python3
"""REDSTONE-RENDER-002-C01 neighbour-rich native Tessellator corpus.

The fixture is captured by ``tools/oracle/src/RedstoneRender002Oracle.java``
calling the real Beta 1.7.3 ``cv.b(uu,int,int,int)`` renderer on a synthetic
``xp`` world. ``input.tsv`` is the authoritative scene list, ``native.tsv`` the
capture, ``audit.json`` the pins. This module is both the unittest source and
an offline checker:

    python3 -m unittest tests.python.test_redstone_render_002_corpus -v
    python3 tools/oracle/redstone_render_corpus.py --v2
"""
import base64
import importlib.util
import json
import os
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fixtures/redstone_render_002"


def _load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


CORPUS = _load("redstone_render_corpus", ROOT / "tools/oracle/redstone_render_corpus.py")

EXPECTED_CASES = 232
EXPECTED_VERTICES = 10212


class RedstoneRender002FixtureTests(unittest.TestCase):
    def test_committed_native_vertices_are_well_formed(self):
        report = CORPUS.fixture_check_v2()
        self.assertEqual(report["cases"], EXPECTED_CASES)
        self.assertEqual(report["vertices"], EXPECTED_VERTICES)
        per = report["per_case_vertices"]
        scenes = CORPUS.parse_scenes((FIXTURES / "input.tsv").read_bytes())
        self.assertEqual(set(per), {name for name, _, _, _ in scenes})
        # Wire geometry is selected by the soft mask: every mask emits the two
        # native layers (12 vertices) and the 16 masks collapse to 11 distinct
        # vertex sets (mask 0 and mask 15 share their full-cell geometry).
        soft = [per[f"wire-soft-{mask}"] for mask in range(16)]
        self.assertEqual(soft, [12] * 16)
        # Boundary culling removes exactly one face from a standard cube.
        self.assertEqual(per["piston-33-0"], 30)
        self.assertEqual(per["piston-33-0-stone-N"], 24)
        self.assertEqual(per["lever-0"], 66)
        self.assertEqual(per["button-stone-2-E"], 30)
        # Repeaters pin direction and delay; the moving piston is empty.
        self.assertEqual(per["repeater-93-0"], 90)
        self.assertEqual(per["repeater-94-15"], 90)
        self.assertEqual(per["head-36-0"], 0)

    def test_mutated_native_vertex_is_rejected(self):
        raw = (FIXTURES / "native.tsv").read_bytes()
        marker = b"vertex\twire-soft-0\t0\t"
        offset = raw.index(marker) + len(marker)
        changed = bytearray(raw)
        changed[offset] = ord("1") if changed[offset] != ord("1") else ord("2")
        with self.assertRaisesRegex(ValueError, "does not bind native fixture"):
            CORPUS.fixture_check_v2(raw_override=bytes(changed))

    def test_reordered_cases_are_rejected(self):
        lines = (FIXTURES / "native.tsv").read_bytes().splitlines(keepends=True)

        def block(name):
            start = next(i for i, line in enumerate(lines)
                         if line.startswith(f"case\t{name}\t".encode()))
            end = next(i for i in range(start + 1, len(lines))
                       if lines[i].startswith(b"case\t")
                       or lines[i].startswith(b"#native_calls"))
            return start, end

        first, second = block("wire-soft-0"), block("wire-soft-1")
        changed = (lines[:first[0]] + lines[second[0]:second[1]]
                   + lines[first[1]:second[0]] + lines[first[0]:first[1]]
                   + lines[second[1]:])
        with self.assertRaisesRegex(ValueError, "missing or out of order"):
            CORPUS.fixture_check_v2(raw_override=b"".join(changed))

    def test_truncated_vertex_rows_are_rejected(self):
        lines = (FIXTURES / "native.tsv").read_bytes().splitlines(keepends=True)
        end = next(i for i, line in enumerate(lines) if line.startswith(b"#native_calls"))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check_v2(raw_override=b"".join(lines[:end - 1] + lines[end:]))

    def test_header_jar_mutation_is_rejected(self):
        raw = (FIXTURES / "native.tsv").read_bytes()
        scenes = (FIXTURES / "input.tsv").read_bytes()
        with self.assertRaisesRegex(ValueError, "pinned JAR"):
            CORPUS.parse_native_v2(raw.replace(CORPUS.JAR_SHA.encode(), b"0" * 64, 1),
                                   CORPUS.parse_scenes(scenes), CORPUS.digest(scenes))

    def test_world_call_mutation_is_rejected(self):
        raw = (FIXTURES / "native.tsv").read_bytes()
        marker = b"#world_call\th/3\t"
        start = raw.index(marker) + len(marker)
        end = raw.index(b"\n", start)
        count = int(raw[start:end])
        with self.assertRaises(ValueError):
            CORPUS.fixture_check_v2(
                raw_override=raw[:start] + str(count + 1).encode() + raw[end:])

    def test_uppercase_vertex_word_is_rejected(self):
        raw = (FIXTURES / "native.tsv").read_bytes()
        marker = b"vertex\twire-soft-0\t0\t"
        offset = raw.index(marker) + len(marker)
        changed = bytearray(raw)
        changed[offset:offset + 8] = b"3EE00000"
        scenes = (FIXTURES / "input.tsv").read_bytes()
        with self.assertRaisesRegex(ValueError, "lowercase raw 32-bit hex"):
            CORPUS.parse_native_v2(bytes(changed), CORPUS.parse_scenes(scenes),
                                   CORPUS.digest(scenes))

    def test_non_canonical_vertex_count_is_rejected(self):
        raw = (FIXTURES / "native.tsv").read_bytes()
        marker = b"case\twire-soft-0\t55\t0\t1\t12\n"
        scenes = (FIXTURES / "input.tsv").read_bytes()
        with self.assertRaisesRegex(ValueError, "non-canonical integer"):
            CORPUS.parse_native_v2(raw.replace(marker, marker.replace(b"\t12\n", b"\t012\n"), 1),
                                   CORPUS.parse_scenes(scenes), CORPUS.digest(scenes))

    def test_duplicated_vertex_row_is_rejected(self):
        lines = (FIXTURES / "native.tsv").read_bytes().splitlines(keepends=True)
        start = next(i for i, line in enumerate(lines)
                     if line.startswith(b"vertex\twire-soft-0\t0\t"))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check_v2(
                raw_override=b"".join(lines[:start + 1] + [lines[start]] + lines[start + 1:]))

    def test_extra_case_is_rejected(self):
        lines = (FIXTURES / "native.tsv").read_bytes().splitlines(keepends=True)
        first = next(i for i, line in enumerate(lines) if line.startswith(b"case\t"))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check_v2(raw_override=b"".join(lines[:first] + [lines[first]] + lines[first:]))

    def test_mutated_scene_input_is_rejected(self):
        raw = (FIXTURES / "input.tsv").read_bytes()
        changed = raw.replace(b"wire-soft-1\t55\t0\tN=55:0,D=1:0",
                              b"wire-soft-1\t55\t0\tN=55:1,D=1:0")
        self.assertNotEqual(raw, changed)
        with self.assertRaises(ValueError):
            CORPUS.fixture_check_v2(input_override=changed)

    def test_scene_duplicate_side_is_rejected(self):
        raw = (FIXTURES / "input.tsv").read_bytes()
        with self.assertRaisesRegex(ValueError, "invalid v2 neighbour side"):
            CORPUS.parse_scenes(raw.replace(b"N=55:0,D=1:0", b"N=55:0,N=1:0,D=1:0", 1))

    def test_bootstrap_payload_is_pinned(self):
        lines = (FIXTURES / "native.tsv").read_bytes().splitlines()
        fields = dict(field.split(b"=", 1) for field in lines[1].split(b"\t")[1:])
        self.assertEqual(base64.b64decode(fields[b"base64"]),
                         b"16 achievements\n151 recipes\n")
        self.assertEqual(fields[b"sha256"].decode(), CORPUS.digest(
            b"16 achievements\n151 recipes\n"))


@unittest.skipUnless(os.environ.get("BETA_LIVE_REDSTONE_RENDER_002") == "1",
                     "set BETA_LIVE_REDSTONE_RENDER_002=1 to invoke the pinned original client")
class LiveRedstoneRender002Tests(unittest.TestCase):
    def test_two_native_captures_match_committed_reference(self):
        report = CORPUS.verify_live_v2()
        self.assertEqual(report["cases"], EXPECTED_CASES)
        self.assertEqual(report["vertices"], CORPUS.fixture_check_v2()["vertices"])


if __name__ == "__main__":
    print(json.dumps(CORPUS.fixture_check_v2(), indent=2))
