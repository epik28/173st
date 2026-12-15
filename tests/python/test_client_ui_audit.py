"""Integrity, guard and mutation tests for the client UI native audit (CLIENT-UI-001-C01)."""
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
SCRIPT = ROOT / "tools/oracle/client_ui_audit.py"
spec = importlib.util.spec_from_file_location("client_ui_audit", SCRIPT)
client_ui = importlib.util.module_from_spec(spec)
spec.loader.exec_module(client_ui)
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
HAS_JAR = JAR.is_file()
HAS_JDK = shutil.which("javac") is not None and shutil.which("java") is not None


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def fake_result(stdout, stderr, returncode=0):
    return types.SimpleNamespace(returncode=returncode, stdout=stdout, stderr=stderr)


def as_bytes(lines):
    return ("\n".join(lines) + "\n").encode("ascii")


def fixture_stdout():
    """The exact oracle stdout, rebuilt from the three committed documents."""
    return b"".join((client_ui.FIXTURE / name).read_bytes()
                   for name in ("layout.tsv", "settings.tsv", "world_create.tsv"))


def fixture_manifest():
    return json.loads((client_ui.FIXTURE / "audit.json").read_text("ascii"))


class ClientUiFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.stdout = fixture_stdout()
        cls.manifest = fixture_manifest()
        (cls.layout, cls.settings, cls.world, cls.layout_rows, cls.settings_rows,
         cls.world_rows) = client_ui.parse_output(cls.stdout)

    def test_layout_shape_and_native_ids(self):
        self.assertEqual(len(self.layout_rows), 156)
        options = [row for row in self.layout_rows
                   if row[0] == "options" and row[1] == "320x240"]
        self.assertEqual([row[4] for row in options[:5]], ["0", "1", "2", "3", "9"])
        self.assertEqual([row[4] for row in options[5:]], ["101", "100", "200"])
        settings_widgets = options[:5]
        self.assertEqual([row[9] for row in settings_widgets],
                         ["MUSIC", "SOUND", "INVERT_MOUSE", "SENSITIVITY", "DIFFICULTY"])
        self.assertEqual([row[3] for row in settings_widgets],
                         ["slider", "slider", "button", "slider", "button"])
        self.assertEqual(settings_widgets[0][5:9], ("5", "40", "150", "20"))
        self.assertEqual(settings_widgets[3][5:9], ("165", "64", "150", "20"))
        # DIFFICULTY is the ht ordinal 9; the draft card's "(4)" is the loop index.
        self.assertEqual(settings_widgets[4][4], "9")
        self.assertEqual(settings_widgets[4][10], "9")
        video = [row for row in self.layout_rows if row[0] == "video"][:9]
        self.assertEqual([row[4] for row in video], ["10", "4", "11", "8", "6", "5", "12", "7", "200"])
        controls = [row for row in self.layout_rows if row[0] == "controls"][:11]
        self.assertEqual([row[4] for row in controls], [str(value) for value in range(10)] + ["200"])
        self.assertEqual({row[13] for row in controls[:10]}, {"stub_lwjgl"})
        self.assertEqual(controls[10][13], "native")
        pause = [row for row in self.layout_rows if row[0] == "pause"][:5]
        self.assertEqual([row[4] for row in pause], ["1", "4", "0", "5", "6"])
        self.assertEqual(self.layout.count(b"options_title"), 3)
        self.assertEqual(self.layout.count(b"bytecode_anchor"), 9)

    def test_world_create_layout_fields(self):
        fields = [row for row in self.layout_rows if row[0] == "world_create_field"][:2]
        self.assertEqual(fields[0][2:9], ("name", "60", "60", "200", "20", "32", "New World"))
        self.assertEqual(fields[1][2:9], ("seed", "60", "116", "200", "20", "0", ""))
        self.assertEqual({fields[0][9], fields[1][9]}, {"native"})
        widgets = [row for row in self.layout_rows if row[0] == "world_create"][:2]
        self.assertEqual([(row[4], row[7], row[8], row[12]) for row in widgets],
                         [("0", "200", "20", "Create New World"), ("1", "200", "20", "Cancel")])
        self.assertEqual(widgets[0][6], "168")  # h/4 + 108 at 320x240

    def test_settings_pins(self):
        self.assertEqual(len(self.settings_rows), 173)
        ht_rows = [row for row in self.settings_rows if row[0] == "ht"]
        self.assertEqual(len(ht_rows), 13)
        self.assertEqual([row[2] for row in ht_rows][:5],
                         ["MUSIC", "SOUND", "INVERT_MOUSE", "SENSITIVITY", "RENDER_DISTANCE"])
        self.assertEqual(ht_rows[9][2], "DIFFICULTY")
        labels = [row for row in self.settings_rows if row[0] == "label"]
        self.assertIn(("label", "SENSITIVITY", "variant_c", "bits:3f800000",
                       "Sensitivity: HYPERSPEED!!!"), labels)
        self.assertIn(("label", "MUSIC", "default", "-", "Music: 100%"), labels)
        saves = [row[2] for row in self.settings_rows if row[0] == "options_save"]
        self.assertEqual(len(saves), 25)
        self.assertEqual(saves[0], "music:0.75")
        self.assertEqual(saves[14], "lastServer:example.com")
        self.assertEqual(saves[15], "key_key.forward:17")
        defaults = [row[2] for row in self.settings_rows if row[0] == "options_default"]
        self.assertEqual(defaults[0], "music:1.0")
        self.assertEqual(defaults[14], "lastServer:")
        skipped = [row[1] for row in self.settings_rows if row[0] == "options_skipped"]
        self.assertEqual(skipped, ["Skipping bad option: viewDistance:abc",
                                   "Skipping bad option: music",
                                   "Skipping bad option: sound:"])
        roundtrip = [row for row in self.settings_rows if row[0] == "options_roundtrip"]
        self.assertEqual(len(roundtrip), 25)
        self.assertTrue(all(row[4] == "1" for row in roundtrip))

    def test_world_create_pins(self):
        self.assertEqual(len(self.world_rows), 67)
        fp = [row for row in self.world_rows if row[0] == "fp_char"]
        self.assertEqual([int(row[2]) for row in fp],
                         [47, 10, 13, 9, 0, 12, 96, 63, 42, 92, 60, 62, 124, 34, 58])
        self.assertEqual({row[4] for row in fp}, {"a_b"})
        collisions = [row for row in self.world_rows if row[0] == "folder_collision"]
        self.assertEqual([row[3] for row in collisions], ["World", "World-", "World--", "a_b-"])
        seeds = {row[1]: row[2] for row in self.world_rows if row[0] == "seed"}
        self.assertEqual(seeds["(empty)"], "random")
        self.assertEqual(seeds["'0'"], "random")
        self.assertEqual(seeds["'123'"], "123")
        self.assertEqual(seeds["'abc'"], "96354")
        self.assertEqual(seeds["' 123 '"], "31062094")
        level = {row[1]: row for row in self.world_rows if row[0] == "level_dat"}
        self.assertEqual(level["version"][2:], ("3", "int", "19132"))
        self.assertEqual(level["RandomSeed"][2:], ("4", "long", "1234"))
        self.assertEqual(level["LastPlayed"][4], "now")
        self.assertEqual(level["raining"][2:], ("1", "byte", "1"))
        self.assertEqual(level["LevelName"][2:], ("8", "string", "Test World"))
        readback = {row[1]: row[2] for row in self.world_rows if row[0] == "level_dat_readback"}
        self.assertEqual(readback["version"], "19132")
        self.assertEqual(readback["raining"], "true")
        self.assertEqual(readback["thundering"], "false")
        files = [row for row in self.world_rows if row[0] == "level_dat_file"]
        self.assertIn(("level_dat_file", "level.dat", "magic", "1f8b"), files)
        self.assertIn(("level_dat_file", "session.lock", "file", "8"), files)
        self.assertIn(("level_dat_file", "level.dat_old", "content", "OLD"), files)
        window = {row[1]: row[2] for row in self.world_rows if row[0] == "window"}
        self.assertEqual(window["frame_sites"], "1")
        self.assertEqual(window["frame_method"], "a(String,String,String)")

    def test_manifest_pins(self):
        audit = self.manifest
        self.assertEqual(audit["schema_version"], 1)
        self.assertEqual(audit["suite"], "client_ui")
        self.assertEqual(audit["task"], "CLIENT-UI-001-C01")
        self.assertEqual(audit["jar_sha256"], client_ui.JAR_SHA256)
        self.assertEqual(audit["jar_size"], client_ui.JAR_SIZE)
        self.assertEqual(audit["jar_source"], client_ui.JAR_SOURCE)
        self.assertEqual(audit["class_sha256"],
                         json.loads(json.dumps(client_ui.CLASS_HASHES)))
        self.assertEqual(len(audit["class_sha256"]), 31)
        self.assertEqual(audit["source_file"], "SourceFile")
        self.assertIs(audit["runtime_oracle"]["outputs_identical"], True)
        self.assertEqual(audit["runtime_oracle"]["runs"], 2)
        self.assertEqual(audit["runtime_oracle"]["timeout_seconds"], 60)
        self.assertEqual(audit["runtime_oracle"]["output_sha256"], checksum(self.stdout))
        self.assertEqual(audit["runtime_oracle"]["documents"]["layout"]["rows"], 156)
        self.assertEqual(audit["runtime_oracle"]["documents"]["settings"]["rows"], 173)
        self.assertEqual(audit["runtime_oracle"]["documents"]["world_create"]["rows"], 67)
        self.assertEqual(audit["runtime_oracle"]["documents"]["layout"]["sha256"],
                         checksum(self.layout))
        self.assertEqual(audit["behavior"]["options_screen"]["setting_ids"],
                         [0, 1, 2, 3, 9])
        self.assertEqual(audit["behavior"]["window"]["frame_construction_sites"], 1)
        self.assertEqual(audit["behavior"]["window"]["frame_holder"], "kq.a")
        self.assertEqual(audit["behavior"]["mouse_sensitivity"]["scale_bits"],
                         {"0.0": "3d83126f", "0.5": "3f800000", "1.0": "4083126f"})
        self.assertEqual(audit["world_create"]["level_dat_fields"], 13)
        self.assertIn("ClientUiOracle", audit["runtime_oracle"]["command"])
        self.assertIn("client_ui_audit.py", audit["verifier_command"])

    def test_descriptor_inventory_is_complete(self):
        expected = {
            ("co", "<init>", "(Lda;Lkv;)V"), ("co", "b", "()V"),
            ("co", "a", "(Lke;)V"), ("co", "a", "(IIF)V"),
            ("ht", "a", "()Z"), ("ht", "b", "()Z"), ("ht", "c", "()I"),
            ("ht", "d", "()Ljava/lang/String;"), ("ht", "a", "(I)Lht;"),
            ("kv", "<init>", "()V"), ("kv", "a", "()V"), ("kv", "b", "()V"),
            ("kv", "a", "(Lht;F)V"), ("kv", "a", "(Lht;I)V"), ("kv", "a", "(Lht;)F"),
            ("kv", "b", "(Lht;)Z"), ("kv", "c", "(Lht;)Ljava/lang/String;"),
            ("kv", "b", "(I)Ljava/lang/String;"),
            ("fj", "<init>", "(Lda;)V"), ("fj", "b", "()V"), ("fj", "a", "(Lke;)V"),
            ("fj", "a", "(Lnl;Ljava/lang/String;)Ljava/lang/String;"),
            ("fj", "a", "(CI)V"), ("fj", "a", "(III)V"), ("fj", "a", "(IIF)V"),
            ("fj", "j", "()V"),
            ("ro", "<init>", "(Lda;Lsj;IIIILjava/lang/String;)V"),
            ("ro", "a", "(I)V"), ("ro", "a", "()Ljava/lang/String;"),
            ("ke", "<init>", "(IIILjava/lang/String;)V"),
            ("ke", "<init>", "(IIIIILjava/lang/String;)V"),
            ("ab", "<init>", "(IIILht;Ljava/lang/String;)V"), ("ab", "a", "()Lht;"),
            ("vz", "<init>", "(IIILht;Ljava/lang/String;F)V"),
            ("vz", "c", "(Lnet/minecraft/client/Minecraft;II)Z"),
            ("da", "<init>", "()V"), ("da", "a", "(IIF)V"), ("da", "a", "(III)V"),
            ("oz", "<init>", "()V"), ("oz", "b", "()V"),
            ("nj", "<init>", "(Lda;Lkv;)V"), ("nj", "b", "()V"),
            ("up", "<init>", "(Lda;Lkv;)V"), ("up", "b", "()V"),
            ("up", "a", "(CI)V"),
            ("hi", "<init>", "(Ljava/io/File;)V"),
            ("hi", "a", "(Ljava/lang/String;Z)Lwt;"),
            ("mx", "<init>", "(Ljava/io/File;Ljava/lang/String;Z)V"),
            ("mx", "a", "(Lei;Ljava/util/List;)V"),
            ("fm", "<init>", "(Ljava/io/File;Ljava/lang/String;Z)V"),
            ("fm", "c", "()Lei;"), ("fm", "a", "(Lei;Ljava/util/List;)V"),
            ("ei", "<init>", "(JLjava/lang/String;)V"),
            ("ei", "a", "(Ljava/util/List;)Lnu;"),
            ("Minecraft", "a", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"),
            ("Minecraft", "a", "()V"), ("Minecraft", "a", "(Lfd;)V"),
            ("Minecraft", "a", "(Lda;)V"),
            ("Minecraft", "a", "(Ljava/lang/String;Ljava/lang/String;J)V"),
            ("px", "b", "(F)V"),
        }
        recorded = {(entry["class"], entry["name"], entry["descriptor"])
                    for entry in self.manifest["method_descriptors"].values()}
        self.assertEqual(recorded, expected)

    def test_evidence_keys_are_complete(self):
        self.assertEqual(set(self.manifest["bytecode_evidence"]), set(client_ui.EVIDENCE))
        for label, (class_name, snippet) in client_ui.EVIDENCE.items():
            self.assertEqual(self.manifest["bytecode_evidence"][label],
                             {"class": class_name, "snippet": snippet})
        self.assertGreaterEqual(len(self.manifest["bytecode_evidence"]), 50)
        self.assertEqual(set(self.manifest["negative_evidence"]),
                         set(client_ui.NEGATIVE_EVIDENCE))

    def test_provenance_names_the_pinned_jar_and_rows(self):
        text = (client_ui.FIXTURE / "provenance.md").read_text("ascii")
        self.assertIn(client_ui.JAR_SHA256, text)
        self.assertIn("156 rows", text)
        self.assertIn("173 rows", text)
        self.assertIn("67 rows", text)
        self.assertIn("Minecraft.a(String,String,String)", text)
        self.assertIn("No server JAR, user world or save is read or written", text)


class ClientUiJarTests(unittest.TestCase):
    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_pinned_jar_class_hashes_and_source_file(self):
        jar = client_ui.pinned_jar(JAR)
        self.assertEqual(client_ui.verify_classes(jar), client_ui.CLASS_HASHES)
        self.assertEqual(client_ui.source_files(jar),
                         {name: client_ui.SOURCE_FILE for name in client_ui.CLASS_NAMES})
        self.assertEqual(client_ui.frame_sites(jar), ["Minecraft", "kq"])

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_jar_hash_and_size_are_rejected(self):
        data = JAR.read_bytes()
        with tempfile.TemporaryDirectory() as local:
            truncated = Path(local) / "truncated.jar"
            truncated.write_bytes(data[:-1])
            with self.assertRaisesRegex(client_ui.ClientUiError, "size"):
                client_ui.pinned_jar(truncated)
            flipped = Path(local) / "flipped.jar"
            altered = bytearray(data)
            altered[len(altered) // 2] ^= 0xFF
            flipped.write_bytes(bytes(altered))
            with self.assertRaisesRegex(client_ui.ClientUiError, "SHA-256"):
                client_ui.pinned_jar(flipped)
            with self.assertRaisesRegex(client_ui.ClientUiError, "missing"):
                client_ui.pinned_jar(Path(local) / "absent.jar")

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_class_hash_is_rejected(self):
        with mock.patch.dict(client_ui.CLASS_HASHES, {"co": "0" * 64}):
            with self.assertRaisesRegex(client_ui.ClientUiError, "co"):
                client_ui.verify_classes(JAR)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_altered_bytecode_evidence_is_rejected(self):
        jar = client_ui.pinned_jar(JAR)
        altered = dict(client_ui.EVIDENCE)
        altered["co_position"] = ("co", "bipush 155 isub iload_2 iconst_2 irem sipush 161 imul iadd")
        with mock.patch.dict(client_ui.EVIDENCE, altered):
            with self.assertRaisesRegex(client_ui.ClientUiError, "co_position"):
                client_ui.verify_bytecode(jar)
        altered = dict(client_ui.EVIDENCE)
        altered["ht_difficulty"] = ("ht", "ldc #4 // String DIFFICULTY bipush 8")
        with mock.patch.dict(client_ui.EVIDENCE, altered):
            with self.assertRaisesRegex(client_ui.ClientUiError, "ht_difficulty"):
                client_ui.verify_bytecode(jar)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_method_descriptor_is_rejected(self):
        jar = client_ui.pinned_jar(JAR)
        altered = dict(client_ui.METHOD_DESCRIPTORS)
        altered["fj_folder"] = ("fj", "a", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;")
        with mock.patch.dict(client_ui.METHOD_DESCRIPTORS, altered):
            with self.assertRaisesRegex(client_ui.ClientUiError, "fj_folder"):
                client_ui.verify_bytecode(jar)

    def test_missing_oracle_source_is_rejected(self):
        with mock.patch.object(client_ui, "ORACLE", Path("/nonexistent/ClientUiOracle.java")):
            with self.assertRaisesRegex(client_ui.ClientUiError, "missing oracle source"):
                client_ui.oracle_sources()


class ClientUiParsingTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.layout = (client_ui.FIXTURE / "layout.tsv").read_bytes()
        cls.settings = (client_ui.FIXTURE / "settings.tsv").read_bytes()
        cls.world = (client_ui.FIXTURE / "world_create.tsv").read_bytes()

    def lines(self, data):
        return data.decode("ascii").splitlines()

    def test_layout_headers_and_row_sets_are_strict(self):
        lines = self.lines(self.layout)
        for index, value in (
                (0, "#CLIENT_UI_LAYOUT 2 " + client_ui.JAR_SHA256),
                (0, "#CLIENT_UI_LAYOUT 1 " + "0" * 64),
                (1, "optionsx\t320x240\t0\tslider\t0\t5\t40\t150\t20\tMUSIC\t0\t3f800000\tMusic: 100%\tnative")):
            mutated = lines[:]
            mutated[index] = value
            with self.assertRaises(client_ui.ClientUiError):
                client_ui.parse_layout(as_bytes(mutated))
        for mutated in (lines[:-1], lines + [lines[1]], lines[:2] + [lines[3], lines[2]] + lines[4:]):
            with self.assertRaises(client_ui.ClientUiError):
                client_ui.parse_layout(as_bytes(mutated))

    def test_layout_single_field_mutations_are_rejected(self):
        lines = self.lines(self.layout)
        # first options slider row: viewport index kind id x y w h setting ord bits label source
        cases = ((1, "321x240"), (2, "01"), (3, "plain"), (4, "1"), (5, "6"), (6, "41"),
                 (7, "151"), (8, "21"), (9, "SOUND"), (10, "1"), (11, "3F800000"),
                 (12, "Music: 99%"), (13, "stub_lwjgl"))
        for column, value in cases:
            fields = lines[1].split("\t")
            fields[column] = value
            mutated = lines[:1] + ["\t".join(fields)] + lines[2:]
            with self.assertRaises(client_ui.ClientUiError):
                client_ui.parse_layout(as_bytes(mutated))
        # the world-create name field maximum is 32
        field_index = next(i for i, line in enumerate(lines)
                           if line.startswith("world_create_field\t320x240\tname\t"))
        fields = lines[field_index].split("\t")
        fields[7] = "31"
        mutated = lines[:field_index] + ["\t".join(fields)] + lines[field_index + 1:]
        with self.assertRaises(client_ui.ClientUiError):
            client_ui.parse_layout(as_bytes(mutated))

    def test_settings_headers_and_rows_are_strict(self):
        lines = self.lines(self.settings)
        for index, value in ((0, "#CLIENT_UI_SETTINGS 2 " + client_ui.JAR_SHA256),
                             (0, "#CLIENT_UI_SETTINGS 1 " + "0" * 64),
                             (1, "ht\t0\tMUSIC\t0\t0\toptions.music")):
            mutated = lines[:]
            mutated[index] = value
            with self.assertRaises(client_ui.ClientUiError):
                client_ui.parse_settings(as_bytes(mutated))
        for mutated in (lines[:-1], lines + [lines[1]], lines[:2] + [lines[3], lines[2]] + lines[4:]):
            with self.assertRaises(client_ui.ClientUiError):
                client_ui.parse_settings(as_bytes(mutated))

    def test_settings_single_field_mutations_are_rejected(self):
        lines = self.lines(self.settings)
        label_index = next(i for i, line in enumerate(lines) if line.startswith("label\tMUSIC\tdefault"))
        for column, value in ((2, "binary"), (3, "bits:00000000"), (4, "Music: 99%")):
            fields = lines[label_index].split("\t")
            fields[column] = value
            mutated = lines[:label_index] + ["\t".join(fields)] + lines[label_index + 1:]
            with self.assertRaises(client_ui.ClientUiError):
                client_ui.parse_settings(as_bytes(mutated))
        save_index = next(i for i, line in enumerate(lines) if line.startswith("options_save\t0\t"))
        fields = lines[save_index].split("\t")
        fields[2] = "music:1.0"
        mutated = lines[:save_index] + ["\t".join(fields)] + lines[save_index + 1:]
        with self.assertRaises(client_ui.ClientUiError):
            client_ui.parse_settings(as_bytes(mutated))
        skipped_index = next(i for i, line in enumerate(lines) if line.startswith("options_skipped\t"))
        fields = lines[skipped_index].split("\t")
        fields[1] = "Skipping bad option: music:"
        mutated = lines[:skipped_index] + ["\t".join(fields)] + lines[skipped_index + 1:]
        with self.assertRaises(client_ui.ClientUiError):
            client_ui.parse_settings(as_bytes(mutated))

    def test_world_create_headers_and_rows_are_strict(self):
        lines = self.lines(self.world)
        for index, value in (
                (0, "#CLIENT_UI_WORLD_CREATE 2 " + client_ui.JAR_SHA256),
                (0, "#CLIENT_UI_WORLD_CREATE 1 " + "0" * 64),
                (1, "fp_char\t0\t48\t/\ta_b")):
            mutated = lines[:]
            mutated[index] = value
            with self.assertRaises(client_ui.ClientUiError):
                client_ui.parse_world_create(as_bytes(mutated))
        for mutated in (lines[:-1], lines + [lines[1]], lines[:2] + [lines[3], lines[2]] + lines[4:]):
            with self.assertRaises(client_ui.ClientUiError):
                client_ui.parse_world_create(as_bytes(mutated))

    def test_world_create_single_field_mutations_are_rejected(self):
        lines = self.lines(self.world)
        cases = (
            ("fp_char\t0\t", 3, "a_c"),
            ("seed\t'123'\t", 2, "124"),
            ("level_dat\tversion\t", 4, "19131"),
            ("level_dat\training\t", 2, "int"),
            ("folder_collision\tWorld\t", 3, "World+"),
            ("level_dat_file\tlevel.dat\tmagic\t", 3, "1f8c"),
        )
        for prefix, column, value in cases:
            index = next(i for i, line in enumerate(lines) if line.startswith(prefix))
            fields = lines[index].split("\t")
            fields[column] = value
            mutated = lines[:index] + ["\t".join(fields)] + lines[index + 1:]
            with self.assertRaises(client_ui.ClientUiError):
                client_ui.parse_world_create(as_bytes(mutated))

    def test_output_section_split_is_strict(self):
        layout = (client_ui.FIXTURE / "layout.tsv").read_bytes()
        settings = (client_ui.FIXTURE / "settings.tsv").read_bytes()
        world = (client_ui.FIXTURE / "world_create.tsv").read_bytes()
        with self.assertRaisesRegex(client_ui.ClientUiError, "missing"):
            client_ui.split_output(layout + settings)
        with self.assertRaisesRegex(client_ui.ClientUiError, "duplicate"):
            client_ui.split_output(layout + settings + settings + world)
        with self.assertRaisesRegex(client_ui.ClientUiError, "start"):
            client_ui.split_output(settings + layout + world)
        with self.assertRaisesRegex(client_ui.ClientUiError, "order"):
            client_ui.split_output(layout + world + settings)
        self.assertEqual(client_ui.split_output(layout + settings + world),
                         (layout, settings, world))


class ClientUiFixtureMutationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.stdout = fixture_stdout()
        cls.manifest = fixture_manifest()

    def setUp(self):
        self._temp = tempfile.TemporaryDirectory(prefix="client-ui-test-")
        self.target = Path(self._temp.name) / "client_ui"
        shutil.copytree(client_ui.FIXTURE, self.target)
        self._patch = mock.patch.object(client_ui, "FIXTURE", self.target)
        self._patch.start()

    def tearDown(self):
        self._patch.stop()
        self._temp.cleanup()

    def test_unmutated_copy_passes(self):
        client_ui.check_fixtures(client_ui.build_manifest(self.stdout), self.stdout)

    def test_mutated_documents_are_rejected(self):
        layout = (self.target / "layout.tsv").read_text("ascii").splitlines()
        settings = (self.target / "settings.tsv").read_text("ascii").splitlines()
        world = (self.target / "world_create.tsv").read_text("ascii").splitlines()
        layouts = [line.split("\t") for line in layout]
        widget = next(i for i, row in enumerate(layouts) if row[0] == "video" and row[3] == "button")
        fields = layouts[widget][:]
        fields[5] = str(int(fields[5]) + 1)
        for name, mutated in (
                ("layout.tsv", as_bytes(layout[:widget] + ["\t".join(fields)] + layout[widget + 1:])),
                ("layout.tsv", as_bytes(layout[:-1])),
                ("settings.tsv", as_bytes(settings[:-1])),
                ("world_create.tsv", as_bytes(world[:-1]))):
            path = self.target / name
            original = path.read_bytes()
            path.write_bytes(mutated)
            with self.assertRaises(client_ui.ClientUiError):
                client_ui.check_fixtures(client_ui.build_manifest(self.stdout), self.stdout)
            path.write_bytes(original)

    def test_mutated_audit_manifest_is_rejected(self):
        stored = json.loads((self.target / "audit.json").read_text("ascii"))
        for key, mutate in (
                ("jar_sha256", lambda value: "0" * 64),
                ("jar_size", lambda value: 1465374),
                ("class_sha256", lambda value: dict(value, co="0" * 64)),
                ("behavior", lambda value: dict(value, options_screen=dict(value["options_screen"], setting_ids=[0, 1, 2, 3, 4]))),
                ("runtime_oracle", lambda value: dict(value, output_sha256="0" * 64)),
                ("oracle_sources", lambda value: dict(value, **{"ClientUiOracle.java": "0" * 64})),
                ("layout", lambda value: dict(value, rows=155))):
            altered = json.loads(json.dumps(stored))
            altered[key] = mutate(altered[key])
            (self.target / "audit.json").write_text(json.dumps(altered))
            with self.assertRaises(client_ui.ClientUiError):
                client_ui.check_fixtures(self.manifest, self.stdout)
        (self.target / "audit.json").write_text(json.dumps(stored))

    def test_mutated_provenance_is_rejected(self):
        path = self.target / "provenance.md"
        path.write_bytes(path.read_bytes().replace(b"ClientUiOracle", b"ClientOracle"))
        with self.assertRaises(client_ui.ClientUiError):
            client_ui.check_fixtures(self.manifest, self.stdout)


class ClientUiLiveProtocolTests(unittest.TestCase):
    def test_missing_jvm_and_javac_are_documented_errors(self):
        with tempfile.TemporaryDirectory() as local:
            classes = Path(local) / "classes"
            classes.mkdir()
            with mock.patch.object(client_ui.shutil, "which", return_value=None):
                with self.assertRaisesRegex(client_ui.ClientUiError, "javac unavailable"):
                    client_ui._compile(JAR, classes)
                with self.assertRaisesRegex(client_ui.ClientUiError, "java unavailable"):
                    client_ui._run_jvm(JAR, classes)

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_nondeterministic_second_run_is_rejected(self):
        jar = client_ui.pinned_jar(JAR)
        with mock.patch.object(client_ui, "_compile", lambda jar, classes: None), \
                mock.patch.object(client_ui, "_run_jvm",
                                  side_effect=[fake_result(b"first\n", b""),
                                               fake_result(b"second\n", b"")]):
            with self.assertRaisesRegex(client_ui.ClientUiError, "different stdout"):
                client_ui.live_capture(jar)
        with mock.patch.object(client_ui, "_compile", lambda jar, classes: None), \
                mock.patch.object(client_ui, "_run_jvm",
                                  side_effect=[fake_result(b"same\n", b"a"),
                                               fake_result(b"same\n", b"b")]):
            with self.assertRaisesRegex(client_ui.ClientUiError, "different stderr"):
                client_ui.live_capture(jar)
        with mock.patch.object(client_ui, "_compile", lambda jar, classes: None), \
                mock.patch.object(client_ui, "_run_jvm",
                                  side_effect=[fake_result(b"same\n", b"boom\n", returncode=1),
                                               fake_result(b"same\n", b"boom\n", returncode=1)]):
            with self.assertRaisesRegex(client_ui.ClientUiError, "failed"):
                client_ui.live_capture(jar)

    @unittest.skipUnless(HAS_JAR and HAS_JDK, "pinned client JAR or JDK not present")
    def test_live_round_trip_matches_committed_fixtures(self):
        manifest = client_ui.check_live(JAR)
        stored = fixture_manifest()
        for key in ("class_sha256", "layout", "settings", "world_create", "behavior",
                    "runtime_oracle", "oracle_sources"):
            self.assertEqual(manifest[key], stored[key], key)


if __name__ == "__main__":
    unittest.main()
