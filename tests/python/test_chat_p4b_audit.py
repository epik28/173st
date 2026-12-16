"""Mutation and guard tests for the chat P4b audit (PRESENT-007-C01)."""

import functools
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
import chat_p4b_audit as audit  # noqa: E402

JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
HAS_JAR = JAR.is_file()
FIXTURE = audit.FIXTURE


@functools.lru_cache(maxsize=None)
def cached_disassembly():
    return audit.disassemble_all(JAR)


def replace_line(text, index, value):
    lines = text.splitlines()
    lines[index] = value
    return "\n".join(lines) + "\n"


def data_rows(text, header):
    return text.splitlines()[len(header):]


def pinned_resources(test):
    if not HAS_JAR:
        test.skipTest("pinned client JAR is not available")
    return audit.pinned_resources(JAR)


class ChatP4bPinnedFixtureTests(unittest.TestCase):
    def test_fade_table_is_pinned(self):
        rows = audit.parse_fade((FIXTURE / "fade.tsv").read_text(encoding="ascii"))
        self.assertEqual(len(rows), 211)
        self.assertEqual(rows[0], (0, 1, 255, "ffffffff", "ff3f3f3f", "7f000000"))
        # Full visibility until the double ramp exceeds 1.0; at 180 the
        # binary rounding of 180/200 already yields 254.999.. -> 254.
        self.assertEqual(rows[179][2], 255)
        self.assertEqual(rows[180][2], 254)
        self.assertLess(rows[181][2], rows[180][2])
        # At 199 the squared ramp truncates to zero; 200 is skipped anyway.
        self.assertEqual(rows[199][2], 0)
        self.assertEqual(rows[200][1], 0)
        self.assertEqual(rows[200][2], 0)
        # Negative ages only happen through int overflow; the ramp clamps to 1.
        self.assertEqual(audit.fade_alpha(-1), 255)
        self.assertEqual(audit.fade_alpha(200, screen_open=True), 255)

    def test_history_layout_is_pinned(self):
        rows = audit.parse_history(
            (FIXTURE / "history_layout.tsv").read_text(encoding="ascii")
        )
        self.assertEqual(len(rows), 20)
        self.assertEqual(rows[0], (0, 192, 2, 192, 3, 193, 2, 191, 322, 200, 10, 20))
        self.assertEqual(rows[19][1], 192 - 9 * 19)
        self.assertEqual(rows[10][10:], (10, 20))
        self.assertEqual(audit.WRAP_WIDTH, 320)

    def test_input_blink_is_pinned(self):
        rows = audit.parse_input((FIXTURE / "input.tsv").read_text(encoding="ascii"))
        self.assertEqual([row[1] for row in rows], [1] * 6 + [0] * 6 + [1])
        self.assertEqual(audit.MAX_MESSAGE_LENGTH, 100)
        self.assertEqual(
            (audit.KEY_ESCAPE, audit.KEY_ENTER, audit.KEY_BACKSPACE), (1, 28, 14)
        )

    def test_color_table_is_pinned(self):
        rows = audit.parse_colors((FIXTURE / "colors.tsv").read_text(encoding="ascii"))
        self.assertEqual(len(rows), 16)
        self.assertEqual(rows[0], (0, "0", 0, 0, 0, "ff000000", "ff000000"))
        self.assertEqual(rows[6], (6, "6", 255, 170, 0, "ffffaa00", "ff3f2a00"))
        self.assertEqual(rows[15], (15, "f", 255, 255, 255, "ffffffff", "ff3f3f3f"))
        # Shadow entries in the native list are the colour divided by four.
        for row in rows:
            self.assertEqual(
                row[6], f"ff{(row[2] >> 2):02x}{(row[3] >> 2):02x}{(row[4] >> 2):02x}"
            )

    def test_font_widths_are_pinned(self):
        rows = audit.parse_font((FIXTURE / "font.tsv").read_text(encoding="ascii"))
        widths = [width for _, width in rows]
        self.assertEqual(len(widths), 256)
        self.assertEqual(widths[32], 4, "space is fixed to 4")
        self.assertEqual(widths[65], 6, "'A'")
        self.assertEqual(widths[255], 1, "fully transparent cell advances by one")
        self.assertEqual(
            audit.sha256(bytes(widths)),
            "25486672b25034f462575eb3f729a773df2b9c750e043f6c734b1148355f2525",
        )

    def test_wrap_table_is_pinned(self):
        rows = audit.parse_wrap((FIXTURE / "wrap.tsv").read_text(encoding="ascii"))
        self.assertEqual(len(rows), 14)
        self.assertEqual(rows[0], (0, "", 0, "", 0))
        self.assertEqual(rows[1], (1, "00680065006c006c006f", 0, "00680065006c006c006f", 24))

    def test_audit_manifest_is_pinned(self):
        widths, allowed = pinned_resources(self)
        value = audit.check_audit(FIXTURE / "audit.json", widths, allowed)
        self.assertEqual(value["reference"]["jar_sha256"], audit.JAR_SHA256)
        self.assertEqual(value["reference"]["classes"]["uq"]["super"], "ub")
        self.assertEqual(value["reference"]["classes"]["gc"]["super"], "da")
        self.assertEqual(value["history"]["max_lines"], 50)
        self.assertEqual(value["history"]["wrap_width"], 320)
        self.assertEqual(value["input"]["max_length"], 100)
        self.assertFalse(value["capture"]["native_execution"])
        self.assertEqual(value["row_counts"]["fade"], 211)
        self.assertEqual(value["row_counts"]["wrap"], 14)

    def test_expected_manifest_changes_with_a_pin(self):
        widths, allowed = pinned_resources(self)
        with mock.patch.object(audit, "JAR_SHA256", "0" * 64):
            difference = audit.first_difference(
                audit.expected_audit(widths, allowed),
                audit.load_audit(FIXTURE / "audit.json"),
                "audit",
            )
        self.assertIn("reference.jar_sha256", difference)


class ChatP4bJarTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.disassembly = cached_disassembly() if HAS_JAR else None

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_live_jar_verify(self):
        result = audit.verify(JAR)
        self.assertEqual(result["fade_rows"], 211)
        self.assertEqual(result["history_rows"], 20)
        self.assertEqual(result["input_rows"], 13)
        self.assertEqual(result["color_rows"], 16)
        self.assertEqual(result["font_rows"], 256)
        self.assertEqual(result["wrap_rows"], 14)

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
                        data += b"\n"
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
    def test_rejects_missing_member_evidence(self):
        disassembly = dict(self.disassembly)
        disassembly["gc"] = disassembly["gc"].replace(
            "protected void a(char, int);", "protected void a(char);"
        )
        with self.assertRaisesRegex(
            ValueError, "gc bytecode evidence not found for key_method"
        ):
            audit.verify_bytecode(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_missing_source_file_attribute(self):
        disassembly = dict(self.disassembly)
        disassembly["sw"] = disassembly["sw"].replace('Compiled from "SourceFile"', "")
        with self.assertRaisesRegex(ValueError, "sw is missing the SourceFile attribute"):
            audit.verify_bytecode(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_altered_bytecode_evidence(self):
        mutations = (
            ("uq", "wrap_width", "sipush        320", "sipush        319"),
            ("uq", "wrap_cap", "bipush        50", "bipush        49"),
            ("uq", "draw_fade", "double 200.0d", "double 201.0d"),
            ("uq", "draw_text", "int 16777215", "int 16777216"),
            ("gc", "enter", "bipush        28", "bipush        29"),
            ("gc", "append", "bipush        100", "bipush        101"),
            ("gc", "draw_rect", "int -2147483648", "int -2147483647"),
            ("sj", "width_add", "bipush        32", "bipush        33"),
        )
        for class_name, label, old, new in mutations:
            with self.subTest(label=label):
                snippet = audit.EVIDENCE[class_name][label]
                self.assertIn(old, snippet)
                disassembly = dict(self.disassembly)
                disassembly[class_name] = disassembly[class_name].replace(
                    snippet, snippet.replace(old, new, 1), 1
                )
                with self.assertRaisesRegex(
                    ValueError,
                    f"{class_name} bytecode evidence not found for {label}",
                ):
                    audit.verify_bytecode(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_reordered_instruction(self):
        disassembly = dict(self.disassembly)
        disassembly["uq"] = disassembly["uq"].replace(
            "    1925: i2d\n    1926: ldc2_w        #85                 // double 200.0d",
            "    1926: ldc2_w        #85                 // double 200.0d\n    1925: i2d",
            1,
        )
        with self.assertRaisesRegex(
            ValueError, "instruction order for chat_draw differs at position"
        ):
            audit.verify_instruction_order(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_missing_or_extra_instruction(self):
        disassembly = dict(self.disassembly)
        disassembly["gc"] = disassembly["gc"].replace("     121: iflt          161\n", "", 1)
        with self.assertRaisesRegex(
            ValueError, "instruction order for chat_input_key differs at position"
        ):
            audit.verify_instruction_order(disassembly)
        disassembly = dict(self.disassembly)
        disassembly["gc"] = disassembly["gc"].replace(
            "     121: iflt          161\n", "     121: iflt          161\n     121: iflt          161\n", 1
        )
        with self.assertRaisesRegex(
            ValueError, "instruction order for chat_input_key differs at position"
        ):
            audit.verify_instruction_order(disassembly)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_rejects_changed_constant_in_instruction_order(self):
        snippet = audit.EVIDENCE["sj"]["width_add"]
        disassembly = dict(self.disassembly)
        disassembly["sj"] = disassembly["sj"].replace(
            snippet, snippet.replace("bipush        32", "bipush        31", 1), 1
        )
        with self.assertRaisesRegex(
            ValueError, "instruction order for font_width differs at position"
        ):
            audit.verify_instruction_order(disassembly)


class ChatP4bFadeMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.fade_tsv()
        self.rows = data_rows(self.text, (f"{audit.FADE_MAGIC} 1 {audit.JAR_SHA256}", audit.FADE_PROVENANCE, audit.FADE_ROW_HEADER))

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join(
            [f"{audit.FADE_MAGIC} 1 {audit.JAR_SHA256}", audit.FADE_PROVENANCE, audit.FADE_ROW_HEADER, *rows]
        ) + "\n"

    def test_rejects_malformed_header(self):
        for index, value in (
            (0, "#CHAT_P4B_FADE 2 " + audit.JAR_SHA256),
            (1, "#provenance native"),
            (2, "#row age alpha"),
        ):
            with self.subTest(index=index):
                with self.assertRaisesRegex(ValueError, "header line"):
                    audit.parse_fade(replace_line(self.text, index, value))

    def test_rejects_missing_extra_duplicate_and_reordered_rows(self):
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_fade(self.build(self.rows[:-1]))
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_fade(self.build(self.rows + [self.rows[-1]]))
        duplicated = list(self.rows)
        duplicated[1] = duplicated[0]
        with self.assertRaisesRegex(ValueError, "duplicate row"):
            audit.parse_fade(self.build(duplicated))
        reordered = list(self.rows)
        reordered[0], reordered[1] = reordered[1], reordered[0]
        with self.assertRaisesRegex(ValueError, "row 0 differs"):
            audit.parse_fade(self.build(reordered))

    def test_rejects_non_canonical_values(self):
        for field_index, value, message in (
            (0, "01", "non-canonical integer"),
            (1, "2", "drawn_closed is not 0/1"),
            (2, "0255", "non-canonical integer"),
            (3, "FFFFFFFF", "8 lowercase hex"),
            (4, "ff3f3f3", "8 lowercase hex"),
            (5, "0x7f000000", "8 lowercase hex"),
        ):
            with self.subTest(field=field_index):
                fields = self.rows[0].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[0] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, message):
                    audit.parse_fade(self.build(rows))

    def test_rejects_mutated_alpha_or_color(self):
        for field_index, value in ((2, "254"), (3, "fffffffe"), (4, "ff3f3f40"), (5, "7f000001")):
            with self.subTest(field=field_index):
                fields = self.rows[1].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[1] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, "row 1 differs"):
                    audit.parse_fade(self.build(rows))


class ChatP4bHistoryMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.history_tsv()
        self.header = (f"{audit.HISTORY_MAGIC} 1 {audit.JAR_SHA256}", audit.HISTORY_GEOMETRY, audit.HISTORY_ROW_HEADER)
        self.rows = data_rows(self.text, self.header)

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join([*self.header, *rows]) + "\n"

    def test_rejects_malformed_header(self):
        for index, value in ((0, "#CHAT_P4B_HISTORY_LAYOUT 2 " + audit.JAR_SHA256), (1, "#geometry native"), (2, "#row index y")):
            with self.subTest(index=index):
                with self.assertRaisesRegex(ValueError, "header line"):
                    audit.parse_history(replace_line(self.text, index, value))

    def test_rejects_missing_extra_duplicate_and_reordered_rows(self):
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_history(self.build(self.rows[:-1]))
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_history(self.build(self.rows + [self.rows[-1]]))
        duplicated = list(self.rows)
        duplicated[2] = duplicated[1]
        with self.assertRaisesRegex(ValueError, "duplicate row"):
            audit.parse_history(self.build(duplicated))
        reordered = list(self.rows)
        reordered[0], reordered[1] = reordered[1], reordered[0]
        with self.assertRaisesRegex(ValueError, "row 0 differs"):
            audit.parse_history(self.build(reordered))

    def test_rejects_non_canonical_and_mutated_fields(self):
        fields = self.rows[0].split("\t")
        fields[0] = "00"
        rows = list(self.rows)
        rows[0] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "non-canonical integer"):
            audit.parse_history(self.build(rows))
        for field_index, value in ((1, "191"), (8, "321"), (10, "9"), (11, "19")):
            with self.subTest(field=field_index):
                fields = self.rows[0].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[0] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, "row 0 differs"):
                    audit.parse_history(self.build(rows))


class ChatP4bInputMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.input_tsv()
        self.header = (f"{audit.INPUT_MAGIC} 1 {audit.JAR_SHA256}", audit.INPUT_GEOMETRY, audit.INPUT_ROW_HEADER)
        self.rows = data_rows(self.text, self.header)

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join([*self.header, *rows]) + "\n"

    def test_rejects_malformed_header(self):
        for index, value in ((0, "#CHAT_P4B_INPUT 0 " + audit.JAR_SHA256), (1, "#geometry"), (2, "#row counter")):
            with self.subTest(index=index):
                with self.assertRaisesRegex(ValueError, "header line"):
                    audit.parse_input(replace_line(self.text, index, value))

    def test_rejects_row_problems(self):
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_input(self.build(self.rows[:-1]))
        duplicated = list(self.rows)
        duplicated[1] = duplicated[0]
        with self.assertRaisesRegex(ValueError, "duplicate row"):
            audit.parse_input(self.build(duplicated))
        fields = self.rows[0].split("\t")
        fields[1] = "2"
        rows = list(self.rows)
        rows[0] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "blink is not 0/1"):
            audit.parse_input(self.build(rows))
        fields = self.rows[6].split("\t")
        fields[1] = "1"
        rows = list(self.rows)
        rows[6] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "row 6 differs"):
            audit.parse_input(self.build(rows))


class ChatP4bColorMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = audit.colors_tsv()
        self.header = (f"{audit.COLORS_MAGIC} 1 {audit.JAR_SHA256}", audit.COLORS_PROVENANCE, audit.COLORS_ROW_HEADER)
        self.rows = data_rows(self.text, self.header)

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join([*self.header, *rows]) + "\n"

    def test_rejects_malformed_header(self):
        for index, value in ((0, "#CHAT_P4B_COLORS 1 " + "0" * 64), (1, "#provenance native"), (2, "#row code color")):
            with self.subTest(index=index):
                with self.assertRaisesRegex(ValueError, "header line"):
                    audit.parse_colors(replace_line(self.text, index, value))

    def test_rejects_bad_code_char_pair(self):
        fields = self.rows[0].split("\t")
        fields[1] = "1"
        rows = list(self.rows)
        rows[0] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "bad code/char"):
            audit.parse_colors(self.build(rows))
        fields = self.rows[0].split("\t")
        fields[0] = "16"
        rows = list(self.rows)
        rows[0] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "bad code/char"):
            audit.parse_colors(self.build(rows))

    def test_rejects_bad_hex_and_mutated_channels(self):
        for field_index, value in ((5, "000000AA"), (6, "000000a")):
            with self.subTest(field=field_index):
                fields = self.rows[4].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[4] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, "8 lowercase hex"):
                    audit.parse_colors(self.build(rows))
        for field_index, value in ((2, "171"), (3, "169"), (5, "00aa0001"), (6, "002a0001")):
            with self.subTest(field=field_index):
                fields = self.rows[4].split("\t")
                fields[field_index] = value
                rows = list(self.rows)
                rows[4] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, "row 4 differs"):
                    audit.parse_colors(self.build(rows))


class ChatP4bFontMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = (FIXTURE / "font.tsv").read_text(encoding="ascii")
        self.header = (f"{audit.FONT_MAGIC} 1 {audit.JAR_SHA256}", audit.FONT_PROVENANCE, audit.FONT_ROW_HEADER)
        self.rows = data_rows(self.text, self.header)

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join([*self.header, *rows]) + "\n"

    def test_rejects_wrong_line_count_and_header(self):
        with self.assertRaisesRegex(ValueError, "lines, expected"):
            audit.parse_font(self.build(self.rows[:-1]))
        with self.assertRaisesRegex(ValueError, "header line"):
            audit.parse_font(replace_line(self.text, 1, "#provenance native"))

    def test_rejects_out_of_order_duplicate_and_out_of_range(self):
        rows = list(self.rows)
        rows[1], rows[2] = rows[2], rows[1]
        with self.assertRaisesRegex(ValueError, "out of order"):
            audit.parse_font(self.build(rows))
        rows = list(self.rows)
        rows[1] = rows[0]
        with self.assertRaisesRegex(ValueError, "out of order"):
            audit.parse_font(self.build(rows))
        rows = list(self.rows)
        rows[0] = "0\t10"
        with self.assertRaisesRegex(ValueError, "width out of range"):
            audit.parse_font(self.build(rows))
        rows = list(self.rows)
        rows[0] = "0\t04"
        with self.assertRaisesRegex(ValueError, "non-canonical integer"):
            audit.parse_font(self.build(rows))


class ChatP4bWrapMutationTests(unittest.TestCase):
    def setUp(self):
        self.text = (FIXTURE / "wrap.tsv").read_text(encoding="ascii")
        self.header = (f"{audit.WRAP_MAGIC} 1 {audit.JAR_SHA256}", audit.WRAP_PROVENANCE, audit.WRAP_ROW_HEADER)
        self.rows = data_rows(self.text, self.header)

    def build(self, rows=None):
        rows = self.rows if rows is None else rows
        return "\n".join([*self.header, *rows]) + "\n"

    def test_rejects_malformed_header(self):
        for index, value in ((0, "#CHAT_P4B_WRAP 2 " + audit.JAR_SHA256), (1, "#provenance native"), (2, "#row case")):
            with self.subTest(index=index):
                with self.assertRaisesRegex(ValueError, "header line"):
                    audit.parse_wrap(replace_line(self.text, index, value))

    def test_rejects_unknown_case_and_message_mismatch(self):
        fields = self.rows[0].split("\t")
        fields[0] = str(len(audit.WRAP_CASES))
        rows = list(self.rows)
        rows[0] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "unknown case"):
            audit.parse_wrap(self.build(rows))
        fields = self.rows[1].split("\t")
        fields[1] = "00680065006c006c"
        rows = list(self.rows)
        rows[1] = "\t".join(fields)
        with self.assertRaisesRegex(ValueError, "message differs from case"):
            audit.parse_wrap(self.build(rows))

    def test_rejects_duplicate_and_bad_hex(self):
        rows = list(self.rows)
        first_by_case = {}
        pair = None
        for index, row in enumerate(rows):
            case = row.split("\t")[0]
            if case in first_by_case:
                pair = (first_by_case[case], index)
                break
            first_by_case[case] = index
        self.assertIsNotNone(pair, "a case with several segments")
        rows[pair[1]] = rows[pair[0]]
        with self.assertRaisesRegex(ValueError, "duplicate row"):
            audit.parse_wrap(self.build(rows))
        for value in ("00", "000g", "0x0000"):
            with self.subTest(value=value):
                fields = self.rows[0].split("\t")
                fields[3] = value
                rows = list(self.rows)
                rows[0] = "\t".join(fields)
                with self.assertRaisesRegex(ValueError, "not a UTF-16 unit hex string"):
                    audit.parse_wrap(self.build(rows))

    def test_wrap_replay_matches_pinned_segments(self):
        widths = tuple(
            width for _, width in audit.parse_font((FIXTURE / "font.tsv").read_text(encoding="ascii"))
        )
        allowed = "".join(chr(code) for code in range(32, 127))
        self.assertEqual(audit.wrap_units(audit.utf16_units("hello"), widths, allowed), [audit.utf16_units("hello")])
        segments = audit.wrap_units(audit.utf16_units("\u00a7c" + "x" * 80), widths, allowed)
        self.assertEqual(len(segments), 2)
        self.assertEqual(segments[0], audit.utf16_units("x" * 27))
        self.assertEqual(audit.font_width(segments[1], widths, allowed), 318)


class ChatP4bAuditManifestMutationTests(unittest.TestCase):
    def setUp(self):
        self.value = json.loads((FIXTURE / "audit.json").read_text(encoding="utf-8"))
        self.widths, self.allowed = pinned_resources(self) if HAS_JAR else (None, None)

    def check(self, value):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "audit.json"
            path.write_text(json.dumps(value), encoding="utf-8")
            return audit.check_audit(path, self.widths, self.allowed)

    def test_rejects_schema_mismatch(self):
        value = json.loads(json.dumps(self.value))
        value["schema_version"] = 2
        with self.assertRaisesRegex(ValueError, "unsupported chat P4b audit fixture schema"):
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
            ("class hash", lambda v: v["reference"]["classes"]["gc"].__setitem__("sha256", "0" * 64), "sha256"),
            ("hash source", lambda v: v["reference"]["classes"]["sw"].__setitem__("hash_source", "guess"), "hash_source"),
            ("class super", lambda v: v["reference"]["classes"]["gc"].__setitem__("super", "ub"), "super"),
            ("resource hash", lambda v: v["reference"]["resources"]["font.txt"].__setitem__("sha256", "0" * 64), "sha256"),
            ("max lines", lambda v: v["history"].__setitem__("max_lines", 49), "max_lines"),
            ("wrap width", lambda v: v["history"].__setitem__("wrap_width", 319), "wrap_width"),
            ("fade", lambda v: v["history"].__setitem__("fade", "linear"), "fade"),
            ("text color", lambda v: v["history"].__setitem__("text_color", "0xffffff"), "text_color"),
            ("max length", lambda v: v["input"].__setitem__("max_length", 99), "max_length"),
            ("commands", lambda v: v["input"].__setitem__("commands", "executed"), "commands"),
            ("font hash", lambda v: v["font"].__setitem__("widths_sha256", "0" * 64), "widths_sha256"),
            ("native execution", lambda v: v["capture"].__setitem__("native_execution", True), "native_execution"),
            ("evidence", lambda v: v["bytecode_evidence"]["uq"].__setitem__("draw_fade", "changed"), "draw_fade"),
            ("instruction order", lambda v: v["instruction_order"].__setitem__("chat_draw", "0: nop"), "chat_draw"),
            ("row counts", lambda v: v["row_counts"].__setitem__("fade", 210), "fade"),
            ("scenarios", lambda v: v["scenarios"].append("extra"), "length"),
        )
        for name, mutate, message in mutations:
            with self.subTest(name=name):
                value = json.loads(json.dumps(self.value))
                mutate(value)
                with self.assertRaisesRegex(ValueError, message):
                    self.check(value)


class ChatP4bVerifyIntegrationTests(unittest.TestCase):
    def verify(self, target):
        with mock.patch.object(
            audit, "disassemble_all", return_value=cached_disassembly()
        ):
            return audit.verify(JAR, target)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_verify_rejects_mutated_fixture_directory(self):
        mutations = (
            ("fade.tsv", 4, "1\t1\t255\tffffffff\tff3f3f3f\t7f000001"),
            ("history_layout.tsv", 4, "0\t191\t2\t192\t3\t193\t2\t191\t322\t200\t10\t20"),
            ("input.tsv", 4, "1\t0"),
            ("colors.tsv", 4, "1\t1\t0\t0\t171\tff0000ab\tff00002a"),
            ("font.tsv", 4, "1\t7"),
            ("wrap.tsv", 4, "1\t00680065006c006c006f\t0\t00680065006c006c\t24"),
        )
        for filename, index, value in mutations:
            with self.subTest(filename=filename):
                with tempfile.TemporaryDirectory() as directory:
                    target = Path(directory) / "chat_p4b"
                    shutil.copytree(FIXTURE, target)
                    text = (target / filename).read_text(encoding="ascii")
                    (target / filename).write_text(
                        replace_line(text, index, value), encoding="ascii"
                    )
                    with self.assertRaises(ValueError):
                        self.verify(target)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_verify_rejects_mutated_audit(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "chat_p4b"
            shutil.copytree(FIXTURE, target)
            value = json.loads((target / "audit.json").read_text(encoding="utf-8"))
            value["history"]["wrap_width"] = 319
            (target / "audit.json").write_text(json.dumps(value), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "wrap_width"):
                self.verify(target)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR is not available")
    def test_verify_rejects_mutated_provenance(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "chat_p4b"
            shutil.copytree(FIXTURE, target)
            text = (target / "provenance.md").read_text(encoding="utf-8")
            (target / "provenance.md").write_text(
                text.replace(audit.JAR_SHA256, "0" * 64), encoding="utf-8"
            )
            with self.assertRaisesRegex(ValueError, "does not pin the client JAR"):
                self.verify(target)


if __name__ == "__main__":
    unittest.main()
