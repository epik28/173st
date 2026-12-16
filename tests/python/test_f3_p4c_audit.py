"""Mutation and guard tests for the F3 P4c debug-overlay audit (PRESENT-008-C01)."""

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
import f3_p4c_audit as audit  # noqa: E402

JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
HAS_JAR = JAR.is_file()
FIXTURE = audit.FIXTURE


def replace_line(text, index, value):
    lines = text.splitlines()
    lines[index] = value
    return "\n".join(lines) + "\n"


def data_rows(text, header):
    return text.splitlines()[len(header):]


class F3P4cPinnedFixtureTests(unittest.TestCase):
    def test_lines_table_is_pinned(self):
        rows = audit.parse_lines((FIXTURE / "lines.tsv").read_text(encoding="ascii"))
        self.assertEqual(len(rows), 11)
        self.assertEqual(rows[0], (0, "left", 2, "2", 16777215, 1,
                                   "Minecraft Beta 1.7.3 ({K})"))
        self.assertEqual(rows[5][1:6], ("right", 2, "right:2", 14737632, 1))
        self.assertEqual(
            rows[5][6],
            "Used memory:{used_pct}% ({used_mb}MB) of{max_mb}MB",
        )
        self.assertEqual(rows[10], (10, "left", 88, "2", 14737632, 1, "f:{facing}"))
        self.assertEqual(
            [row[2] for row in rows], [2, 12, 22, 32, 42, 2, 12, 64, 72, 80, 88]
        )

    def test_values_table_is_pinned(self):
        rows = audit.parse_values((FIXTURE / "values.tsv").read_text(encoding="ascii"))
        self.assertEqual(len(rows), 14)
        self.assertEqual(rows[0], ("K", "Minecraft", "K", "String"))
        self.assertEqual(rows[5][0], "used_pct")
        self.assertEqual(rows[5][2], "(totalMemory()-freeMemory())*100L/maxMemory()")
        self.assertEqual(rows[13], ("facing", "sn",
                                    "in.b((double)(aS*4.0F/360.0F)+0.5D)&3", "int"))

    def test_facing_table_is_pinned(self):
        rows = audit.parse_facing((FIXTURE / "facing.tsv").read_text(encoding="ascii"))
        table = dict(rows)
        self.assertEqual(table["42b40000"], 1)  # 90 -> 1
        self.assertEqual(table["43340000"], 2)  # 180 -> 2
        self.assertEqual(table["43960000"], 3)  # 270 -> 3
        self.assertEqual(table["c2b40000"], 3)  # -90 -> -1 & 3
        self.assertEqual(table["7fc00000"], 0)  # NaN -> 0
        self.assertEqual(table["7f800000"], 3)  # +Inf saturates
        self.assertEqual(table["ff800000"], 3)  # -Inf wraps after i-1
        self.assertEqual(table["42b3ffff"], 1)
        self.assertEqual(table["42b40001"], 1)

    def test_audit_manifest_is_pinned(self):
        value = audit.check_audit(FIXTURE / "audit.json")
        self.assertEqual(value["reference"]["jar_sha256"], audit.JAR_SHA256)
        self.assertEqual(value["reference"]["classes"]["uq"]["super"], "ub")
        self.assertEqual(
            value["debug_screen"]["window"], [1135, 1648]
        )
        self.assertEqual(value["debug_screen"]["lines"], 11)
        self.assertEqual(value["debug_screen"]["colors"], {
            "white": 16777215, "grey": 14737632})
        self.assertFalse(value["capture"]["native_execution"])
        self.assertEqual(
            value["row_counts"],
            {"lines": 11, "values": 14, "facing": 18, "formats": 40, "font": 256},
        )
        self.assertIn("biome", value["debug_screen"]["absent_values"][0])

    def test_expected_manifest_changes_with_a_pin(self):
        with mock.patch.object(audit, "JAR_SHA256", "0" * 64):
            difference = audit.first_difference(
                audit.expected_audit(),
                audit.load_audit(FIXTURE / "audit.json"),
                "audit",
            )
        self.assertIn("reference.jar_sha256", difference)


class F3P4cJarTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.disassembly = audit.disassemble_all(JAR) if HAS_JAR else None

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_live_jar_verify(self):
        result = audit.verify(JAR)
        self.assertEqual(result["lines"], 11)
        self.assertEqual(result["facing"], 18)
        self.assertEqual(result["formats"], 40)
        self.assertEqual(result["font"], 256)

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
    def test_rejects_wrong_resource_hash(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "altered.jar"
            with zipfile.ZipFile(JAR) as original, zipfile.ZipFile(path, "w") as archive:
                for entry in [*audit.CLASS_ENTRIES.values(), *audit.RESOURCES]:
                    data = original.read(entry)
                    if entry == "font.txt":
                        data += b" "
                    archive.writestr(entry, data)
            with zipfile.ZipFile(path) as archive:
                with self.assertRaisesRegex(ValueError, "font.txt hash/size differs"):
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
    def test_rejects_missing_or_altered_bytecode_evidence(self):
        mutations = (
            ("uq", "Field kv.B:Z", "Field kv.C:Z", "debug_gate"),
            ("uq", "float 4.0f", "float 5.0f", "facing"),
            ("uq", "    1466: bipush        12", "    1466: bipush        13", "memory_alloc"),
            ("Minecraft", "public static long H;", "public static int H;", "offset_field"),
            ("kv", "  public boolean B;", "  public boolean C;", "debug_field"),
            ("sn", "  public double aM;", "  public double aP;", "pos_x"),
            (
                "in",
                "       6: dcmpg\n       7: ifge          16",
                "       6: dcmpg\n       7: ifge          17",
                "floor_double",
            ),
        )
        for class_name, old, new, label in mutations:
            with self.subTest(label=label):
                disassembly = dict(self.disassembly)
                self.assertIn(old, disassembly[class_name])
                disassembly[class_name] = disassembly[class_name].replace(old, new, 1)
                with self.assertRaisesRegex(
                    ValueError,
                    f"{class_name} bytecode evidence not found for {label}",
                ):
                    audit.verify_bytecode(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_missing_source_file_attribute(self):
        disassembly = dict(self.disassembly)
        disassembly["kv"] = disassembly["kv"].replace('Compiled from "SourceFile"', "")
        with self.assertRaisesRegex(ValueError, "kv is missing the SourceFile attribute"):
            audit.verify_bytecode(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_reordered_and_missing_instructions(self):
        disassembly = dict(self.disassembly)
        disassembly["uq"] = disassembly["uq"].replace(
            "    1615: ldc           #11                 // float 4.0f\n"
            "    1617: fmul",
            "    1617: fmul\n"
            "    1615: ldc           #11                 // float 4.0f",
            1,
        )
        with self.assertRaisesRegex(
            ValueError, "instruction order for debug differs at position"
        ):
            audit.verify_instruction_order(disassembly)
        disassembly = dict(self.disassembly)
        disassembly["uq"] = disassembly["uq"].replace(
            "    1618: ldc           #22                 // float 360.0f\n", "", 1
        )
        with self.assertRaisesRegex(
            ValueError, "instruction order for debug differs at position"
        ):
            audit.verify_instruction_order(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_changed_y_position_in_instruction_order(self):
        disassembly = dict(self.disassembly)
        disassembly["uq"] = disassembly["uq"].replace(
            "    1215: bipush        12", "    1215: bipush        13", 1
        )
        with self.assertRaisesRegex(
            ValueError, "instruction order for debug differs at position"
        ):
            audit.verify_instruction_order(disassembly)


class F3P4cLinesMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.lines_tsv()
        self.rows = data_rows(self.text, audit.LINES_HEADER)

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join(list(audit.LINES_HEADER) + list(rows)) + "\n"

    def test_rejects_malformed_header(self):
        for index, value in (
            (0, "#F3_P4C_LINES 2 " + audit.JAR_SHA256),
            (1, "#column native"),
            (2, "#row order y x"),
        ):
            with self.subTest(index=index):
                with self.assertRaisesRegex(ValueError, "header line"):
                    audit.parse_lines(replace_line(self.text, index, value))

    def test_rejects_missing_extra_duplicate_and_reordered_rows(self):
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_lines(self.build(self.rows[:-1]))
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_lines(self.build(self.rows + [self.rows[-1]]))
        duplicated = list(self.rows)
        duplicated[1] = duplicated[0]
        with self.assertRaisesRegex(ValueError, "duplicate row"):
            audit.parse_lines(self.build(duplicated))
        reordered = list(self.rows)
        reordered[0], reordered[1] = reordered[1], reordered[0]
        with self.assertRaisesRegex(ValueError, "row 0 differs"):
            audit.parse_lines(self.build(reordered))

    def test_rejects_unknown_fields(self):
        mutations = (
            (1, "middle", "unknown column"),
            (3, "left:2", "unknown x"),
            (5, "2", "shadow is not 0/1"),
            (6, "Minecraft Beta 1.7.3 ({unknown})", "unknown placeholder"),
        )
        for field_index, value, message in mutations:
            with self.subTest(field=field_index):
                fields = self.rows[0].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[0] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, message):
                    audit.parse_lines(self.build(rows))

    def test_rejects_column_x_disagreement(self):
        fields = self.rows[0].split("\t")
        fields[1] = "right"
        rows = list(self.rows)
        rows[0] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "column and x disagree"):
            audit.parse_lines(self.build(rows))

    def test_rejects_mutated_position_and_color(self):
        for field_index, value in ((2, "3"), (4, "16777216"), (6, "x:{pos_x}")):
            with self.subTest(field=field_index):
                fields = self.rows[0].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[0] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, "row 0 differs"):
                    audit.parse_lines(self.build(rows))


class F3P4cValuesMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.values_tsv()
        self.rows = data_rows(self.text, audit.VALUES_HEADER)

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join(list(audit.VALUES_HEADER) + list(rows)) + "\n"

    def test_rejects_malformed_header(self):
        with self.assertRaisesRegex(ValueError, "header line"):
            audit.parse_values(
                replace_line(self.text, 0, "#F3_P4C_VALUES 2 " + audit.JAR_SHA256)
            )

    def test_rejects_missing_extra_duplicate_and_reordered_rows(self):
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_values(self.build(self.rows[:-1]))
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_values(self.build(self.rows + [self.rows[-1]]))
        duplicated = list(self.rows)
        duplicated[1] = duplicated[0]
        with self.assertRaisesRegex(ValueError, "duplicate row"):
            audit.parse_values(self.build(duplicated))
        reordered = list(self.rows)
        reordered[0], reordered[1] = reordered[1], reordered[0]
        with self.assertRaisesRegex(ValueError, "row 0 differs"):
            audit.parse_values(self.build(reordered))

    def test_rejects_mutated_expression_or_type(self):
        for field_index, value in ((2, "K.length()"), (3, "int")):
            with self.subTest(field=field_index):
                fields = self.rows[0].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[0] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, "row 0 differs"):
                    audit.parse_values(self.build(rows))


class F3P4cFacingMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.facing_tsv()
        self.rows = data_rows(self.text, audit.FACING_HEADER)

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join(list(audit.FACING_HEADER) + list(rows)) + "\n"

    def test_rejects_malformed_header(self):
        for index, value in (
            (0, "#F3_P4C_FACING 2 " + audit.JAR_SHA256),
            (1, "#formula facing=yaw"),
            (2, "#row yaw facing"),
        ):
            with self.subTest(index=index):
                with self.assertRaisesRegex(ValueError, "header line"):
                    audit.parse_facing(replace_line(self.text, index, value))

    def test_rejects_non_canonical_and_unknown_yaw(self):
        for value in ("42B40000", "42b4000", "0x42b40000", "42b4000g"):
            with self.subTest(value=value):
                fields = self.rows[4].split("\t")
                fields[0] = value
                rows = list(self.rows)
                rows[4] = "\t".join(fields)
                with self.assertRaisesRegex(
                    ValueError, "yaw_bits is not 8 lowercase hex digits"
                ):
                    audit.parse_facing(self.build(rows))

    def test_rejects_mutated_facing(self):
        for index in (0, 4, 9, 15, 17):
            with self.subTest(index=index):
                fields = self.rows[index].split("\t")
                fields[1] = str((int(fields[1]) + 1) & 3)
                rows = list(self.rows)
                rows[index] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, f"row {index} differs"):
                    audit.parse_facing(self.build(rows))

    def test_rejects_missing_extra_duplicate_and_reordered_rows(self):
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_facing(self.build(self.rows[:-1]))
        duplicated = list(self.rows)
        duplicated[1] = duplicated[0]
        with self.assertRaisesRegex(ValueError, "duplicate row"):
            audit.parse_facing(self.build(duplicated))
        reordered = list(self.rows)
        reordered[0], reordered[1] = reordered[1], reordered[0]
        with self.assertRaisesRegex(ValueError, "row 0 differs"):
            audit.parse_facing(self.build(reordered))


class F3P4cFormatsMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.formats_tsv()
        self.rows = data_rows(self.text, audit.FORMATS_HEADER)

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join(list(audit.FORMATS_HEADER) + list(rows)) + "\n"

    def test_rejects_malformed_header(self):
        with self.assertRaisesRegex(ValueError, "header line"):
            audit.parse_formats(
                replace_line(self.text, 0, "#F3_P4C_FORMATS 2 " + audit.JAR_SHA256)
            )

    def test_rejects_unknown_kind_and_non_canonical_bits(self):
        for field_index, value, message in (
            (0, "u64", "unknown kind"),
            (1, "3FF0000000000000", "canonical lower hex"),
            (1, "3ff000000000000", "canonical lower hex"),
            (2, "", "empty text"),
        ):
            with self.subTest(field=field_index, value=value):
                fields = self.rows[2].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[2] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, message):
                    audit.parse_formats(self.build(rows))

    def test_rejects_missing_extra_duplicate_and_reordered_rows(self):
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_formats(self.build(self.rows[:-1]))
        duplicated = list(self.rows)
        duplicated[1] = duplicated[0]
        with self.assertRaisesRegex(ValueError, "duplicate row"):
            audit.parse_formats(self.build(duplicated))
        reordered = list(self.rows)
        reordered[0], reordered[1] = reordered[1], reordered[0]
        with self.assertRaisesRegex(ValueError, "row 0 differs"):
            audit.parse_formats(self.build(reordered))

    def test_java_probe_is_deterministic_and_matches_fixture(self):
        cases = audit.formats_rows()
        first = audit.run_format_probe(cases)
        second = audit.run_format_probe(cases)
        self.assertEqual(first, second)
        self.assertEqual(first[0], "0.0")
        self.assertEqual(first[1], "-0.0")
        self.assertEqual(first[7], "0.0010015544891357497")
        self.assertEqual(first[8], "1.0E7")
        self.assertEqual(first[9], "9999999.0")
        self.assertEqual(first[15], "NaN")
        self.assertEqual(first[16], "Infinity")
        self.assertEqual(first[17], "-Infinity")


class F3P4cFontMutationTests(unittest.TestCase):
    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def setUp(self):
        self.text = audit.font_tsv(JAR)
        self.rows = self.text.splitlines()[3:]

    def build(self, rows):
        return "\n".join(list(audit.FONT_HEADER) + list(rows)) + "\n"

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_space_and_transparent_cells_are_pinned(self):
        rows = audit.parse_font(self.text)
        self.assertEqual(rows[32], (32, 4, 1))
        self.assertEqual(rows[0], (0, 1, 0))

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_mutated_width_or_allowed(self):
        for index in (0, 32, 65):
            with self.subTest(index=index):
                fields = self.rows[index].split("\t")
                fields[1] = str(int(fields[1]) + 1)
                rows = list(self.rows)
                rows[index] = "\t".join(fields)
                # parse_font accepts the shape; verify compares to the JAR.
                with tempfile.TemporaryDirectory() as directory:
                    target = Path(directory) / "f3_p4c"
                    shutil.copytree(FIXTURE, target)
                    (target / "font.tsv").write_text(self.build(rows), encoding="ascii")
                    with self.assertRaisesRegex(ValueError, f"font.tsv row {index} differs"):
                        audit.verify(JAR, target)

    def test_rejects_bad_header_and_shape(self):
        for text in (
            self.text.replace(audit.FONT_HEADER[0], "#F3_P4C_FONT 2 " + audit.JAR_SHA256),
            self.text + "256\t1\t0\n",
        ):
            with self.assertRaisesRegex(ValueError, "font.tsv"):
                audit.parse_font(text)


class F3P4cAuditManifestMutationTests(unittest.TestCase):
    def setUp(self):
        self.value = json.loads((FIXTURE / "audit.json").read_text(encoding="utf-8"))

    def check(self, value):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "audit.json"
            path.write_text(json.dumps(value), encoding="utf-8")
            return audit.check_audit(path)

    def test_rejects_schema_mismatch_and_invalid_json(self):
        value = json.loads(json.dumps(self.value))
        value["schema_version"] = 2
        with self.assertRaisesRegex(ValueError, "unsupported F3 P4c audit fixture schema"):
            self.check(value)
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
                lambda v: v["reference"]["classes"]["kv"].__setitem__("sha256", "0" * 64),
                "sha256",
            ),
            (
                "resource hash",
                lambda v: v["reference"]["resources"]["font.txt"].__setitem__(
                    "sha256", "0" * 64
                ),
                "sha256",
            ),
            (
                "window",
                lambda v: v["debug_screen"].__setitem__("window", [1135, 1645]),
                "window",
            ),
            (
                "line count",
                lambda v: v["debug_screen"].__setitem__("lines", 10),
                "lines",
            ),
            (
                "color",
                lambda v: v["debug_screen"]["colors"].__setitem__("grey", 14737633),
                "grey",
            ),
            (
                "native execution",
                lambda v: v["capture"].__setitem__("native_execution", True),
                "native_execution",
            ),
            (
                "evidence",
                lambda v: v["debug_screen"].__setitem__("facing", "facing = yaw"),
                "facing",
            ),
            (
                "scenarios",
                lambda v: v.__setitem__("scenarios", []),
                "scenarios",
            ),
            (
                "row counts",
                lambda v: v["row_counts"].__setitem__("facing", 17),
                "facing",
            ),
        )
        for name, mutate, message in mutations:
            with self.subTest(name=name):
                value = json.loads(json.dumps(self.value))
                mutate(value)
                with self.assertRaisesRegex(ValueError, message):
                    self.check(value)


class F3P4cVerifyIntegrationTests(unittest.TestCase):
    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_verify_rejects_mutated_fixture_documents(self):
        mutations = (
            ("lines.tsv", 4, "1\tleft\t12\t2\t16777215\t1\t{p}"),
            ("values.tsv", 4, "q\tMinecraft\tq\tString"),
            ("facing.tsv", 5, "42b40000\t2"),
            ("formats.tsv", 4, "f64\t3ff0000000000000\t1"),
            ("font.tsv", 34, "32\t5\t1"),
        )
        for filename, index, value in mutations:
            with self.subTest(filename=filename):
                with tempfile.TemporaryDirectory() as directory:
                    target = Path(directory) / "f3_p4c"
                    shutil.copytree(FIXTURE, target)
                    text = (target / filename).read_text(encoding="ascii")
                    (target / filename).write_text(
                        replace_line(text, index, value), encoding="ascii"
                    )
                    with self.assertRaises(ValueError):
                        audit.verify(JAR, target)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_verify_rejects_mutated_audit_and_provenance(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "f3_p4c"
            shutil.copytree(FIXTURE, target)
            value = json.loads((target / "audit.json").read_text(encoding="utf-8"))
            value["capture"]["native_execution"] = True
            (target / "audit.json").write_text(json.dumps(value), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "native_execution"):
                audit.verify(JAR, target)
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "f3_p4c"
            shutil.copytree(FIXTURE, target)
            text = (target / "provenance.md").read_text(encoding="utf-8")
            (target / "provenance.md").write_text(
                text.replace(audit.JAR_SHA256, "0" * 64), encoding="utf-8"
            )
            with self.assertRaisesRegex(ValueError, "does not pin the client JAR"):
                audit.verify(JAR, target)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_verify_rejects_formats_text_that_the_jvm_disagrees_with(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "f3_p4c"
            shutil.copytree(FIXTURE, target)
            text = (target / "formats.tsv").read_text(encoding="ascii")
            (target / "formats.tsv").write_text(
                replace_line(text, 4, "f64\t8000000000000000\t0.0"), encoding="ascii"
            )
            with self.assertRaisesRegex(ValueError, "formats.tsv differs from the pinned JDK"):
                audit.verify(JAR, target)


if __name__ == "__main__":
    unittest.main()
