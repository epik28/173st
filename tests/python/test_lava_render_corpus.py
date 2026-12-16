"""LAVA-RENDER-001-C01 native lava geometry fixture and opt-in direct-client capture."""
import os
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest import mock

from tools.oracle import lava_render_corpus


def fixture_lines():
    return lava_render_corpus.FIXTURES.joinpath("native.tsv").read_text("ascii").splitlines(keepends=True)


class LavaRenderFixtureTests(unittest.TestCase):
    def test_committed_native_vertices_are_well_formed(self):
        report = lava_render_corpus.fixture_check()
        self.assertEqual(report["cases"], 44)
        self.assertEqual(report["vertices"], 1242)
        self.assertEqual(report["nether_cases"], 4)
        self.assertEqual(report["nether_vertices"], 54)
        self.assertEqual(report["per_case_vertices"]["level-10-0"], 30)
        self.assertEqual(report["per_case_vertices"]["flow-column"], 30)
        self.assertEqual(report["per_nether_vertices"]["nether-lava-bottom"], 24)
        self.assertEqual((lava_render_corpus.FIXTURES / "input.tsv").read_text("ascii"),
                         lava_render_corpus.SUITE + "\n")

    def test_mutated_native_vertex_is_rejected(self):
        raw = (lava_render_corpus.FIXTURES / "native.tsv").read_bytes()
        marker = b"vertex\tlevel-10-0\t"
        offset = raw.index(marker) + len(marker)
        changed = bytearray(raw)
        changed[offset] = ord("1") if changed[offset] != ord("1") else ord("2")
        with self.assertRaises(ValueError):
            lava_render_corpus.fixture_check(bytes(changed))

    def test_mutated_class_pin_is_rejected(self):
        raw = (lava_render_corpus.FIXTURES / "native.tsv").read_bytes()
        changed = raw.replace(lava_render_corpus.EXPECTED_CLASSES["cv"].encode(),
                              b"0" * 64, 1)
        self.assertNotEqual(raw, changed)
        with self.assertRaises(ValueError):
            lava_render_corpus.parse_native(changed)

    def test_reordered_case_is_rejected(self):
        lines = fixture_lines()
        start = next(i for i, line in enumerate(lines) if line.startswith("case\tlevel-10-0\t"))
        end = next(i for i in range(start + 1, len(lines)) if lines[i].startswith("case\t"))
        renamed = [line.replace("level-10-0", "level-10-1") for line in lines[start:end]]
        with self.assertRaises(ValueError):
            lava_render_corpus.parse_native("".join(lines[:start] + renamed + lines[end:]).encode())

    def test_truncated_vertex_section_is_rejected(self):
        lines = fixture_lines()
        index = next(i for i, line in enumerate(lines) if line.startswith("vertex\tlevel-11-3\t"))
        with self.assertRaises(ValueError):
            lava_render_corpus.parse_native("".join(lines[:index] + lines[index + 1:]).encode())

    def test_nether_dimension_mutation_is_rejected(self):
        raw = (lava_render_corpus.FIXTURES / "native.tsv").read_bytes()
        marker = b"nether_case\tnether-lava-sea\t"
        end = raw.index(b"\n", raw.index(marker)) + 1
        line = raw[raw.index(marker):end]
        for replacement in (line.replace(b"\t-1\n", b"\t0\n"), line.replace(b"\t-1\n", b"\t1\n")):
            changed = raw.replace(line, replacement, 1)
            self.assertNotEqual(raw, changed)
            with self.assertRaises(ValueError):
                lava_render_corpus.parse_native(changed)

    def test_extra_output_line_is_rejected(self):
        raw = (lava_render_corpus.FIXTURES / "native.tsv").read_bytes()
        with self.assertRaises(ValueError):
            lava_render_corpus.parse_native(raw + b"#world_call\td/3\t1\n")

    def test_duplicate_header_field_is_rejected(self):
        lines = fixture_lines()
        lines[0] = lines[0].rstrip("\n") + "\tuu=" + lava_render_corpus.EXPECTED_CLASSES["uu"] + "\n"
        with self.assertRaises(ValueError):
            lava_render_corpus.parse_native("".join(lines).encode())

    def test_uppercase_vertex_word_is_rejected(self):
        raw = (lava_render_corpus.FIXTURES / "native.tsv").read_bytes()
        marker = b"vertex\tlevel-10-0\t"
        offset = raw.index(marker) + len(marker)
        changed = bytearray(raw)
        changed[offset] = ord("A")
        with self.assertRaises(ValueError):
            lava_render_corpus.parse_native(bytes(changed))

    def test_crlf_document_is_rejected(self):
        raw = (lava_render_corpus.FIXTURES / "native.tsv").read_bytes()
        with self.assertRaises(ValueError):
            lava_render_corpus.parse_native(raw.replace(b"\n", b"\r\n"))

    def test_mutated_audit_is_rejected(self):
        with tempfile.TemporaryDirectory(prefix="lava-audit-") as name:
            directory = Path(name)
            for fixture in ("native.tsv", "input.tsv", "audit.json"):
                shutil.copy2(lava_render_corpus.FIXTURES / fixture, directory / fixture)
            audit = (directory / "audit.json").read_text("utf-8")
            (directory / "audit.json").write_text(
                audit.replace('"vertices": 1242', '"vertices": 1243', 1), "utf-8")
            with mock.patch.object(lava_render_corpus, "FIXTURES", directory):
                with self.assertRaises(ValueError):
                    lava_render_corpus.fixture_check()


@unittest.skipUnless(os.environ.get("BETA_LIVE_LAVA") == "1",
                     "set BETA_LIVE_LAVA=1 to invoke the pinned original client")
class LiveLavaRenderTests(unittest.TestCase):
    def test_two_native_captures_match_committed_reference(self):
        report = lava_render_corpus.verify_live()
        self.assertEqual(report["cases"], 44)
        self.assertEqual(report["nether_cases"], 4)
        self.assertEqual(report["vertices"], lava_render_corpus.fixture_check()["vertices"])


if __name__ == "__main__":
    unittest.main()
