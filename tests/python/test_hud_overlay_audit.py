"""Mutation and guard tests for the HUD overlay audit (PRESENT-004-C01)."""

import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
import zipfile
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/oracle"))
import hud_overlay_audit as audit  # noqa: E402

JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
HAS_JAR = JAR.is_file()
FIXTURE = audit.FIXTURE


def replace_line(text, index, value):
    lines = text.splitlines()
    lines[index] = value
    return "\n".join(lines) + "\n"


def data_lines(text):
    header = len(audit.layout_header())
    return text.splitlines()[header:]


class HudOverlayPinnedFixtureTests(unittest.TestCase):
    def test_layout_table_is_pinned(self):
        rows = audit.parse_layout((FIXTURE / "layout.tsv").read_text(encoding="ascii"))
        self.assertEqual(len(rows), 48)
        self.assertEqual(audit.LAYOUT_ROW_COUNT, 48)
        self.assertEqual(rows[(320, 240, "pumpkin_blur", 0)], (1, 0, 240, 0, 1, 0, 240))
        self.assertEqual(rows[(854, 480, "vignette", 1)], (2, 427, 240, 1, 1, 854, 480))
        # 1281x721 stays at scale 3 and the quad is clipped: 427*3=1281,
        # 241*3=723 > 721.
        self.assertEqual(rows[(1281, 721, "vignette", 1)], (3, 427, 241, 1, 1, 1281, 723))
        self.assertEqual(rows[(1920, 1080, "pumpkin_blur", 3)], (4, 0, 0, 0, 0, 0, 0))
        # 2560x1440 reaches scale 6 and 427*6=2562 > 2560.
        self.assertEqual(rows[(2560, 1440, "vignette", 2)], (6, 427, 0, 1, 0, 2562, 0))

    def test_vignette_ramp_is_pinned(self):
        rows = audit.parse_vignette((FIXTURE / "vignette.tsv").read_text(encoding="ascii"))
        self.assertEqual(len(rows), 21)
        self.assertEqual(audit.VIGNETTE_TICKS, 21)
        self.assertEqual(rows[0], ("00000000", "00000000"))
        self.assertEqual(rows[1], ("00000000", "3c23d70a"))
        self.assertEqual(rows[9], ("3f000000", "3da6e06e"))
        self.assertEqual(rows[13], ("3f800000", "3dbe6927"))
        self.assertEqual(rows[20], ("3e800000", "3dedfff2"))

    def test_audit_manifest_is_pinned(self):
        value = audit.check_audit(FIXTURE / "audit.json")
        self.assertEqual(value["reference"]["jar_sha256"], audit.JAR_SHA256)
        self.assertEqual(value["reference"]["classes"]["uq"]["super"], "ub")
        self.assertEqual(value["row_counts"], {"layout": 48, "vignette": 21})
        self.assertEqual(value["call_site"]["method"], "b")
        self.assertEqual(value["overlays"]["vignette"]["blend"], [0, 769])
        self.assertEqual(value["overlays"]["pumpkin_blur"]["blend"], [770, 771])

    def test_expected_manifest_changes_with_a_pin(self):
        with mock.patch.object(audit, "JAR_SHA256", "0" * 64):
            difference = audit.first_difference(
                audit.expected_audit(), audit.load_audit(FIXTURE / "audit.json"), "audit"
            )
        self.assertIn("reference.jar_sha256", difference)


class HudOverlayJarTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.disassembly = audit.disassemble_all(JAR) if HAS_JAR else None

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_live_jar_verify(self):
        result = audit.verify(JAR)
        self.assertEqual(result["layout_rows"], 48)
        self.assertEqual(result["vignette_rows"], 21)

    def test_rejects_wrong_jar_hash_or_size(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "wrong.jar"
            path.write_bytes(b"not the pinned Beta client")
            with self.assertRaisesRegex(ValueError, "JAR hash/size"):
                audit.verify_jar(path)
            path.write_bytes(b"\0" * audit.JAR_SIZE)
            with self.assertRaisesRegex(ValueError, "JAR hash/size"):
                audit.verify_jar(path)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_wrong_class_hash(self):
        with zipfile.ZipFile(JAR) as original:
            uq = original.read("uq.class")
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "altered.jar"
            with zipfile.ZipFile(path, "w") as archive:
                archive.writestr("uq.class", uq + b"\0")
            with zipfile.ZipFile(path) as archive:
                with self.assertRaisesRegex(ValueError, "uq.class hash differs"):
                    audit.verify_archive(archive)

    def test_rejects_missing_class(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "empty.jar"
            with zipfile.ZipFile(path, "w") as archive:
                archive.writestr("readme.txt", b"not a class")
            with zipfile.ZipFile(path) as archive:
                with self.assertRaisesRegex(ValueError, "missing uq.class"):
                    audit.verify_archive(archive)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_altered_or_missing_resource(self):
        with zipfile.ZipFile(JAR) as original:
            vignette = original.read("misc/vignette.png")
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "resources.jar"
            altered = bytearray(vignette)
            altered[-1] ^= 0xFF
            with zipfile.ZipFile(path, "w") as archive:
                archive.writestr("misc/vignette.png", bytes(altered))
            with zipfile.ZipFile(path) as archive:
                record = audit.resource_record(archive, "misc/vignette.png")
                with self.assertRaisesRegex(ValueError, "misc/vignette.png sha256 differs"):
                    audit.check_resource_pin("misc/vignette.png", record)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "missing.jar"
            with zipfile.ZipFile(path, "w") as archive:
                archive.writestr("readme.txt", b"nothing")
            with zipfile.ZipFile(path) as archive:
                with self.assertRaisesRegex(ValueError, "missing misc/vignette.png"):
                    audit.resource_record(archive, "misc/vignette.png")

    def test_rejects_altered_resource_record_fields(self):
        pin = dict(audit.RESOURCE_PINS["misc/pumpkinblur.png"])
        mutations = (
            ("sha256", "0" * 64, "sha256 differs"),
            ("bytes", pin["bytes"] + 1, "bytes differs"),
            ("width", 128, "width differs"),
            ("height", 128, "height differs"),
            ("bit_depth", 16, "bit_depth differs"),
            ("color_type", 2, "color_type differs"),
            ("compress_type", 0, "compress_type differs"),
            ("compress_size", pin["compress_size"] - 1, "compress_size differs"),
            ("crc32", "00000000", "crc32 differs"),
        )
        for field, value, message in mutations:
            with self.subTest(field=field):
                record = dict(pin)
                record[field] = value
                with self.assertRaisesRegex(ValueError, message):
                    audit.check_resource_pin("misc/pumpkinblur.png", record)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_missing_member_evidence(self):
        disassembly = dict(self.disassembly)
        disassembly["kv"] = disassembly["kv"].replace(
            "public boolean A;", "public boolean Q;"
        )
        with self.assertRaisesRegex(ValueError, "kv bytecode evidence not found for hide_gui_field"):
            audit.verify_bytecode(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_missing_source_file_attribute(self):
        disassembly = dict(self.disassembly)
        disassembly["iz"] = disassembly["iz"].replace('Compiled from "SourceFile"', "")
        with self.assertRaisesRegex(ValueError, "iz is missing the SourceFile attribute"):
            audit.verify_bytecode(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_altered_bytecode_evidence(self):
        mutations = (
            ("uq", "0.01d", "0.02d", "vignette_arithmetic"),
            ("uq", "public class uq extends ub {", "public class uq extends ux {", "class_header"),
            ("qq", "sipush        320", "sipush        321", "scale_loop"),
            ("px", "506: invokevirtual #376", "507: invokevirtual #376", "hud_call_site"),
        )
        for class_name, old, new, label in mutations:
            with self.subTest(label=label):
                disassembly = dict(self.disassembly)
                disassembly[class_name] = disassembly[class_name].replace(old, new, 1)
                with self.assertRaisesRegex(
                    ValueError, f"{class_name} bytecode evidence not found for {label}"
                ):
                    audit.verify_bytecode(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_broken_draw_order(self):
        disassembly = dict(self.disassembly)
        disassembly["uq"] = disassembly["uq"].replace(
            audit.DRAW_ORDER_ANCHORS["chat"], "    1794: nop", 1
        )
        with self.assertRaisesRegex(ValueError, "draw order anchor not found for chat"):
            audit.verify_bytecode(disassembly)


class HudOverlayLayoutMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.layout_tsv()
        self.rows = data_lines(self.text)

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join(list(audit.layout_header()) + list(rows)) + "\n"

    def test_rejects_malformed_header(self):
        mutations = (
            (0, "#HUD_OVERLAY_LAYOUT 2 " + audit.JAR_SHA256, "header line 1 differs"),
            (1, "#qq_scale: c=1", "header line 2 differs"),
            (2, "#row viewport_w viewport_h scale overlay corner lx ly u v px", "header line 3 differs"),
        )
        for index, value, message in mutations:
            with self.subTest(index=index):
                with self.assertRaisesRegex(ValueError, message):
                    audit.parse_layout(replace_line(self.text, index, value))

    def test_rejects_missing_extra_and_duplicate_rows(self):
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_layout(self.build(self.rows[:-1]))
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_layout(self.build(self.rows + [self.rows[-1]]))
        duplicated = list(self.rows)
        duplicated[1] = duplicated[0]
        with self.assertRaisesRegex(ValueError, "duplicate row"):
            audit.parse_layout(self.build(duplicated))

    def test_rejects_wrong_scale_logical_size_and_uv(self):
        mutations = (
            (0, 2, "2", r"row \(320, 240, 'pumpkin_blur', 0\) differs"),
            (0, 5, "1", r"row \(320, 240, 'pumpkin_blur', 0\) differs"),
            (0, 8, "0", r"row \(320, 240, 'pumpkin_blur', 0\) differs"),
            (0, 10, "1", r"row \(320, 240, 'pumpkin_blur', 0\) differs"),
        )
        for row_index, field_index, value, message in mutations:
            with self.subTest(field=field_index):
                fields = self.rows[row_index].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[row_index] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, message):
                    audit.parse_layout(self.build(rows))

    def test_rejects_wrong_corner_order(self):
        rows = list(self.rows)
        first = rows[0].split("\t")
        second = rows[1].split("\t")
        first[4], second[4] = second[4], first[4]
        rows[0] = "\t".join(first)
        rows[1] = "\t".join(second)
        with self.assertRaisesRegex(ValueError, "row .* differs"):
            audit.parse_layout(self.build(rows))

    def test_rejects_non_canonical_integers(self):
        for field_index, value in ((2, "01"), (5, "+0"), (6, "-0"), (7, "1 ")):
            with self.subTest(value=value):
                fields = self.rows[0].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[0] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, "non-canonical integer"):
                    audit.parse_layout(self.build(rows))

    def test_rejects_unknown_overlay(self):
        fields = self.rows[0].split("\t")
        fields[3] = "portal"
        rows = list(self.rows)
        rows[0] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "unknown overlay"):
            audit.parse_layout(self.build(rows))


class HudOverlayVignetteMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.vignette_tsv()
        self.rows = self.text.splitlines()[len(audit.vignette_header()):]

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join(list(audit.vignette_header()) + list(rows)) + "\n"

    def test_rejects_malformed_header(self):
        mutations = (
            (0, "#HUD_VIGNETTE 2 " + audit.JAR_SHA256, "header line 1 differs"),
            (1, "#provenance native", "header line 2 differs"),
            (2, "#  f2d", "header line 3 differs"),
            (3, "#row tick brightness c", "header line 4 differs"),
        )
        for index, value, message in mutations:
            with self.subTest(index=index):
                with self.assertRaisesRegex(ValueError, message):
                    audit.parse_vignette(replace_line(self.text, index, value))

    def test_rejects_mutated_raw_bits(self):
        mutations = ((1, 1, "tick 1 differs"), (1, 2, "tick 1 differs"), (20, 2, "tick 20 differs"))
        for row_index, field_index, message in mutations:
            with self.subTest(row=row_index, field=field_index):
                fields = self.rows[row_index].split("\t")
                bits = fields[field_index]
                fields[field_index] = bits[:-1] + ("0" if bits[-1] != "0" else "1")
                rows = list(self.rows)
                rows[row_index] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, message):
                    audit.parse_vignette(self.build(rows))

    def test_rejects_uppercase_or_short_hex(self):
        for value in ("3C23D70A", "3c23d70", "0x3c23d70a"):
            with self.subTest(value=value):
                fields = self.rows[1].split("\t")
                fields[2] = value
                rows = list(self.rows)
                rows[1] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, "8 lowercase hex digits"):
                    audit.parse_vignette(self.build(rows))

    def test_rejects_duplicate_missing_and_non_canonical_ticks(self):
        rows = list(self.rows)
        rows[2] = "\t".join(["1"] + rows[1].split("\t")[1:])
        with self.assertRaisesRegex(ValueError, "duplicate tick 1"):
            audit.parse_vignette(self.build(rows))
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_vignette(self.build(self.rows[:-1]))
        fields = self.rows[3].split("\t")
        fields[0] = "03"
        rows = list(self.rows)
        rows[3] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "non-canonical integer"):
            audit.parse_vignette(self.build(rows))


class HudOverlayAuditManifestMutationTests(unittest.TestCase):
    def setUp(self):
        self.value = json.loads((FIXTURE / "audit.json").read_text(encoding="utf-8"))

    def check(self, value):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "audit.json"
            path.write_text(json.dumps(value), encoding="utf-8")
            return audit.check_audit(path)

    def test_rejects_schema_mismatch(self):
        value = json.loads(json.dumps(self.value))
        value["schema_version"] = 2
        with self.assertRaisesRegex(ValueError, "unsupported HUD overlay audit fixture schema"):
            self.check(value)

    def test_rejects_invalid_json(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "audit.json"
            path.write_text('{"schema_version":', encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "cannot read valid audit fixture"):
                audit.load_audit(path)

    def test_rejects_mutated_manifest_entries(self):
        mutations = (
            ("extra key", lambda v: v.__setitem__("extra", 1), "keys differ"),
            ("missing key", lambda v: v.pop("resources"), "keys differ"),
            ("class hash", lambda v: v["reference"]["classes"]["uq"].__setitem__("sha256", "0" * 64), "sha256"),
            ("class super", lambda v: v["reference"]["classes"]["uq"].__setitem__("super", "ux"), "super"),
            ("resource hash", lambda v: v["resources"]["misc/vignette.png"].__setitem__("sha256", "0" * 64), "sha256"),
            ("resource crc", lambda v: v["resources"]["misc/pumpkinblur.png"].__setitem__("crc32", "00000000"), "crc32"),
            ("blend", lambda v: v["overlays"]["vignette"].__setitem__("blend", [770, 771]), "blend"),
            ("gate", lambda v: v["overlays"]["pumpkin_blur"].__setitem__("gate", "true"), "gate"),
            ("call site", lambda v: v["call_site"].__setitem__("method", "a"), "method"),
            ("corner", lambda v: v["overlays"]["vignette"]["quad_corners"][0].__setitem__("u", 1), "u"),
            ("evidence", lambda v: v["bytecode_evidence"]["uq"].__setitem__("vignette_arithmetic", "changed"), "vignette_arithmetic"),
            ("draw order", lambda v: v["draw_order"][0].__setitem__("start", 70), "start"),
            ("row counts", lambda v: v["row_counts"].__setitem__("layout", 47), "layout"),
            ("scenarios", lambda v: v["scenarios"].append("extra"), "length"),
            ("depth flag type", lambda v: v["overlays"]["vignette"].__setitem__("depth_test", 0), "type"),
        )
        for name, mutate, message in mutations:
            with self.subTest(name=name):
                value = json.loads(json.dumps(self.value))
                mutate(value)
                with self.assertRaisesRegex(ValueError, message):
                    self.check(value)


class HudOverlayVerifyIntegrationTests(unittest.TestCase):
    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_verify_rejects_mutated_fixture_directory(self):
        mutations = (
            ("layout.tsv", 3, "#row viewport_w viewport_h scale overlay corner lx ly u v px"),
            ("vignette.tsv", 4, "0\t00000000\t00000001"),
        )
        for filename, index, value in mutations:
            with self.subTest(filename=filename):
                with tempfile.TemporaryDirectory() as directory:
                    target = Path(directory) / "hud_overlay"
                    shutil.copytree(FIXTURE, target)
                    text = (target / filename).read_text(encoding="ascii")
                    (target / filename).write_text(
                        replace_line(text, index, value), encoding="ascii"
                    )
                    with self.assertRaises(ValueError):
                        audit.verify(JAR, target)


if __name__ == "__main__":
    unittest.main()
