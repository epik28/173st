"""Integrity, guard and mutation tests for the video/controls native audit (PRESENT-012-C01)."""
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import tempfile
from unittest import mock
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "tools/oracle/video_controls_audit.py"
spec = importlib.util.spec_from_file_location("video_controls_audit", SCRIPT)
video_controls = importlib.util.module_from_spec(spec)
spec.loader.exec_module(video_controls)
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
HAS_JAR = JAR.is_file()
HAS_JAVAP = shutil.which("javap") is not None


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def as_bytes(lines):
    return ("\n".join(lines) + "\n").encode("ascii")


def fixture_manifest():
    return json.loads((video_controls.FIXTURE / "audit.json").read_text("ascii"))


def tables_from_manifest(manifest):
    """Rebuild the derivation tables from the committed manifest (no JAR needed)."""
    derived = manifest["derived"]
    return {
        "ht": {entry["name"]: dict(entry) for entry in derived["ht_table"]},
        "video_order": list(derived["video_order"]),
        "video_fields": dict(derived["video_fields"]),
        "video_defaults": dict(derived["video_defaults"]),
        "bindings": [dict(binding) for binding in derived["bindings"]],
        "save_order": list(derived["save_order"]),
        "scales": {key: list(value) for key, value in derived["scale_arrays"].items()},
        "geometry": dict(derived["geometry"]),
    }


class VideoControlsFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.manifest = fixture_manifest()
        cls.tables = tables_from_manifest(cls.manifest)
        cls.layout = (video_controls.FIXTURE / "layout.tsv").read_bytes()
        cls.settings = (video_controls.FIXTURE / "settings.tsv").read_bytes()
        cls.layout_rows = video_controls.parse_layout(cls.layout, cls.tables)
        cls.settings_rows = video_controls.parse_settings(cls.settings, cls.tables)

    def test_layout_shape_and_native_ids(self):
        self.assertEqual(len(self.layout_rows), 66)
        video = [row for row in self.layout_rows
                 if row[0] == "video" and row[1] == "320x240"]
        self.assertEqual([int(row[4]) for row in video], [10, 4, 11, 8, 6, 5, 12, 7])
        self.assertEqual([row[9] for row in video],
                         ["GRAPHICS", "RENDER_DISTANCE", "AMBIENT_OCCLUSION",
                          "FRAMERATE_LIMIT", "ANAGLYPH", "VIEW_BOBBING",
                          "GUI_SCALE", "ADVANCED_OPENGL"])
        # Every nj widget is an `ab` button: ht.a() is false for all eight.
        self.assertEqual({row[3] for row in video}, {"button"})
        self.assertEqual(video[0][5:9], ("5", "40", "150", "20"))
        self.assertEqual(video[3][5:9], ("165", "64", "150", "20"))
        controls = [row for row in self.layout_rows
                    if row[0] == "controls" and row[1] == "320x240"]
        self.assertEqual([int(row[4]) for row in controls], list(range(10)))
        self.assertEqual({row[7] for row in controls}, {"70"})
        self.assertEqual(controls[0][9:15],
                         ("key.forward", "W", "Forward", "81", "47"))
        self.assertEqual(controls[5][9:15],
                         ("key.sneak", "LSHIFT", "Sneak", "241", "95"))
        plain = [row for row in self.layout_rows
                 if row[0] == "plain" and row[1] == "320x240"]
        self.assertEqual([(row[2], row[3], row[4], row[5]) for row in plain],
                         [("video", "200", "60", "208"),
                          ("controls", "200", "60", "208")])
        titles = [row for row in self.layout_rows
                  if row[0] == "title" and row[1] == "320x240"]
        self.assertEqual([row[2:6] for row in titles],
                         [("video", "Video Settings", "160", "20"),
                          ("controls", "Controls", "160", "20")])

    def test_layout_scales_with_the_viewport(self):
        video = [row for row in self.layout_rows
                 if row[0] == "video" and row[1] == "854x480"]
        self.assertEqual(video[0][5:9], ("272", "80", "150", "20"))
        self.assertEqual(video[7][5:9], ("432", "152", "150", "20"))
        controls = [row for row in self.layout_rows
                    if row[0] == "controls" and row[1] == "854x480"]
        self.assertEqual(controls[1][5:9], ("432", "80", "70", "20"))
        self.assertEqual(controls[1][12:14], ("508", "87"))

    def test_settings_pins(self):
        self.assertEqual(len(self.settings_rows), 59)
        ht_rows = [row for row in self.settings_rows if row[0] == "ht"]
        self.assertEqual([row[2] for row in ht_rows],
                         self.manifest["derived"]["video_order"])
        self.assertEqual(ht_rows[0][1:3], ("10", "GRAPHICS"))
        self.assertEqual(ht_rows[2][1:3], ("11", "AMBIENT_OCCLUSION"))
        defaults = [row for row in self.settings_rows if row[0] == "video_default"]
        self.assertEqual(defaults[0][2:5], ("j", "1", "Graphics: Fancy"))
        self.assertEqual(defaults[3][2:5], ("i", "1", "Performance: Balanced"))
        cycles = [row for row in self.settings_rows if row[0] == "video_cycle"]
        self.assertEqual(cycles[1][3:6], ("1", "Render Distance: Far",
                                          "Render Distance: Normal"))
        self.assertEqual(cycles[3][3:6], ("2", "Performance: Balanced",
                                          "Performance: Power saver"))
        bindings = [row for row in self.settings_rows if row[0] == "key_binding"]
        self.assertEqual([row[3] for row in bindings],
                         ["key.forward", "key.left", "key.back", "key.right",
                          "key.jump", "key.sneak", "key.drop", "key.inventory",
                          "key.chat", "key.fog"])
        self.assertEqual([row[4] for row in bindings],
                         ["17", "30", "31", "32", "57", "42", "16", "18", "20", "33"])
        lines = [row[2] for row in self.settings_rows if row[0] == "options_default"]
        self.assertEqual(len(lines), 25)
        self.assertEqual(lines[0], "music:1.0")
        self.assertEqual(lines[9], "fpsLimit:1")
        self.assertEqual(lines[10], "difficulty:2")
        self.assertEqual(lines[15], "key_key.forward:17")
        self.assertEqual(lines[-1], "key_key.fog:33")

    def test_manifest_pins(self):
        audit = self.manifest
        self.assertEqual(audit["schema_version"], 1)
        self.assertEqual(audit["suite"], "video_controls")
        self.assertEqual(audit["task"], "PRESENT-012-C01")
        self.assertEqual(audit["jar_sha256"], video_controls.JAR_SHA256)
        self.assertEqual(audit["jar_size"], video_controls.JAR_SIZE)
        self.assertEqual(audit["class_sha256"],
                         json.loads(json.dumps(video_controls.CLASS_HASHES)))
        self.assertEqual(len(audit["class_sha256"]), 13)
        self.assertEqual(audit["resource_sha256"],
                         json.loads(json.dumps(video_controls.RESOURCE_HASHES)))
        self.assertEqual(audit["translation_keys"],
                         json.loads(json.dumps(video_controls.LANG_KEYS)))
        self.assertEqual(audit["derived"]["video_order"],
                         ["GRAPHICS", "RENDER_DISTANCE", "AMBIENT_OCCLUSION",
                          "FRAMERATE_LIMIT", "ANAGLYPH", "VIEW_BOBBING",
                          "GUI_SCALE", "ADVANCED_OPENGL"])
        self.assertEqual(audit["derived"]["video_defaults"],
                         {"GRAPHICS": 1, "RENDER_DISTANCE": 0, "AMBIENT_OCCLUSION": 1,
                          "FRAMERATE_LIMIT": 1, "ANAGLYPH": 0, "VIEW_BOBBING": 1,
                          "GUI_SCALE": 0, "ADVANCED_OPENGL": 0})
        self.assertEqual(audit["behavior"]["video_screen"]["reset"], "none")
        self.assertEqual(audit["behavior"]["controls_screen"]["reset"], "none")
        self.assertEqual(audit["behavior"]["controls_screen"]["click_done"],
                         "200: Minecraft.a(parent), no save")
        self.assertEqual(audit["documents"]["layout"]["sha256"], checksum(self.layout))
        self.assertEqual(audit["documents"]["settings"]["sha256"], checksum(self.settings))
        self.assertIn("video_controls_audit.py", audit["verifier_command"])

    def test_evidence_keys_are_complete(self):
        self.assertEqual(set(self.manifest["bytecode_evidence"]),
                         set(video_controls.EVIDENCE))
        for label, (class_name, snippet) in video_controls.EVIDENCE.items():
            self.assertEqual(self.manifest["bytecode_evidence"][label],
                             {"class": class_name, "snippet": snippet})
        self.assertGreaterEqual(len(video_controls.EVIDENCE), 30)

    def test_provenance_names_the_pinned_jar_and_the_bytecode_limits(self):
        text = (video_controls.FIXTURE / "provenance.md").read_text("ascii")
        self.assertIn(video_controls.JAR_SHA256, text)
        self.assertIn("66 rows", text)
        self.assertIn("59 rows", text)
        self.assertIn("javap", text)
        self.assertIn("LWJGL is absent", text)
        self.assertIn("No pixel parity", text)


class VideoControlsJarTests(unittest.TestCase):
    @unittest.skipUnless(HAS_JAR and HAS_JAVAP, "pinned client JAR or javap not present")
    def test_pinned_jar_class_and_resource_hashes(self):
        jar = video_controls.pinned_jar(JAR)
        self.assertEqual(video_controls.verify_classes(jar), video_controls.CLASS_HASHES)
        self.assertEqual(video_controls.verify_resources(jar),
                         video_controls.RESOURCE_HASHES)
        translations = video_controls.translation_table(jar)
        for key, value in video_controls.LANG_KEYS.items():
            self.assertEqual(translations.get(key), value, key)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_jar_hash_and_size_are_rejected(self):
        data = JAR.read_bytes()
        with tempfile.TemporaryDirectory() as local:
            truncated = Path(local) / "truncated.jar"
            truncated.write_bytes(data[:-1])
            with self.assertRaisesRegex(video_controls.VideoControlsError, "size"):
                video_controls.pinned_jar(truncated)
            flipped = Path(local) / "flipped.jar"
            altered = bytearray(data)
            altered[len(altered) // 2] ^= 0xFF
            flipped.write_bytes(bytes(altered))
            with self.assertRaisesRegex(video_controls.VideoControlsError, "SHA-256"):
                video_controls.pinned_jar(flipped)
            with self.assertRaisesRegex(video_controls.VideoControlsError, "missing"):
                video_controls.pinned_jar(Path(local) / "absent.jar")

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_class_hash_is_rejected(self):
        with mock.patch.dict(video_controls.CLASS_HASHES, {"nj": "0" * 64}):
            with self.assertRaisesRegex(video_controls.VideoControlsError, "nj"):
                video_controls.verify_classes(JAR)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_resource_hash_is_rejected(self):
        with mock.patch.dict(video_controls.RESOURCE_HASHES,
                             {"lang/en_US.lang": "0" * 64}):
            with self.assertRaisesRegex(video_controls.VideoControlsError, "resource"):
                video_controls.verify_resources(JAR)

    @unittest.skipUnless(HAS_JAR and HAS_JAVAP, "pinned client JAR or javap not present")
    def test_altered_bytecode_evidence_is_rejected(self):
        jar = video_controls.pinned_jar(JAR)
        altered = dict(video_controls.EVIDENCE)
        altered["nj_grid"] = ("nj", "sipush 154 isub iload_2 iconst_2 irem")
        with mock.patch.dict(video_controls.EVIDENCE, altered):
            with self.assertRaisesRegex(video_controls.VideoControlsError, "nj_grid"):
                video_controls.verify_bytecode(jar)
        altered = dict(video_controls.EVIDENCE)
        altered["up_done"] = ("up", "sipush 201")
        with mock.patch.dict(video_controls.EVIDENCE, altered):
            with self.assertRaisesRegex(video_controls.VideoControlsError, "up_done"):
                video_controls.verify_bytecode(jar)

    @unittest.skipUnless(HAS_JAR and HAS_JAVAP, "pinned client JAR or javap not present")
    def test_wrong_method_descriptor_is_rejected(self):
        jar = video_controls.pinned_jar(JAR)
        altered = dict(video_controls.METHOD_DESCRIPTORS)
        altered["up_key"] = ("up", "a", "(CI)Z")
        with mock.patch.dict(video_controls.METHOD_DESCRIPTORS, altered):
            with self.assertRaisesRegex(video_controls.VideoControlsError, "up_key"):
                video_controls.verify_bytecode(jar)

    @unittest.skipUnless(HAS_JAR and HAS_JAVAP, "pinned client JAR or javap not present")
    def test_derivation_rejects_a_mutated_native_order(self):
        jar = video_controls.pinned_jar(JAR)
        outputs = video_controls.verify_bytecode(jar)
        tables = video_controls.derive_tables(outputs)
        mutated = dict(tables, video_order=list(reversed(tables["video_order"])))
        manifest = video_controls.build_manifest(jar, mutated)
        with self.assertRaises(video_controls.VideoControlsError):
            video_controls.check_fixtures(manifest, mutated)

    @unittest.skipUnless(HAS_JAR and HAS_JAVAP, "pinned client JAR or javap not present")
    def test_full_check_matches_the_committed_fixtures(self):
        manifest = video_controls.check(JAR)
        self.assertEqual(manifest, fixture_manifest())


class VideoControlsParsingTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tables = tables_from_manifest(fixture_manifest())
        cls.layout = (video_controls.FIXTURE / "layout.tsv").read_bytes()
        cls.settings = (video_controls.FIXTURE / "settings.tsv").read_bytes()

    def lines(self, data):
        return data.decode("ascii").splitlines()

    def test_layout_headers_and_row_sets_are_strict(self):
        lines = self.lines(self.layout)
        for index, value in (
                (0, "#VIDEO_CONTROLS_LAYOUT 2 " + video_controls.JAR_SHA256),
                (0, "#VIDEO_CONTROLS_LAYOUT 1 " + "0" * 64),
                (1, "video\t320x240\t0\tbutton\t10\t6\t40\t150\t20\tGRAPHICS\tk\tGraphics: Fancy")):
            mutated = lines[:]
            mutated[index] = value
            with self.assertRaises(video_controls.VideoControlsError):
                video_controls.parse_layout(as_bytes(mutated), self.tables)
        for mutated in (lines[:-1],
                        lines + [lines[1]],
                        lines[:2] + [lines[3], lines[2]] + lines[4:]):
            with self.assertRaises(video_controls.VideoControlsError):
                video_controls.parse_layout(as_bytes(mutated), self.tables)

    def test_layout_single_field_mutations_are_rejected(self):
        lines = self.lines(self.layout)
        cases = ((1, "321x240"), (2, "00"), (3, "slider"), (4, "11"), (5, "6"),
                 (6, "41"), (7, "151"), (8, "21"), (9, "RENDER_DISTANCE"),
                 (10, "e"), (11, "Graphics: Fast"))
        for column, value in cases:
            fields = lines[1].split("\t")
            fields[column] = value
            mutated = lines[:1] + ["\t".join(fields)] + lines[2:]
            with self.assertRaises(video_controls.VideoControlsError):
                video_controls.parse_layout(as_bytes(mutated), self.tables)
        controls_index = next(i for i, line in enumerate(lines)
                              if line.startswith("controls\t320x240\t0\t"))
        fields = lines[controls_index].split("\t")
        fields[12] = "82"
        mutated = lines[:controls_index] + ["\t".join(fields)] + lines[controls_index + 1:]
        with self.assertRaises(video_controls.VideoControlsError):
            video_controls.parse_layout(as_bytes(mutated), self.tables)

    def test_settings_headers_and_rows_are_strict(self):
        lines = self.lines(self.settings)
        for index, value in (
                (0, "#VIDEO_CONTROLS_SETTINGS 2 " + video_controls.JAR_SHA256),
                (0, "#VIDEO_CONTROLS_SETTINGS 1 " + "0" * 64),
                (1, "ht\t10\tGRAPHICS\t1\t0\toptions.graphics")):
            mutated = lines[:]
            mutated[index] = value
            with self.assertRaises(video_controls.VideoControlsError):
                video_controls.parse_settings(as_bytes(mutated), self.tables)
        for mutated in (lines[:-1],
                        lines + [lines[1]],
                        lines[:2] + [lines[3], lines[2]] + lines[4:]):
            with self.assertRaises(video_controls.VideoControlsError):
                video_controls.parse_settings(as_bytes(mutated), self.tables)

    def test_settings_single_field_mutations_are_rejected(self):
        lines = self.lines(self.settings)
        cases = (
            ("ht\t10\t", 2, "RENDER_DISTANCE"),
            ("video_default\tGRAPHICS\t", 4, "Graphics: Fast"),
            ("video_cycle\tRENDER_DISTANCE\t", 3, "0"),
            ("key_binding\t0\t", 4, "31"),
            ("options_default\t0\t", 2, "music:0.5"),
        )
        for prefix, column, value in cases:
            index = next(i for i, line in enumerate(lines) if line.startswith(prefix))
            fields = lines[index].split("\t")
            fields[column] = value
            mutated = lines[:index] + ["\t".join(fields)] + lines[index + 1:]
            with self.assertRaises(video_controls.VideoControlsError):
                video_controls.parse_settings(as_bytes(mutated), self.tables)


class VideoControlsFixtureMutationTests(unittest.TestCase):
    def setUp(self):
        self.manifest = fixture_manifest()
        self.tables = tables_from_manifest(self.manifest)
        self._temp = tempfile.TemporaryDirectory(prefix="video-controls-test-")
        self.target = Path(self._temp.name) / "video_controls"
        shutil.copytree(video_controls.FIXTURE, self.target)
        self._patch = mock.patch.object(video_controls, "FIXTURE", self.target)
        self._patch.start()

    def tearDown(self):
        self._patch.stop()
        self._temp.cleanup()

    def test_unmutated_copy_passes(self):
        video_controls.check_fixtures(self.manifest, self.tables)

    def test_mutated_documents_are_rejected(self):
        layout = (self.target / "layout.tsv").read_text("ascii").splitlines()
        settings = (self.target / "settings.tsv").read_text("ascii").splitlines()
        rows = [line.split("\t") for line in layout]
        widget = next(i for i, row in enumerate(rows) if row[0] == "video")
        fields = rows[widget][:]
        fields[5] = str(int(fields[5]) + 1)
        for name, mutated in (
                ("layout.tsv", as_bytes(layout[:widget] + ["\t".join(fields)]
                                        + layout[widget + 1:])),
                ("layout.tsv", as_bytes(layout[:-1])),
                ("settings.tsv", as_bytes(settings[:-1]))):
            path = self.target / name
            original = path.read_bytes()
            path.write_bytes(mutated)
            with self.assertRaises(video_controls.VideoControlsError):
                video_controls.check_fixtures(self.manifest, self.tables)
            path.write_bytes(original)

    def test_mutated_audit_manifest_is_rejected(self):
        path = self.target / "audit.json"
        stored = json.loads(path.read_text("ascii"))
        for key, mutate in (
                ("jar_sha256", lambda value: "0" * 64),
                ("class_sha256", lambda value: dict(value, nj="0" * 64)),
                ("resource_sha256", lambda value: dict(value, **{"gui/gui.png": "0" * 64})),
                ("derived", lambda value: dict(value, video_order=value["video_order"][::-1])),
                ("behavior", lambda value: dict(value, video_screen=dict(value["video_screen"], reset="keys"))),
                ("documents", lambda value: dict(value, layout=dict(value["layout"], rows=65)))):
            altered = json.loads(json.dumps(stored))
            altered[key] = mutate(altered[key])
            path.write_text(json.dumps(altered))
            with self.assertRaises(video_controls.VideoControlsError):
                video_controls.check_fixtures(self.manifest, self.tables)
        path.write_text(json.dumps(stored))

    def test_mutated_provenance_is_rejected(self):
        path = self.target / "provenance.md"
        path.write_bytes(path.read_bytes().replace(b"bytecode", b"binary"))
        with self.assertRaises(video_controls.VideoControlsError):
            video_controls.check_fixtures(self.manifest, self.tables)


if __name__ == "__main__":
    unittest.main()
