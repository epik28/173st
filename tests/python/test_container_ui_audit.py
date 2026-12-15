"""Integrity, guard and mutation tests for the container UI native audit (PRESENT-005-C01)."""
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
SCRIPT = ROOT / "tools/oracle/container_ui_audit.py"
spec = importlib.util.spec_from_file_location("container_ui_audit", SCRIPT)
containers = importlib.util.module_from_spec(spec)
spec.loader.exec_module(containers)
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
HAS_JAR = JAR.is_file()


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def fake_result(stdout, stderr, returncode=0):
    return types.SimpleNamespace(returncode=returncode, stdout=stdout, stderr=stderr)


def as_bytes(lines):
    return ("\n".join(lines) + "\n").encode("ascii")


def fixture_manifest():
    return json.loads((containers.FIXTURE / "audit.json").read_text("ascii"))


def fixture_stdout():
    """Rebuild the exact oracle stdout from the committed fixtures, without a JVM."""
    slots = (containers.FIXTURE / "slots.tsv").read_bytes()
    manifest = fixture_manifest()
    lines = ["#CONTAINER_UI_SCREEN 1 " + containers.JAR_SHA256,
             "#row screen xsize ysize rows allow_user_input"]
    for row in manifest["layout"]["screens"]:
        lines.append("\t".join(["screen"] + [str(value) for value in row]))
    return slots + as_bytes(lines)


class ContainerFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.slots = (containers.FIXTURE / "slots.tsv").read_bytes()
        cls.layout = (containers.FIXTURE / "layout.tsv").read_bytes()
        cls.audit = fixture_manifest()
        cls.stdout = fixture_stdout()
        cls.slots_bytes, cls.screen_bytes, cls.slots_rows, cls.screen_rows = \
            containers.parse_output(cls.stdout)

    def test_fixture_shape_and_pins(self):
        self.assertEqual(len(self.slots_rows), 108)
        self.assertEqual(sum(1 for key in self.slots_rows if key[0] == "chest"), 63)
        self.assertEqual(sum(1 for key in self.slots_rows if key[0] == "dispenser"), 45)
        self.assertEqual(self.screen_rows, {"hp": (176, 168, 3, 0), "gq": (176, 166, 0, 0)})
        formula = {(container, slot): (x, y)
                   for container, slot, x, y in containers.slot_formula_rows()}
        self.assertEqual(self.slots_rows, formula)
        self.assertEqual(self.slots_rows[("chest", 0)], (8, 18))
        self.assertEqual(self.slots_rows[("chest", 62)], (152, 143))
        self.assertEqual(self.slots_rows[("dispenser", 0)], (62, 17))
        self.assertEqual(self.slots_rows[("dispenser", 44)], (152, 142))

    def test_layout_is_exactly_the_pinned_rows(self):
        rows = containers.parse_layout(self.layout)
        self.assertEqual(len(rows), 9)
        self.assertEqual(rows, containers.expected_layout_rows())
        self.assertEqual(rows[:2], [("screen", "hp", 176, 168, 3, 0),
                                    ("screen", "gq", 176, 166, 0, 0)])
        self.assertEqual(rows[2], ("draw", "hp", "gui/container.png", 0, 0, 176, 71, 0, 0))
        self.assertEqual(rows[3], ("draw", "hp", "gui/container.png", 0, 126, 176, 96, 0, 71))
        self.assertEqual(rows[4], ("draw", "gq", "gui/trap.png", 0, 0, 176, 166, 0, 0))
        self.assertEqual(rows[5:], [
            ("title", "hp", "Chest", 8, 6, "tile_name"),
            ("title", "hp", "Inventory", 8, 74, "player_name"),
            ("title", "gq", "Dispenser", 60, 6, "constant"),
            ("title", "gq", "Inventory", 8, 72, "player_name"),
        ])

    def test_audit_manifest_pins(self):
        audit = self.audit
        self.assertEqual(audit["schema_version"], 1)
        self.assertEqual(audit["suite"], "container_ui")
        self.assertEqual(audit["task"], "PRESENT-005-C01")
        self.assertEqual(audit["jar_sha256"], containers.JAR_SHA256)
        self.assertEqual(audit["jar_size"], containers.JAR_SIZE)
        self.assertEqual(audit["jar_source"], containers.JAR_SOURCE)
        self.assertEqual(audit["class_sha256"], json.loads(json.dumps(containers.CLASS_HASHES)))
        self.assertEqual(audit["resources"], json.loads(json.dumps(containers.RESOURCES)))
        self.assertEqual(audit["source_file"], "SourceFile")
        self.assertEqual(audit["runtime_oracle"]["rows"],
                         {"chest_slots": 63, "dispenser_slots": 45,
                          "slots_total": 108, "screens": 2})
        self.assertEqual(audit["runtime_oracle"]["output_sha256"], checksum(self.stdout))
        self.assertEqual(audit["runtime_oracle"]["slots_sha256"], checksum(self.slots))
        self.assertIs(audit["runtime_oracle"]["outputs_identical"], True)
        self.assertEqual(audit["runtime_oracle"]["runs"], 2)
        self.assertEqual(audit["runtime_oracle"]["timeout_seconds"], 60)
        self.assertIn("ContainerUiOracle", audit["runtime_oracle"]["command"])
        self.assertIn("container_ui_audit.py", audit["verifier_command"])
        self.assertEqual(audit["slot_formulas"]["chest"]["row_count"], 3)
        self.assertEqual(audit["slot_formulas"]["chest"]["row_offset"], -18)
        self.assertEqual(audit["behavior"]["container_slots"], {"chest": 63, "dispenser": 45})
        self.assertEqual(audit["behavior"]["chest_screen"]["ysize"], 168)
        self.assertEqual(audit["behavior"]["dispenser_screen"]["ysize"], 166)
        self.assertEqual(audit["behavior"]["slot_hitbox"],
                         {"width": 18, "height": 18, "offset": -1,
                          "note": "[slot.b-1,slot.b+17) x [slot.c-1,slot.c+17), "
                                  "16px icon rect is not the hitbox"})
        self.assertEqual(audit["behavior"]["shift_keys"], [42, 54])
        self.assertEqual(audit["behavior"]["outside_panel_slot"], -999)
        self.assertEqual(audit["behavior"]["empty_slot"], -1)

    def test_method_descriptor_inventory_is_complete(self):
        expected = {
            ("id", "<init>", "(Ldw;)V"), ("id", "a", "(IIF)V"), ("id", "a", "(F)V"),
            ("id", "a", "(Lgp;)V"), ("id", "a", "(Lgp;II)Z"), ("id", "a", "(III)V"),
            ("id", "a", "(CI)V"),
            ("hp", "<init>", "(Llw;Llw;)V"), ("hp", "a", "(F)V"), ("hp", "k", "()V"),
            ("gq", "<init>", "(Lix;Laz;)V"), ("gq", "a", "(F)V"), ("gq", "k", "()V"),
            ("cd", "<init>", "(Llw;Llw;)V"), ("sh", "<init>", "(Llw;Laz;)V"),
            ("dw", "a", "(Lgp;)V"), ("lw", "a", "()I"),
            ("lw", "c", "()Ljava/lang/String;"), ("ub", "b", "(IIIIII)V"),
        }
        recorded = {(entry["class"], entry["name"], entry["descriptor"])
                    for entry in self.audit["method_descriptors"].values()}
        self.assertEqual(recorded, expected)

    def test_bytecode_evidence_keys_are_complete(self):
        self.assertEqual(set(self.audit["bytecode_evidence"]), set(containers.EVIDENCE))
        for label, (class_name, snippet) in containers.EVIDENCE.items():
            self.assertEqual(self.audit["bytecode_evidence"][label],
                             {"class": class_name, "snippet": snippet})
        self.assertGreaterEqual(len(self.audit["bytecode_evidence"]), 30)

    def test_provenance_names_the_pinned_jar_and_rows(self):
        text = (containers.FIXTURE / "provenance.md").read_text("ascii")
        self.assertIn(containers.JAR_SHA256, text)
        self.assertIn("63 chest rows and 45 dispenser rows", text)
        self.assertIn("No server JAR, world or save is read or written.", text)


class ContainerJarTests(unittest.TestCase):
    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_pinned_jar_class_and_resource_hashes(self):
        jar = containers.pinned_jar(JAR)
        self.assertEqual(containers.verify_classes(jar), containers.CLASS_HASHES)
        self.assertEqual(containers.source_files(jar),
                         {name: containers.SOURCE_FILE for name in containers.CLASS_NAMES})
        self.assertEqual(containers.resource_records(jar),
                         json.loads(json.dumps(containers.RESOURCES)))

    def test_wrong_jar_hash_and_size_are_rejected(self):
        data = JAR.read_bytes()
        with tempfile.TemporaryDirectory() as local:
            truncated = Path(local) / "truncated.jar"
            truncated.write_bytes(data[:-1])
            with self.assertRaisesRegex(containers.ContainerUiError, "size"):
                containers.pinned_jar(truncated)
            flipped = Path(local) / "flipped.jar"
            altered = bytearray(data)
            altered[len(altered) // 2] ^= 0xFF
            flipped.write_bytes(bytes(altered))
            with self.assertRaisesRegex(containers.ContainerUiError, "SHA-256"):
                containers.pinned_jar(flipped)
            with self.assertRaisesRegex(containers.ContainerUiError, "missing"):
                containers.pinned_jar(Path(local) / "absent.jar")

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_class_hash_is_rejected(self):
        with mock.patch.dict(containers.CLASS_HASHES, {"hp": "0" * 64}):
            with self.assertRaisesRegex(containers.ContainerUiError, "hp"):
                containers.verify_classes(JAR)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_resource_hash_bytes_or_dimensions_are_rejected(self):
        for name, field, value in (
                ("gui/container.png", "sha256", "0" * 64),
                ("gui/container.png", "bytes", 2794),
                ("gui/container.png", "width", 128),
                ("gui/container.png", "height", 128),
                ("gui/trap.png", "sha256", "0" * 64),
                ("gui/trap.png", "bytes", 2122),
                ("gui/trap.png", "width", 512)):
            altered = json.loads(json.dumps(containers.RESOURCES))
            altered[name][field] = value
            with mock.patch.dict(containers.RESOURCES, altered, clear=True):
                with self.assertRaises(containers.ContainerUiError):
                    containers.resource_records(JAR)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_altered_bytecode_evidence_is_rejected(self):
        jar = containers.pinned_jar(JAR)
        altered = dict(containers.EVIDENCE)
        altered["hp_size"] = ("hp", "sipush 222 istore_3 iload_3 bipush 109 isub")
        with mock.patch.dict(containers.EVIDENCE, altered):
            with self.assertRaisesRegex(containers.ContainerUiError, "hp_size"):
                containers.verify_bytecode(jar)
        altered = dict(containers.EVIDENCE)
        altered["id_key_close"] = ("id",
            "iload_2 iconst_1 if_icmpeq 22 iload_2 aload_0 "
            "getfield #38 // Field b:Lnet/minecraft/client/Minecraft; "
            "getfield #49 // Field net/minecraft/client/Minecraft.z:Lkv; "
            "getfield #45 // Field kv.r:Lqb; getfield #50 // Field qb.b:I if_icmpne 33")
        with mock.patch.dict(containers.EVIDENCE, altered):
            with self.assertRaisesRegex(containers.ContainerUiError, "id_key_close"):
                containers.verify_bytecode(jar)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_method_descriptor_is_rejected(self):
        jar = containers.pinned_jar(JAR)
        altered = dict(containers.METHOD_DESCRIPTORS)
        altered["hp_init"] = ("hp", "<init>", "(Llw;Llw;I)V")
        with mock.patch.dict(containers.METHOD_DESCRIPTORS, altered):
            with self.assertRaisesRegex(containers.ContainerUiError, "hp_init"):
                containers.verify_bytecode(jar)

    def test_missing_oracle_source_is_rejected(self):
        with mock.patch.object(containers, "ORACLE", Path("/nonexistent/ContainerUiOracle.java")):
            with self.assertRaisesRegex(containers.ContainerUiError, "missing oracle source"):
                containers.source_bytes()


class ContainerParsingTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.slots = (containers.FIXTURE / "slots.tsv").read_bytes()
        cls.layout = (containers.FIXTURE / "layout.tsv").read_bytes()

    def slot_lines(self):
        return self.slots.decode("ascii").splitlines()

    def layout_lines(self):
        return self.layout.decode("ascii").splitlines()

    # -------------------------------------------------------------- slots

    def test_malformed_slot_headers_are_rejected(self):
        lines = self.slot_lines()
        for index, value in ((0, "#CONTAINER_UI_SLOTS 2 " + containers.JAR_SHA256),
                             (0, "#CONTAINER_UI_SLOTS 1 " + "0" * 64),
                             (0, "#container_ui_slots 1 " + containers.JAR_SHA256),
                             (1, "#row container slot x"),
                             (1, "#row container index x y")):
            mutated = lines[:]
            mutated[index] = value
            with self.assertRaises(containers.ContainerUiError):
                containers.parse_slots(as_bytes(mutated))

    def test_missing_extra_duplicate_and_reordered_slot_rows_are_rejected(self):
        lines = self.slot_lines()
        cases = (
            lines[:-1],                                     # missing
            lines + [lines[2]],                             # extra
            lines[:3] + [lines[2]] + lines[3:],              # duplicate key
            lines[:2] + [lines[3], lines[2]] + lines[4:],    # reordered
            lines[:2] + [lines[2].replace("chest", "dispenser")] + lines[3:],  # wrong container
        )
        for mutated in cases:
            with self.assertRaises(containers.ContainerUiError):
                containers.parse_slots(as_bytes(mutated))

    def test_swapped_chest_and_dispenser_player_rows_are_rejected(self):
        lines = self.slot_lines()
        chest_main = 2 + 27
        dispenser_main = 2 + 63 + 9
        self.assertTrue(lines[chest_main].startswith("chest\t27\t"))
        self.assertTrue(lines[dispenser_main].startswith("dispenser\t9\t"))
        swapped = lines[:]
        swapped[chest_main], swapped[dispenser_main] = lines[dispenser_main], lines[chest_main]
        with self.assertRaises(containers.ContainerUiError):
            containers.parse_slots(as_bytes(swapped))
        fields = lines[chest_main].split("\t")
        for index, value in ((1, "00"), (2, "-1"), (3, "10001"), (2, "9")):
            changed = fields[:]
            changed[index] = value
            mutated = lines[:chest_main] + ["\t".join(changed)] + lines[chest_main + 1:]
            with self.assertRaises(containers.ContainerUiError):
                containers.parse_slots(as_bytes(mutated))

    # -------------------------------------------------------------- screen

    def screen_lines(self):
        return ["#CONTAINER_UI_SCREEN 1 " + containers.JAR_SHA256,
                "#row screen xsize ysize rows allow_user_input",
                "screen\thp\t176\t168\t3\t0",
                "screen\tgq\t176\t166\t0\t0"]

    def test_screen_header_and_count_are_strict(self):
        lines = self.screen_lines()
        for mutated in (lines[:1] + ["#row screen xsize ysize rows"] + lines[2:],
                        ["#CONTAINER_UI_SCREEN 2 " + containers.JAR_SHA256] + lines[1:],
                        lines[:-1],
                        lines + [lines[2]],
                        lines[:2] + [lines[3], lines[2]]):
            with self.assertRaises(containers.ContainerUiError):
                containers.parse_screen(as_bytes(mutated))

    def test_wrong_screen_xsize_ysize_or_rows_are_rejected(self):
        lines = self.screen_lines()
        for index, value in ((2, "175"), (3, "167"), (4, "4"), (5, "1"), (2, "0176")):
            fields = lines[2].split("\t")
            fields[index] = value
            mutated = lines[:2] + ["\t".join(fields)] + lines[3:]
            with self.assertRaises(containers.ContainerUiError):
                containers.parse_screen(as_bytes(mutated))
        fields = lines[3].split("\t")
        fields[3] = "167"
        with self.assertRaises(containers.ContainerUiError):
            containers.parse_screen(as_bytes(lines[:3] + ["\t".join(fields)]))

    def test_layout_headers_and_row_sets_are_strict(self):
        lines = self.layout_lines()
        for index, value in ((0, "#CONTAINER_UI_LAYOUT 2 " + containers.JAR_SHA256),
                             (0, "#CONTAINER_UI_LAYOUT 1 " + "0" * 64),
                             (1, "#row screen xsize ysize rows"),
                             (4, "#row draw screen texture u v w h dx"),
                             (8, "#row title screen text x y")):
            mutated = lines[:]
            mutated[index] = value
            with self.assertRaises(containers.ContainerUiError):
                containers.parse_layout(as_bytes(mutated))
        for mutated in (lines[:-1], lines + [lines[9]], lines[:3] + [lines[2]] + lines[3:]):
            with self.assertRaises(containers.ContainerUiError):
                containers.parse_layout(as_bytes(mutated))

    def test_wrong_draw_uv_or_offset_is_rejected(self):
        lines = self.layout_lines()
        for row_index, column, value in ((5, 3, "1"), (5, 4, "1"), (5, 5, "175"),
                                         (5, 6, "72"), (5, 7, "1"), (5, 8, "1"),
                                         (6, 4, "127"), (6, 6, "95"), (6, 8, "72"),
                                         (7, 3, "1"), (7, 6, "165")):
            fields = lines[row_index].split("\t")
            fields[column] = value
            mutated = lines[:row_index] + ["\t".join(fields)] + lines[row_index + 1:]
            with self.assertRaises(containers.ContainerUiError):
                containers.parse_layout(as_bytes(mutated))

    def test_wrong_title_anchor_is_rejected(self):
        lines = self.layout_lines()
        for row_index in (9, 10, 11, 12):
            for column, value in ((3, "9"), (4, "7")):
                fields = lines[row_index].split("\t")
                fields[column] = value
                mutated = lines[:row_index] + ["\t".join(fields)] + lines[row_index + 1:]
                with self.assertRaises(containers.ContainerUiError):
                    containers.parse_layout(as_bytes(mutated))
        fields = lines[10].split("\t")
        fields[2] = "Chest"
        with self.assertRaises(containers.ContainerUiError):
            containers.parse_layout(as_bytes(lines[:10] + ["\t".join(fields)] + lines[11:]))

    def test_output_section_split_is_strict(self):
        slots = (containers.FIXTURE / "slots.tsv").read_bytes()
        screen = self.screen_bytes()
        with self.assertRaisesRegex(containers.ContainerUiError, "exactly one"):
            containers.split_output(slots)
        with self.assertRaisesRegex(containers.ContainerUiError, "exactly one"):
            containers.split_output(slots + screen + screen)
        with self.assertRaisesRegex(containers.ContainerUiError, "slots header"):
            containers.split_output(screen + slots)
        self.assertEqual(containers.split_output(slots + screen), (slots, screen))

    def screen_bytes(self):
        return as_bytes(self.screen_lines())


class ContainerFixtureMutationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.stdout = fixture_stdout()
        cls.manifest = fixture_manifest()

    def setUp(self):
        self._temp = tempfile.TemporaryDirectory(prefix="container-ui-test-")
        self.target = Path(self._temp.name) / "container_ui"
        shutil.copytree(containers.FIXTURE, self.target)
        self._patch = mock.patch.object(containers, "FIXTURE", self.target)
        self._patch.start()

    def tearDown(self):
        self._patch.stop()
        self._temp.cleanup()

    def test_unmutated_copy_passes(self):
        containers.check_fixtures(self.manifest, self.stdout)

    def test_mutated_tsv_files_are_rejected(self):
        slots_lines = (self.target / "slots.tsv").read_text("ascii").splitlines()
        layout_lines = (self.target / "layout.tsv").read_text("ascii").splitlines()
        slot_fields = slots_lines[30].split("\t")
        slot_fields[3] = str(int(slot_fields[3]) + 1)
        draw_fields = layout_lines[5].split("\t")
        draw_fields[4] = "1"
        for name, mutated in (
                ("slots.tsv", as_bytes(slots_lines[:30] + ["\t".join(slot_fields)] + slots_lines[31:])),
                ("layout.tsv", as_bytes(layout_lines[:5] + ["\t".join(draw_fields)] + layout_lines[6:])),
                ("slots.tsv", as_bytes(slots_lines[:-1])),
                ("layout.tsv", as_bytes(layout_lines + [layout_lines[9]]))):
            path = self.target / name
            original = path.read_bytes()
            path.write_bytes(mutated)
            with self.assertRaises(containers.ContainerUiError):
                containers.check_fixtures(self.manifest, self.stdout)
            path.write_bytes(original)

    def test_mutated_audit_manifest_is_rejected(self):
        stored = json.loads((self.target / "audit.json").read_text("ascii"))
        for key, value in (
                ("jar_sha256", "0" * 64),
                ("jar_size", 1465374),
                ("class_sha256", dict(stored["class_sha256"], hp="0" * 64)),
                ("resources", json.loads(json.dumps(stored["resources"]))),
                ("bytecode_evidence", dict(stored["bytecode_evidence"])),
                ("behavior", dict(stored["behavior"])),
                ("slot_formulas", dict(stored["slot_formulas"])),
                ("layout", dict(stored["layout"]))):
            altered = json.loads(json.dumps(stored))
            if key == "resources":
                altered[key]["gui/container.png"]["width"] = 128
            elif key == "bytecode_evidence":
                altered[key]["hp_size"]["snippet"] = "sipush 222"
            elif key == "behavior":
                altered[key]["chest_screen"]["ysize"] = 167
            elif key == "slot_formulas":
                altered[key]["chest"]["row_offset"] = 0
            elif key == "layout":
                altered[key]["titles"][0][2] = 9
            else:
                altered[key] = value
            (self.target / "audit.json").write_text(json.dumps(altered))
            with self.assertRaises(containers.ContainerUiError):
                containers.check_fixtures(self.manifest, self.stdout)
        altered = json.loads(json.dumps(stored))
        altered["runtime_oracle"]["output_sha256"] = "0" * 64
        (self.target / "audit.json").write_text(json.dumps(altered))
        with self.assertRaises(containers.ContainerUiError):
            containers.check_fixtures(self.manifest, self.stdout)

    def test_mutated_provenance_is_rejected(self):
        path = self.target / "provenance.md"
        path.write_bytes(path.read_bytes().replace(b"ContainerUiOracle", b"ContainerOracle"))
        with self.assertRaises(containers.ContainerUiError):
            containers.check_fixtures(self.manifest, self.stdout)


class ContainerLiveProtocolTests(unittest.TestCase):
    def test_missing_jvm_and_javac_are_documented_errors(self):
        with tempfile.TemporaryDirectory() as local:
            classes = Path(local) / "classes"
            classes.mkdir()
            with mock.patch.object(containers.shutil, "which", return_value=None):
                with self.assertRaisesRegex(containers.ContainerUiError, "javac unavailable"):
                    containers._compile(JAR, classes)
                with self.assertRaisesRegex(containers.ContainerUiError, "java unavailable"):
                    containers._run_jvm(JAR, classes)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_nondeterministic_second_run_is_rejected(self):
        jar = containers.pinned_jar(JAR)
        with mock.patch.object(containers, "_compile", lambda jar, classes: None), \
                mock.patch.object(containers, "_run_jvm",
                                  side_effect=[fake_result(b"first\n", b""),
                                               fake_result(b"second\n", b"")]):
            with self.assertRaisesRegex(containers.ContainerUiError, "different stdout"):
                containers.live_capture(jar)
        with mock.patch.object(containers, "_compile", lambda jar, classes: None), \
                mock.patch.object(containers, "_run_jvm",
                                  side_effect=[fake_result(b"same\n", b"a"),
                                               fake_result(b"same\n", b"b")]):
            with self.assertRaisesRegex(containers.ContainerUiError, "different stderr"):
                containers.live_capture(jar)
        with mock.patch.object(containers, "_compile", lambda jar, classes: None), \
                mock.patch.object(containers, "_run_jvm",
                                  side_effect=[fake_result(b"same\n", b"boom\n", returncode=1),
                                               fake_result(b"same\n", b"boom\n", returncode=1)]):
            with self.assertRaisesRegex(containers.ContainerUiError, "failed"):
                containers.live_capture(jar)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_live_round_trip_matches_committed_fixtures(self):
        manifest, screen = containers.check_live(JAR)
        self.assertEqual(screen, {"hp": (176, 168, 3, 0), "gq": (176, 166, 0, 0)})
        stored = fixture_manifest()
        for key in ("jar_sha256", "jar_size", "class_sha256", "resources", "method_descriptors",
                    "bytecode_evidence", "behavior", "slot_formulas", "layout", "runtime_oracle",
                    "oracle_source_sha256"):
            self.assertEqual(manifest[key], stored[key], key)


if __name__ == "__main__":
    unittest.main()
