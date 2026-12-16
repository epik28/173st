"""Mutation and guard tests for the HUD P4d overlay audit (PRESENT-006-C01)."""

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
import hud_p4d_audit as audit  # noqa: E402

JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
HAS_JAR = JAR.is_file()
FIXTURE = audit.FIXTURE


def replace_line(text, index, value):
    lines = text.splitlines()
    lines[index] = value
    return "\n".join(lines) + "\n"


def data_rows(text, header):
    return text.splitlines()[len(header):]


class HudP4dPinnedFixtureTests(unittest.TestCase):
    def test_portal_table_is_pinned(self):
        rows = audit.parse_portal((FIXTURE / "portal.tsv").read_text(encoding="ascii"))
        self.assertEqual(len(rows), 6)
        self.assertEqual(audit.PORTAL_F_INPUTS[0], (0.0, "0"))
        self.assertEqual(rows[0], ("0", "00000000", "3e4ccccd", "c056800000000000"))
        self.assertEqual(rows[1], ("0.25", "3e800000", "3e500000", "c056800000000000"))
        self.assertEqual(rows[3], ("0.75", "3f400000", "3ee80000", "c056800000000000"))
        # f >= 1 skips the cubic transform (fcmpg/ifge).
        self.assertEqual(rows[4], ("1", "3f800000", "3f800000", "c056800000000000"))
        self.assertEqual(rows[5], ("2", "40000000", "40000000", "c056800000000000"))

    def test_damage_table_is_pinned(self):
        rows = audit.parse_damage((FIXTURE / "damage.tsv").read_text(encoding="ascii"))
        self.assertEqual(len(rows), 111)
        self.assertEqual(audit.SLEEP_TIMER_GRID, tuple(range(111)))
        self.assertEqual(rows[0], (0, "00000000", 0, "00101020"))
        self.assertEqual(rows[50], (50, "3f000000", 110, "6e101020"))
        # While sleeping the timer is capped at 100; 101..109 only happen after
        # waking, where the factor falls back through 1.0f-(t-100)/10.0f.
        self.assertEqual(rows[100], (100, "3f800000", 220, "dc101020"))
        self.assertEqual(rows[105], (105, "3f000000", 110, "6e101020"))
        self.assertEqual(rows[110], (110, "00000000", 0, "00101020"))

    def test_item_name_table_is_pinned(self):
        rows = audit.parse_item_name(
            (FIXTURE / "item_name.tsv").read_text(encoding="ascii")
        )
        self.assertEqual(len(rows), 5)
        self.assertEqual(
            rows[0],
            (0, "00000000", "00000000", 0, "-", "-", "-", "42a00000", "43690000"),
        )
        self.assertEqual(
            rows[1][3:],
            (1, "40400000", "3eaaaaab", "40000000", "42a00000", "43690000"),
        )
        self.assertEqual(
            rows[4][3:],
            (1, "41100000", "3de38e39", "40a00000", "42a00000", "43690000"),
        )

    def test_audit_manifest_is_pinned(self):
        value = audit.check_audit(FIXTURE / "audit.json")
        self.assertEqual(value["reference"]["jar_sha256"], audit.JAR_SHA256)
        self.assertEqual(value["reference"]["classes"]["uq"]["super"], "ub")
        self.assertEqual(value["reference"]["classes"]["dc"]["super"], "gs")
        self.assertEqual(
            value["reference"]["classes"]["uq"]["hash_source"],
            audit.HASH_SOURCE_HUD_OVERLAY,
        )
        self.assertEqual(
            value["reference"]["classes"]["sj"]["hash_source"],
            audit.HASH_SOURCE_PRESENT_006,
        )
        self.assertEqual(
            value["reference"]["supporting_classes"]["ak"]["role"],
            "Block class of uu.bf; ak.bm is the terrain tile index",
        )
        self.assertFalse(value["capture"]["native_execution"])
        self.assertEqual(
            value["row_counts"], {"portal": 6, "damage": 111, "item_name": 5}
        )
        self.assertEqual(value["overlays"]["portal"]["blend"], [770, 771])

    def test_expected_manifest_changes_with_a_pin(self):
        with mock.patch.object(audit, "JAR_SHA256", "0" * 64):
            difference = audit.first_difference(
                audit.expected_audit(),
                audit.load_audit(FIXTURE / "audit.json"),
                "audit",
            )
        self.assertIn("reference.jar_sha256", difference)


class HudP4dJarTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.disassembly = audit.disassemble_all(JAR) if HAS_JAR else None

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_live_jar_verify(self):
        result = audit.verify(JAR)
        self.assertEqual(result["portal_rows"], 6)
        self.assertEqual(result["damage_rows"], 111)
        self.assertEqual(result["item_name_rows"], 5)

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

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_wrong_supporting_class_hash(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "altered.jar"
            with zipfile.ZipFile(JAR) as original, zipfile.ZipFile(path, "w") as archive:
                for entry in [
                    *audit.CLASS_ENTRIES.values(),
                    *(record["entry"] for record in audit.SUPPORTING_CLASSES.values()),
                ]:
                    data = original.read(entry)
                    if entry == "ak.class":
                        data += b"\0"
                    archive.writestr(entry, data)
            with zipfile.ZipFile(path) as archive:
                with self.assertRaisesRegex(ValueError, "ak.class hash differs"):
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
    def test_rejects_missing_member_evidence(self):
        disassembly = dict(self.disassembly)
        disassembly["gs"] = disassembly["gs"].replace(
            "public int P();", "public int Q();"
        )
        with self.assertRaisesRegex(
            ValueError, "gs bytecode evidence not found for sleep_timer_getter"
        ):
            audit.verify_bytecode(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_missing_source_file_attribute(self):
        disassembly = dict(self.disassembly)
        disassembly["dc"] = disassembly["dc"].replace('Compiled from "SourceFile"', "")
        with self.assertRaisesRegex(ValueError, "dc is missing the SourceFile attribute"):
            audit.verify_bytecode(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_altered_bytecode_evidence(self):
        mutations = (
            ("uq", "float 0.8f", "float 0.7f", "portal_alpha"),
            ("uq", "      38: sipush        770", "      38: sipush        769", "portal_blend"),
            (
                "uq",
                "      82: ldc           #14                 // float 16.0f",
                "      82: ldc           #14                 // float 32.0f",
                "portal_uv",
            ),
            ("uq", "float 220.0f", "float 221.0f", "sleep_tint_window"),
            ("uq", "int 1052704", "int 1052705", "sleep_tint_window"),
            ("ub", "     103: sipush        770", "     103: sipush        769", "rect_blend"),
            ("uu", "public static final ak bf;", "public static final ak bg;", "portal_block_field"),
            ("Minecraft", "public dc h;", "public dc g;", "player_field"),
        )
        for class_name, old, new, label in mutations:
            with self.subTest(label=label):
                disassembly = dict(self.disassembly)
                disassembly[class_name] = disassembly[class_name].replace(old, new, 1)
                with self.assertRaisesRegex(
                    ValueError,
                    f"{class_name} bytecode evidence not found for {label}",
                ):
                    audit.verify_bytecode(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_reordered_instruction(self):
        disassembly = dict(self.disassembly)
        disassembly["uq"] = disassembly["uq"].replace(
            "       7: fload_1\n       8: fmul",
            "       8: fmul\n       7: fload_1",
            1,
        )
        with self.assertRaisesRegex(
            ValueError, "instruction order for portal differs at position"
        ):
            audit.verify_instruction_order(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_missing_or_extra_instruction(self):
        disassembly = dict(self.disassembly)
        disassembly["uq"] = disassembly["uq"].replace("      20: fadd\n", "", 1)
        with self.assertRaisesRegex(
            ValueError, "instruction order for portal differs at position"
        ):
            audit.verify_instruction_order(disassembly)
        disassembly = dict(self.disassembly)
        disassembly["uq"] = disassembly["uq"].replace(
            "      20: fadd\n", "      20: fadd\n      20: fadd\n", 1
        )
        with self.assertRaisesRegex(
            ValueError, "instruction order for portal differs at position"
        ):
            audit.verify_instruction_order(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_changed_constant_in_instruction_order(self):
        disassembly = dict(self.disassembly)
        disassembly["uq"] = disassembly["uq"].replace("float 0.8f", "float 0.9f", 1)
        with self.assertRaisesRegex(
            ValueError, "instruction order for portal differs at position"
        ):
            audit.verify_instruction_order(disassembly)


class HudP4dPortalMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.portal_tsv()
        self.rows = data_rows(self.text, audit.portal_header())

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join(list(audit.portal_header()) + list(rows)) + "\n"

    def test_rejects_malformed_header(self):
        mutations = (
            (0, "#HUD_P4D_PORTAL 2 " + audit.JAR_SHA256),
            (1, "#provenance native"),
            (2, "#row f f_bits alpha"),
        )
        for index, value in mutations:
            with self.subTest(index=index):
                with self.assertRaisesRegex(ValueError, "header line"):
                    audit.parse_portal(replace_line(self.text, index, value))

    def test_rejects_missing_extra_duplicate_and_reordered_rows(self):
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_portal(self.build(self.rows[:-1]))
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_portal(self.build(self.rows + [self.rows[-1]]))
        duplicated = list(self.rows)
        duplicated[1] = duplicated[0]
        with self.assertRaisesRegex(ValueError, "duplicate row"):
            audit.parse_portal(self.build(duplicated))
        reordered = list(self.rows)
        reordered[0], reordered[1] = reordered[1], reordered[0]
        with self.assertRaisesRegex(ValueError, "row 0 differs"):
            audit.parse_portal(self.build(reordered))

    def test_rejects_unknown_f(self):
        fields = self.rows[0].split("\t")
        fields[0] = "0.1"
        rows = list(self.rows)
        rows[0] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "unknown f"):
            audit.parse_portal(self.build(rows))

    def test_rejects_non_canonical_bits(self):
        mutations = (
            (1, "3E4CCCCD"),
            (1, "3e4cccc"),
            (1, "0x3e4ccccd"),
            (2, "3E4CCCCD"),
            (3, "c05680000000000"),
            (3, "C056800000000000"),
        )
        for field_index, value in mutations:
            with self.subTest(field=field_index, value=value):
                fields = self.rows[0].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[0] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, "canonical lower hex"):
                    audit.parse_portal(self.build(rows))

    def test_rejects_wrong_input_bits_and_alpha(self):
        for field_index, value, message in (
            (1, "3e800000", "f bits differ"),
            (2, "3e4cccce", "row 0 differs"),
            (3, "c056800000000001", "row 0 differs"),
        ):
            with self.subTest(field=field_index):
                fields = self.rows[0].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[0] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, message):
                    audit.parse_portal(self.build(rows))


class HudP4dDamageMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.damage_tsv()
        self.rows = data_rows(self.text, audit.damage_header())

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join(list(audit.damage_header()) + list(rows)) + "\n"

    def test_rejects_malformed_header(self):
        mutations = (
            (0, "#HUD_P4D_DAMAGE 2 " + audit.JAR_SHA256),
            (1, "#driver health"),
            (2, "#provenance native"),
            (3, "#row sleep_timer f_bits alpha"),
        )
        for index, value in mutations:
            with self.subTest(index=index):
                with self.assertRaisesRegex(ValueError, "header line"):
                    audit.parse_damage(replace_line(self.text, index, value))

    def test_rejects_missing_extra_duplicate_and_reordered_rows(self):
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_damage(self.build(self.rows[:-1]))
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_damage(self.build(self.rows + [self.rows[-1]]))
        duplicated = list(self.rows)
        duplicated[1] = duplicated[0]
        with self.assertRaisesRegex(ValueError, "duplicate row"):
            audit.parse_damage(self.build(duplicated))
        reordered = list(self.rows)
        reordered[0], reordered[1] = reordered[1], reordered[0]
        with self.assertRaisesRegex(ValueError, "row 0 differs"):
            audit.parse_damage(self.build(reordered))

    def test_rejects_non_canonical_values(self):
        mutations = (
            (0, "01", "non-canonical integer"),
            (0, "+1", "non-canonical integer"),
            (0, "-0", "non-canonical integer"),
            (1, "3F000000", "8 lowercase hex"),
            (2, "0110", "non-canonical integer"),
            (3, "6E101020", "8 lowercase hex"),
        )
        for field_index, value, message in mutations:
            with self.subTest(field=field_index, value=value):
                fields = self.rows[50].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[50] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, message):
                    audit.parse_damage(self.build(rows))

    def test_rejects_mutated_alpha_or_color(self):
        for field_index, value in ((1, "3f000001"), (2, "109"), (3, "6e101021")):
            with self.subTest(field=field_index):
                fields = self.rows[50].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[50] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, "row 50 differs"):
                    audit.parse_damage(self.build(rows))


class HudP4dItemNameMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.item_name_tsv()
        self.rows = data_rows(self.text, audit.item_name_header())

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join(list(audit.item_name_header()) + list(rows)) + "\n"

    def test_rejects_malformed_header(self):
        mutations = (
            (0, "#HUD_P4D_ITEM_NAME 2 " + audit.JAR_SHA256),
            (1, "#geometry native"),
            (2, "#provenance native"),
            (3, "#row time anim_bits"),
        )
        for index, value in mutations:
            with self.subTest(index=index):
                with self.assertRaisesRegex(ValueError, "header line"):
                    audit.parse_item_name(replace_line(self.text, index, value))

    def test_rejects_missing_extra_duplicate_and_reordered_rows(self):
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_item_name(self.build(self.rows[:-1]))
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_item_name(self.build(self.rows + [self.rows[-1]]))
        duplicated = list(self.rows)
        duplicated[2] = duplicated[1]
        with self.assertRaisesRegex(ValueError, "duplicate row"):
            audit.parse_item_name(self.build(duplicated))
        reordered = list(self.rows)
        reordered[1], reordered[2] = reordered[2], reordered[1]
        with self.assertRaisesRegex(ValueError, "row 1 differs"):
            audit.parse_item_name(self.build(reordered))

    def test_rejects_non_canonical_bits_and_ints(self):
        mutations = (
            (0, "01", "non-canonical integer"),
            (1, "0000000", "8 lowercase hex"),
            (2, "4120000A", "8 lowercase hex"),
            (7, "42a0000", "8 lowercase hex"),
            (8, "4369000G", "8 lowercase hex"),
        )
        for field_index, value, message in mutations:
            with self.subTest(field=field_index):
                fields = self.rows[1].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[1] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, message):
                    audit.parse_item_name(self.build(rows))

    def test_rejects_bad_pushed_flag_and_inconsistent_scale(self):
        fields = self.rows[1].split("\t")
        fields[3] = "2"
        rows = list(self.rows)
        rows[1] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "pushed is not 0/1"):
            audit.parse_item_name(self.build(rows))
        fields = self.rows[1].split("\t")
        fields[3] = "0"
        rows = list(self.rows)
        rows[1] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "scale while pushed=0"):
            audit.parse_item_name(self.build(rows))
        fields = self.rows[0].split("\t")
        fields[4] = "3f800000"
        rows = list(self.rows)
        rows[0] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "scale while pushed=0"):
            audit.parse_item_name(self.build(rows))

    def test_rejects_mutated_scale(self):
        for field_index, value in ((4, "40400001"), (5, "3eaaaaac"), (6, "40000001")):
            with self.subTest(field=field_index):
                fields = self.rows[1].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[1] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, "row 1 differs"):
                    audit.parse_item_name(self.build(rows))


class HudP4dAuditManifestMutationTests(unittest.TestCase):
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
        with self.assertRaisesRegex(ValueError, "unsupported HUD P4d audit fixture schema"):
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
            ("missing key", lambda v: v.pop("capture"), "keys differ"),
            (
                "class hash",
                lambda v: v["reference"]["classes"]["sj"].__setitem__("sha256", "0" * 64),
                "sha256",
            ),
            (
                "hash source",
                lambda v: v["reference"]["classes"]["bb"].__setitem__("hash_source", "guess"),
                "hash_source",
            ),
            (
                "class super",
                lambda v: v["reference"]["classes"]["dc"].__setitem__("super", "gj"),
                "super",
            ),
            (
                "supporting role",
                lambda v: v["reference"]["supporting_classes"]["ak"].__setitem__("role", "x"),
                "role",
            ),
            (
                "blend",
                lambda v: v["overlays"]["portal"].__setitem__("blend", [1, 771]),
                "blend",
            ),
            (
                "uv",
                lambda v: v["overlays"]["portal"].__setitem__("uv", "0,0,1,1"),
                "uv",
            ),
            (
                "driver",
                lambda v: v["overlays"]["sleep_tint"].__setitem__("driver", "health"),
                "driver",
            ),
            (
                "scale",
                lambda v: v["overlays"]["item_name"].__setitem__("scale", "1"),
                "scale",
            ),
            (
                "native execution",
                lambda v: v["capture"].__setitem__("native_execution", True),
                "native_execution",
            ),
            (
                "evidence",
                lambda v: v["bytecode_evidence"]["uq"].__setitem__("portal_alpha", "changed"),
                "portal_alpha",
            ),
            (
                "instruction order",
                lambda v: v["instruction_order"].__setitem__("portal", "0: nop"),
                "portal",
            ),
            (
                "row counts",
                lambda v: v["row_counts"].__setitem__("damage", 110),
                "damage",
            ),
            (
                "scenarios",
                lambda v: v["scenarios"].append("extra"),
                "length",
            ),
        )
        for name, mutate, message in mutations:
            with self.subTest(name=name):
                value = json.loads(json.dumps(self.value))
                mutate(value)
                with self.assertRaisesRegex(ValueError, message):
                    self.check(value)


class HudP4dVerifyIntegrationTests(unittest.TestCase):
    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_verify_rejects_mutated_fixture_directory(self):
        mutations = (
            ("portal.tsv", 4, "0\t00000000\t3e4ccccc\tc056800000000000"),
            ("damage.tsv", 5, "1\t3c23d70a\t2\t02101021"),
            (
                "item_name.tsv",
                6,
                "10\t00000000\t41200000\t1\t40400000\t3eaaaaab\t40000000\t42a00000\t43690001",
            ),
        )
        for filename, index, value in mutations:
            with self.subTest(filename=filename):
                with tempfile.TemporaryDirectory() as directory:
                    target = Path(directory) / "hud_p4d"
                    shutil.copytree(FIXTURE, target)
                    text = (target / filename).read_text(encoding="ascii")
                    (target / filename).write_text(
                        replace_line(text, index, value), encoding="ascii"
                    )
                    with self.assertRaises(ValueError):
                        audit.verify(JAR, target)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_verify_rejects_mutated_audit(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "hud_p4d"
            shutil.copytree(FIXTURE, target)
            value = json.loads((target / "audit.json").read_text(encoding="utf-8"))
            value["capture"]["native_execution"] = True
            (target / "audit.json").write_text(json.dumps(value), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "native_execution"):
                audit.verify(JAR, target)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_verify_rejects_mutated_provenance(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "hud_p4d"
            shutil.copytree(FIXTURE, target)
            text = (target / "provenance.md").read_text(encoding="utf-8")
            (target / "provenance.md").write_text(
                text.replace(audit.JAR_SHA256, "0" * 64), encoding="utf-8"
            )
            with self.assertRaisesRegex(ValueError, "does not pin the client JAR"):
                audit.verify(JAR, target)


if __name__ == "__main__":
    unittest.main()
