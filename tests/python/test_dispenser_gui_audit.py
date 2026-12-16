"""Integrity, guard and mutation tests for the dispenser GUI native audit (PRESENT-010-C01)."""
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import tempfile
import types
from unittest import mock
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "tools/oracle/dispenser_gui_audit.py"
spec = importlib.util.spec_from_file_location("dispenser_gui_audit", SCRIPT)
dispenser = importlib.util.module_from_spec(spec)
spec.loader.exec_module(dispenser)
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
HAS_JAR = JAR.is_file()


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def fake_result(stdout, stderr, returncode=0):
    return types.SimpleNamespace(returncode=returncode, stdout=stdout, stderr=stderr)


def as_bytes(lines):
    return ("\n".join(lines) + "\n").encode("ascii")


def fixture_manifest():
    return json.loads((dispenser.FIXTURE / "audit.json").read_text("ascii"))


def fixture_stdout():
    """Rebuild the exact oracle stdout from the committed fixtures, without a JVM."""
    manifest = fixture_manifest()
    slots = (dispenser.FIXTURE / "slots.tsv").read_bytes()
    behavior = (dispenser.FIXTURE / "behavior.tsv").read_bytes()
    screen_lines = [dispenser.LAYOUT_HEADER, dispenser.SCREEN_ROW_HEADER]
    for row in manifest["layout"]["screens"]:
        screen_lines.append("\t".join(["screen"] + [str(value) for value in row]))
    tile_lines = [dispenser.TILE_HEADER, dispenser.TILE_ROW_HEADER,
                  "\t".join(str(value) for value in manifest["tile_row"])]
    return (slots + as_bytes(screen_lines) + behavior + as_bytes(tile_lines))


class DispenserFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.slots = (dispenser.FIXTURE / "slots.tsv").read_bytes()
        cls.layout = (dispenser.FIXTURE / "layout.tsv").read_bytes()
        cls.behavior = (dispenser.FIXTURE / "behavior.tsv").read_bytes()
        cls.audit = fixture_manifest()
        cls.stdout = fixture_stdout()
        cls.documents = dispenser.parse_output(cls.stdout)

    def test_fixture_shape_and_pins(self):
        slots = self.documents["slots"]
        self.assertEqual(len(slots), 45)
        self.assertEqual(slots, dispenser.slot_formula_rows())
        self.assertEqual(slots[0], (0, 62, 17))
        self.assertEqual(slots[8], (8, 98, 53))
        self.assertEqual(slots[9], (9, 8, 84))
        self.assertEqual(slots[35], (35, 152, 120))
        self.assertEqual(slots[36], (36, 8, 142))
        self.assertEqual(slots[44], (44, 152, 142))

    def test_layout_is_exactly_the_pinned_rows(self):
        rows = dispenser.parse_layout(self.layout)
        self.assertEqual(len(rows), 4)
        self.assertEqual(rows, dispenser.expected_layout_rows())
        self.assertEqual(rows[0], ("screen", 176, 166, 0))
        self.assertEqual(rows[1], ("draw", "gui/trap.png", 0, 0, 176, 166, 0, 0))
        self.assertEqual(rows[2], ("title", "Dispenser", 60, 6, "constant"))
        self.assertEqual(rows[3], ("title", "Inventory", 8, 72, "player_name"))

    def test_behavior_rows_are_the_ten_native_scenarios(self):
        rows = self.documents["behavior"]
        self.assertEqual([row[0] for row in rows], list(dispenser.SCENARIOS))
        by_name = {row[0]: row for row in rows}
        # left click moves 9 dirt from the dispenser to the player hotbar.
        self.assertEqual(by_name["left_move"][1], None)
        self.assertEqual(by_name["left_move"][2], [None] * 9)
        self.assertEqual(by_name["left_move"][3][0], (1, 9, 0))
        # right click splits: ceil(9/2)=5 carried, 4 left, 1 placed.
        self.assertEqual(by_name["right_split"][1], (1, 4, 0))
        self.assertEqual(by_name["right_split"][2][0], (1, 4, 0))
        self.assertEqual(by_name["right_split"][3][0], (1, 1, 0))
        # merging caps at 64 and leaves the remainder carried.
        self.assertEqual(by_name["merge"][1], (1, 16, 0))
        self.assertEqual(by_name["merge"][3][0], (1, 64, 0))
        # a full target stack takes nothing.
        self.assertEqual(by_name["full_stack"][1], (1, 20, 0))
        self.assertEqual(by_name["full_stack"][3][0], (1, 64, 0))
        # a damaged tool keeps its damage.
        self.assertEqual(by_name["tool_move"][3][0], (267, 1, 3))
        # container slot 9 is player main slot 9; slot 36 is hotbar 0.
        self.assertEqual(by_name["main_slot_mapping"][2][0], (3, 7, 0))
        # outside the panel: right drops one, left drops the rest.
        self.assertEqual(by_name["outside_drop"][4], (3, 2, 0))
        self.assertEqual(by_name["outside_drop"][5], 2)
        # native close drops the cursor exactly once and clears it.
        self.assertEqual(by_name["close_drop"][1], None)
        self.assertEqual(by_name["close_drop"][4], (264, 1, 0))
        self.assertEqual(by_name["close_drop"][5], 1)

    def test_tile_row_pins_the_native_dispenser_tile(self):
        self.assertEqual(self.documents["tile"], ("az", 9, "Trap"))

    def test_audit_manifest_pins(self):
        audit = self.audit
        self.assertEqual(audit["schema_version"], 1)
        self.assertEqual(audit["suite"], "dispenser_gui")
        self.assertEqual(audit["task"], "PRESENT-010-C01")
        self.assertEqual(audit["jar_sha256"], dispenser.JAR_SHA256)
        self.assertEqual(audit["jar_size"], dispenser.JAR_SIZE)
        self.assertEqual(audit["jar_source"], dispenser.JAR_SOURCE)
        self.assertEqual(audit["class_sha256"],
                         json.loads(json.dumps(dispenser.CLASS_HASHES)))
        self.assertEqual(audit["resources"],
                         json.loads(json.dumps(dispenser.RESOURCES)))
        self.assertEqual(audit["source_file"], "SourceFile")
        self.assertEqual(audit["runtime_oracle"]["rows"],
                         {"slots": 45, "layout": 4, "behavior": 10})
        self.assertEqual(audit["runtime_oracle"]["output_sha256"],
                         checksum(self.stdout))
        self.assertEqual(audit["runtime_oracle"]["slots_sha256"],
                         checksum(self.slots))
        self.assertEqual(audit["runtime_oracle"]["layout_sha256"],
                         checksum(self.layout))
        self.assertEqual(audit["runtime_oracle"]["behavior_sha256"],
                         checksum(self.behavior))
        self.assertIs(audit["runtime_oracle"]["outputs_identical"], True)
        self.assertEqual(audit["runtime_oracle"]["runs"], 2)
        self.assertEqual(audit["runtime_oracle"]["timeout_seconds"], 60)
        self.assertIn("DispenserGuiOracle", audit["runtime_oracle"]["command"])
        self.assertIn("dispenser_gui_audit.py", audit["verifier_command"])
        self.assertEqual(audit["behavior"]["container_slots"], 45)
        self.assertEqual(audit["behavior"]["screen"]["ysize"], 166)
        self.assertEqual(audit["behavior"]["slot_hitbox"],
                         {"width": 18, "height": 18, "offset": -1,
                          "note": "[slot.b-1,slot.b+17) x [slot.c-1,slot.c+17), "
                                  "16px icon rect is not the hitbox"})
        self.assertEqual(audit["behavior"]["shift_keys"], [42, 54])
        self.assertEqual(audit["behavior"]["outside_panel_slot"], -999)
        self.assertEqual(audit["behavior"]["empty_slot"], -1)
        self.assertEqual(audit["behavior_rows"],
                         [json.loads(json.dumps(row)) for row in self.documents["behavior"]])
        self.assertEqual(audit["tile_row"], ["az", 9, "Trap"])

    def test_method_descriptor_inventory_is_complete(self):
        expected = {
            ("gq", "<init>", "(Lix;Laz;)V"), ("gq", "a", "(F)V"), ("gq", "k", "()V"),
            ("sh", "<init>", "(Llw;Laz;)V"), ("sh", "b", "(Lgs;)Z"),
            ("id", "<init>", "(Ldw;)V"), ("id", "a", "(IIF)V"), ("id", "a", "(F)V"),
            ("id", "a", "(Lgp;II)Z"), ("id", "a", "(III)V"), ("id", "a", "(CI)V"),
            ("dw", "a", "(Lgp;)V"), ("dw", "a", "(IIZLgs;)Liz;"), ("dw", "a", "(Lgs;)V"),
            ("lw", "a", "()I"), ("lw", "c", "()Ljava/lang/String;"),
            ("ix", "i", "()Liz;"), ("ix", "b", "(Liz;)V"),
            ("az", "a", "()I"), ("az", "c", "()Ljava/lang/String;"),
            ("ob", "a", "(ILgs;)V"), ("dc", "a", "(Laz;)V"),
            ("xq", "a", "(Lfd;IIILgs;)Z"), ("ub", "b", "(IIIIII)V"),
        }
        recorded = {(entry["class"], entry["name"], entry["descriptor"])
                    for entry in self.audit["method_descriptors"].values()}
        self.assertEqual(recorded, expected)

    def test_bytecode_evidence_keys_are_complete(self):
        self.assertEqual(set(self.audit["bytecode_evidence"]), set(dispenser.EVIDENCE))
        for label, (class_name, snippet) in dispenser.EVIDENCE.items():
            self.assertEqual(self.audit["bytecode_evidence"][label],
                             {"class": class_name, "snippet": snippet})
        self.assertGreaterEqual(len(self.audit["bytecode_evidence"]), 30)

    def test_provenance_names_the_pinned_jar_and_documents(self):
        text = (dispenser.FIXTURE / "provenance.md").read_text("ascii")
        self.assertIn(dispenser.JAR_SHA256, text)
        self.assertIn("45 rows", text)
        self.assertIn("No server JAR, world or save is read or written.", text)
        self.assertIn("close_drop", text)


class DispenserJarTests(unittest.TestCase):
    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_pinned_jar_class_and_resource_hashes(self):
        jar = dispenser.pinned_jar(JAR)
        self.assertEqual(dispenser.verify_classes(jar), dispenser.CLASS_HASHES)
        self.assertEqual(dispenser.source_files(jar),
                         {name: dispenser.SOURCE_FILE for name in dispenser.CLASS_NAMES})
        self.assertEqual(dispenser.resource_records(jar),
                         json.loads(json.dumps(dispenser.RESOURCES)))

    def test_wrong_jar_hash_and_size_are_rejected(self):
        data = JAR.read_bytes()
        with tempfile.TemporaryDirectory() as local:
            truncated = Path(local) / "truncated.jar"
            truncated.write_bytes(data[:-1])
            with self.assertRaisesRegex(dispenser.DispenserGuiError, "size"):
                dispenser.pinned_jar(truncated)
            flipped = Path(local) / "flipped.jar"
            altered = bytearray(data)
            altered[len(altered) // 2] ^= 0xFF
            flipped.write_bytes(bytes(altered))
            with self.assertRaisesRegex(dispenser.DispenserGuiError, "SHA-256"):
                dispenser.pinned_jar(flipped)
            with self.assertRaisesRegex(dispenser.DispenserGuiError, "missing"):
                dispenser.pinned_jar(Path(local) / "absent.jar")

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_class_hash_is_rejected(self):
        with mock.patch.dict(dispenser.CLASS_HASHES, {"gq": "0" * 64}):
            with self.assertRaisesRegex(dispenser.DispenserGuiError, "gq"):
                dispenser.verify_classes(JAR)
        with mock.patch.dict(dispenser.CLASS_HASHES, {"sh": "0" * 64}):
            with self.assertRaisesRegex(dispenser.DispenserGuiError, "sh"):
                dispenser.verify_classes(JAR)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_resource_hash_bytes_or_dimensions_are_rejected(self):
        for field, value in (("sha256", "0" * 64), ("bytes", 2122),
                             ("width", 128), ("height", 128), ("color_type", 6)):
            altered = json.loads(json.dumps(dispenser.RESOURCES))
            altered["gui/trap.png"][field] = value
            with mock.patch.dict(dispenser.RESOURCES, altered, clear=True):
                with self.assertRaises(dispenser.DispenserGuiError):
                    dispenser.resource_records(JAR)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_altered_bytecode_evidence_is_rejected(self):
        jar = dispenser.pinned_jar(JAR)
        altered = dict(dispenser.EVIDENCE)
        altered["gq_texture"] = ("gq", "ldc #2 // String /gui/container.png")
        with mock.patch.dict(dispenser.EVIDENCE, altered):
            with self.assertRaisesRegex(dispenser.DispenserGuiError, "gq_texture"):
                dispenser.verify_bytecode(jar)
        altered = dict(dispenser.EVIDENCE)
        altered["sh_hotbar_slots"] = ("sh", "sipush 143 invokespecial")
        with mock.patch.dict(dispenser.EVIDENCE, altered):
            with self.assertRaisesRegex(dispenser.DispenserGuiError, "sh_hotbar_slots"):
                dispenser.verify_bytecode(jar)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_method_descriptor_is_rejected(self):
        jar = dispenser.pinned_jar(JAR)
        altered = dict(dispenser.METHOD_DESCRIPTORS)
        altered["gq_init"] = ("gq", "<init>", "(Llw;Laz;)V")
        with mock.patch.dict(dispenser.METHOD_DESCRIPTORS, altered):
            with self.assertRaisesRegex(dispenser.DispenserGuiError, "gq_init"):
                dispenser.verify_bytecode(jar)

    def test_missing_oracle_source_is_rejected(self):
        with mock.patch.object(dispenser, "ORACLE",
                               Path("/nonexistent/DispenserGuiOracle.java")):
            with self.assertRaisesRegex(dispenser.DispenserGuiError, "missing oracle source"):
                dispenser.source_bytes()


class DispenserParsingTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.slots = (dispenser.FIXTURE / "slots.tsv").read_bytes()
        cls.layout = (dispenser.FIXTURE / "layout.tsv").read_bytes()
        cls.behavior = (dispenser.FIXTURE / "behavior.tsv").read_bytes()
        cls.stdout = fixture_stdout()

    def slot_lines(self):
        return self.slots.decode("ascii").splitlines()

    def layout_lines(self):
        return self.layout.decode("ascii").splitlines()

    def behavior_lines(self):
        return self.behavior.decode("ascii").splitlines()

    # -------------------------------------------------------------- slots

    def test_malformed_slot_headers_are_rejected(self):
        lines = self.slot_lines()
        for index, value in ((0, "#DISPENSER_GUI_SLOTS 2 " + dispenser.JAR_SHA256),
                             (0, "#DISPENSER_GUI_SLOTS 1 " + "0" * 64),
                             (0, "#dispenser_gui_slots 1 " + dispenser.JAR_SHA256),
                             (1, "#row container slot x"),
                             (1, "#row container index x y")):
            mutated = lines[:]
            mutated[index] = value
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.parse_slots(as_bytes(mutated))

    def test_missing_extra_duplicate_and_reordered_slot_rows_are_rejected(self):
        lines = self.slot_lines()
        cases = (
            lines[:-1],
            lines + [lines[2]],
            lines[:3] + [lines[2]] + lines[3:],
            lines[:2] + [lines[3], lines[2]] + lines[4:],
            lines[:2] + [lines[2].replace("dispenser", "chest")] + lines[3:],
        )
        for mutated in cases:
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.parse_slots(as_bytes(mutated))

    def test_wrong_slot_coordinates_and_noncanonical_integers_are_rejected(self):
        lines = self.slot_lines()
        for index, value in ((1, "00"), (2, "-1"), (3, "10001"), (2, "63"), (3, "18")):
            fields = lines[10].split("\t")
            fields[index] = value
            mutated = lines[:10] + ["\t".join(fields)] + lines[11:]
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.parse_slots(as_bytes(mutated))

    def test_swapped_dispenser_and_player_rows_are_rejected(self):
        lines = self.slot_lines()
        first_player = 2 + 9
        self.assertTrue(lines[first_player].startswith("dispenser\t9\t8\t84"))
        swapped = lines[:]
        swapped[2], swapped[first_player] = lines[first_player], lines[2]
        with self.assertRaises(dispenser.DispenserGuiError):
            dispenser.parse_slots(as_bytes(swapped))

    # -------------------------------------------------------------- screen

    def screen_lines(self):
        return [dispenser.LAYOUT_HEADER,
                dispenser.SCREEN_ROW_HEADER,
                "screen\t176\t166\t0"]

    def test_screen_header_and_count_are_strict(self):
        lines = self.screen_lines()
        for mutated in (lines[:1] + ["#row screen xsize ysize"] + lines[2:],
                        ["#DISPENSER_GUI_LAYOUT 2 " + dispenser.JAR_SHA256] + lines[1:],
                        lines[:-1],
                        lines + [lines[2]],
                        lines[:2] + [lines[2], lines[2]]):
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.parse_screen_document(as_bytes(mutated))

    def test_wrong_screen_xsize_ysize_or_allow_is_rejected(self):
        lines = self.screen_lines()
        for index, value in ((2, "175"), (3, "167"), (3, "1"), (2, "0176")):
            fields = lines[2].split("\t")
            fields[index] = value
            mutated = lines[:2] + ["\t".join(fields)]
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.parse_screen_document(as_bytes(mutated))

    # -------------------------------------------------------------- layout

    def test_layout_headers_and_row_sets_are_strict(self):
        lines = self.layout_lines()
        for index, value in ((0, "#DISPENSER_GUI_LAYOUT 2 " + dispenser.JAR_SHA256),
                             (0, "#DISPENSER_GUI_LAYOUT 1 " + "0" * 64),
                             (1, "#row screen xsize ysize"),
                             (3, "#row draw screen texture u v w h dx"),
                             (5, "#row title screen text x y")):
            mutated = lines[:]
            mutated[index] = value
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.parse_layout(as_bytes(mutated))
        for mutated in (lines[:-1], lines + [lines[6]], lines[:3] + [lines[2]] + lines[3:]):
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.parse_layout(as_bytes(mutated))

    def test_wrong_draw_uv_or_offset_is_rejected(self):
        lines = self.layout_lines()
        for column, value in ((2, "1"), (3, "1"), (4, "175"), (5, "165"),
                              (6, "1"), (7, "1")):
            fields = lines[4].split("\t")
            fields[column] = value
            mutated = lines[:4] + ["\t".join(fields)] + lines[5:]
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.parse_layout(as_bytes(mutated))
        fields = lines[4].split("\t")
        fields[1] = "gui/container.png"
        with self.assertRaises(dispenser.DispenserGuiError):
            dispenser.parse_layout(as_bytes(lines[:4] + ["\t".join(fields)] + lines[5:]))

    def test_wrong_title_anchor_is_rejected(self):
        lines = self.layout_lines()
        for row_index in (6, 7):
            for column, value in ((2, "9"), (3, "7")):
                fields = lines[row_index].split("\t")
                fields[column] = value
                mutated = lines[:row_index] + ["\t".join(fields)] + lines[row_index + 1:]
                with self.assertRaises(dispenser.DispenserGuiError):
                    dispenser.parse_layout(as_bytes(mutated))
        fields = lines[6].split("\t")
        fields[1] = "Inventory"
        with self.assertRaises(dispenser.DispenserGuiError):
            dispenser.parse_layout(as_bytes(lines[:6] + ["\t".join(fields)] + lines[7:]))

    # -------------------------------------------------------------- behavior

    def test_behavior_mutations_are_rejected(self):
        lines = self.behavior_lines()
        cases = (
            lines[:-1],
            lines + [lines[2]],
            lines[:2] + [lines[3], lines[2]] + lines[4:],
            lines[:2] + [lines[2].replace("left_move", "left_swap")] + lines[3:],
        )
        for mutated in cases:
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.parse_behavior(as_bytes(mutated))

    def test_behavior_stack_mutations_are_rejected(self):
        lines = self.behavior_lines()
        for row_index, column, value in (
                (2, 1, "9:0"),                # wrong stack field count
                (2, 1, "0:0:1"),              # zero count
                (2, 2, "-,-,-"),              # wrong dispenser stack count
                (2, 3, "-"),                  # wrong player stack count
                (2, 5, "-1"),                 # negative drop count
                (11, 1, "2:0:264")):          # close_drop cursor not cleared
            fields = lines[row_index].split("\t")
            fields[column] = value
            mutated = lines[:row_index] + ["\t".join(fields)] + lines[row_index + 1:]
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.parse_behavior(as_bytes(mutated))

    def test_behavior_invariants_are_guarded(self):
        lines = self.behavior_lines()
        # full_stack: the player target is 64 and the cursor keeps 20.
        fields = lines[7].split("\t")
        fields[3] = "1:63:1," + ",".join(["-"] * 35)
        mutated = lines[:7] + ["\t".join(fields)] + lines[8:]
        with self.assertRaises(dispenser.DispenserGuiError):
            dispenser.parse_behavior(as_bytes(mutated))
        # outside_drop must drop twice.
        fields = lines[10].split("\t")
        fields[5] = "1"
        mutated = lines[:10] + ["\t".join(fields)] + lines[11:]
        with self.assertRaises(dispenser.DispenserGuiError):
            dispenser.parse_behavior(as_bytes(mutated))
        # close_drop must record a dropped stack.
        fields = lines[11].split("\t")
        fields[4] = "-"
        mutated = lines[:11] + ["\t".join(fields)]
        with self.assertRaises(dispenser.DispenserGuiError):
            dispenser.parse_behavior(as_bytes(mutated))

    # -------------------------------------------------------------- tile

    def test_tile_mutations_are_rejected(self):
        lines = [dispenser.TILE_HEADER, dispenser.TILE_ROW_HEADER, "az\t9\tTrap"]
        for mutated in (lines[:2],
                        lines[:2] + ["az\t8\tTrap"],
                        lines[:2] + ["az\t9\tDispenser"],
                        lines[:2] + ["sh\t9\tTrap"],
                        lines + [lines[2]]):
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.parse_tile(as_bytes(mutated))

    # -------------------------------------------------------------- split

    def test_output_section_split_is_strict_and_ordered(self):
        slots = (dispenser.FIXTURE / "slots.tsv").read_bytes()
        screen = as_bytes(self.screen_lines())
        behavior = (dispenser.FIXTURE / "behavior.tsv").read_bytes()
        tile = as_bytes([dispenser.TILE_HEADER, dispenser.TILE_ROW_HEADER, "az\t9\tTrap"])
        with self.assertRaisesRegex(dispenser.DispenserGuiError, "exactly one"):
            dispenser.split_output(slots + screen + behavior)
        with self.assertRaisesRegex(dispenser.DispenserGuiError, "out of order"):
            dispenser.split_output(screen + slots + behavior + tile)
        self.assertEqual(dispenser.split_output(slots + screen + behavior + tile),
                         (slots, screen, behavior, tile))


class DispenserFixtureMutationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.stdout = fixture_stdout()
        cls.manifest = fixture_manifest()

    def setUp(self):
        self._temp = tempfile.TemporaryDirectory(prefix="dispenser-gui-test-")
        self.target = Path(self._temp.name) / "dispenser_gui"
        shutil.copytree(dispenser.FIXTURE, self.target)
        self._patch = mock.patch.object(dispenser, "FIXTURE", self.target)
        self._patch.start()

    def tearDown(self):
        self._patch.stop()
        self._temp.cleanup()

    def test_unmutated_copy_passes(self):
        dispenser.check_fixtures(self.manifest, self.stdout)

    def test_mutated_tsv_files_are_rejected(self):
        slots_lines = (self.target / "slots.tsv").read_text("ascii").splitlines()
        layout_lines = (self.target / "layout.tsv").read_text("ascii").splitlines()
        behavior_lines = (self.target / "behavior.tsv").read_text("ascii").splitlines()
        slot_fields = slots_lines[30].split("\t")
        slot_fields[3] = str(int(slot_fields[3]) + 1)
        draw_fields = layout_lines[4].split("\t")
        draw_fields[4] = "1"
        behavior_fields = behavior_lines[3].split("\t")
        behavior_fields[2] = "1:8:1," + ",".join(["-"] * 8)
        for name, mutated in (
                ("slots.tsv", as_bytes(slots_lines[:30] + ["\t".join(slot_fields)] + slots_lines[31:])),
                ("layout.tsv", as_bytes(layout_lines[:4] + ["\t".join(draw_fields)] + layout_lines[5:])),
                ("behavior.tsv", as_bytes(behavior_lines[:3] + ["\t".join(behavior_fields)] + behavior_lines[4:])),
                ("slots.tsv", as_bytes(slots_lines[:-1])),
                ("layout.tsv", as_bytes(layout_lines + [layout_lines[2]])),
                ("behavior.tsv", as_bytes(behavior_lines + [behavior_lines[2]]))):
            path = self.target / name
            original = path.read_bytes()
            path.write_bytes(mutated)
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.check_fixtures(self.manifest, self.stdout)
            path.write_bytes(original)

    def test_mutated_audit_manifest_is_rejected(self):
        stored = json.loads((self.target / "audit.json").read_text("ascii"))
        for key in ("jar_sha256", "jar_size", "class_sha256", "resources",
                    "bytecode_evidence", "behavior", "slot_formulas", "layout",
                    "behavior_rows", "tile_row"):
            altered = json.loads(json.dumps(stored))
            if key == "resources":
                altered[key]["gui/trap.png"]["width"] = 128
            elif key == "bytecode_evidence":
                altered[key]["gq_texture"]["snippet"] = "ldc #2"
            elif key == "behavior":
                altered[key]["screen"]["ysize"] = 165
            elif key == "slot_formulas":
                altered[key]["dispenser"] = "x=62+col*17"
            elif key == "layout":
                altered[key]["titles"][0][2] = 61
            elif key == "behavior_rows":
                altered[key][0][1] = "1:1:1"
            elif key == "tile_row":
                altered[key][2] = "Dispenser"
            elif key == "class_sha256":
                altered[key]["gq"] = "0" * 64
            elif key == "jar_sha256":
                altered[key] = "0" * 64
            elif key == "jar_size":
                altered[key] = 1465374
            (self.target / "audit.json").write_text(json.dumps(altered))
            with self.assertRaises(dispenser.DispenserGuiError):
                dispenser.check_fixtures(self.manifest, self.stdout)
        altered = json.loads(json.dumps(stored))
        altered["runtime_oracle"]["output_sha256"] = "0" * 64
        (self.target / "audit.json").write_text(json.dumps(altered))
        with self.assertRaises(dispenser.DispenserGuiError):
            dispenser.check_fixtures(self.manifest, self.stdout)

    def test_mutated_provenance_is_rejected(self):
        path = self.target / "provenance.md"
        path.write_bytes(path.read_bytes().replace(b"DispenserGuiOracle", b"DispenserOracle"))
        with self.assertRaises(dispenser.DispenserGuiError):
            dispenser.check_fixtures(self.manifest, self.stdout)


class DispenserLiveProtocolTests(unittest.TestCase):
    def test_missing_jvm_and_javac_are_documented_errors(self):
        with tempfile.TemporaryDirectory() as local:
            classes = Path(local) / "classes"
            classes.mkdir()
            with mock.patch.object(dispenser.shutil, "which", return_value=None):
                with self.assertRaisesRegex(dispenser.DispenserGuiError, "javac unavailable"):
                    dispenser._compile(JAR, classes)
                with self.assertRaisesRegex(dispenser.DispenserGuiError, "java unavailable"):
                    dispenser._run_jvm(JAR, classes)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_nondeterministic_second_run_is_rejected(self):
        jar = dispenser.pinned_jar(JAR)
        with mock.patch.object(dispenser, "_compile", lambda jar, classes: None), \
                mock.patch.object(dispenser, "_run_jvm",
                                  side_effect=[fake_result(b"first\n", b""),
                                               fake_result(b"second\n", b"")]):
            with self.assertRaisesRegex(dispenser.DispenserGuiError, "different stdout"):
                dispenser.live_capture(jar)
        with mock.patch.object(dispenser, "_compile", lambda jar, classes: None), \
                mock.patch.object(dispenser, "_run_jvm",
                                  side_effect=[fake_result(b"same\n", b"a"),
                                               fake_result(b"same\n", b"b")]):
            with self.assertRaisesRegex(dispenser.DispenserGuiError, "different stderr"):
                dispenser.live_capture(jar)
        with mock.patch.object(dispenser, "_compile", lambda jar, classes: None), \
                mock.patch.object(dispenser, "_run_jvm",
                                  side_effect=[fake_result(b"same\n", b"boom\n", returncode=1),
                                               fake_result(b"same\n", b"boom\n", returncode=1)]):
            with self.assertRaisesRegex(dispenser.DispenserGuiError, "failed"):
                dispenser.live_capture(jar)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_live_round_trip_matches_committed_fixtures(self):
        manifest, documents = dispenser.check_live(JAR)
        self.assertEqual(documents["tile"], ("az", 9, "Trap"))
        self.assertEqual(len(documents["slots"]), 45)
        self.assertEqual(len(documents["behavior"]), 10)
        stored = fixture_manifest()
        for key in ("jar_sha256", "jar_size", "class_sha256", "resources",
                    "method_descriptors", "bytecode_evidence", "behavior",
                    "slot_formulas", "layout", "behavior_rows", "tile_row",
                    "runtime_oracle", "oracle_source_sha256"):
            self.assertEqual(manifest[key], stored[key], key)


if __name__ == "__main__":
    unittest.main()
