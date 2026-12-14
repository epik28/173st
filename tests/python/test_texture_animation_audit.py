"""Integrity, guard and mutation tests for the texture-animation native oracle (PRESENT-001-C01)."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import tempfile
import types
from unittest import mock
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "tools/oracle/texture_animation_audit.py"
spec = importlib.util.spec_from_file_location("texture_animation_audit", SCRIPT)
texture = importlib.util.module_from_spec(spec)
spec.loader.exec_module(texture)
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
HAS_JAR = JAR.is_file()


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def fake_result(stdout, stderr, returncode=0):
    return types.SimpleNamespace(returncode=returncode, stdout=stdout, stderr=stderr)


def as_bytes(lines):
    return ("\n".join(lines) + "\n").encode("ascii")


class TextureAnimationFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.native = (texture.FIXTURE / "native.tsv").read_bytes()
        cls.frames = (texture.FIXTURE / "frames.tsv").read_bytes()
        cls.audit = json.loads((texture.FIXTURE / "audit.json").read_text("ascii"))
        cls.rows = texture.parse_native(cls.native)
        cls.images = texture.parse_frames(cls.frames, cls.rows)
        cls.stdout = cls.native + cls.frames
        cls._temp = tempfile.TemporaryDirectory(prefix="texture-animation-test-")
        cls.classes = Path(cls._temp.name) / "classes"
        cls.classes.mkdir()
        if HAS_JAR:
            texture._compile(texture.pinned_jar(JAR), cls.classes)

    @classmethod
    def tearDownClass(cls):
        cls._temp.cleanup()

    # -------------------------------------------------------------- pinned fixture shape

    def test_fixture_shape_and_pins(self):
        self.assertEqual(len(self.rows), 1152)
        self.assertEqual(len(self.images), 10)
        self.assertEqual(tuple(self.rows), texture.NATIVE_KEYS)
        self.assertEqual(tuple(self.images), texture.PINNED_FRAMES)
        for kind in texture.TYPES:
            icons = {self.rows[(kind, seed, frame)][0]
                     for seed in texture.SEEDS for frame in range(texture.FRAME_COUNT)}
            self.assertEqual(icons, {texture.PINNED_ICONS[kind]})
        self.assertEqual(checksum(self.native), self.audit["native_tsv_sha256"])
        self.assertEqual(checksum(self.frames), self.audit["frames_tsv_sha256"])
        self.assertEqual(checksum(self.stdout), self.audit["output_sha256"])
        self.assertEqual(texture.parse_output(self.stdout).rows, self.rows)

    def test_hs_replays_without_the_math_random_seed(self):
        for frame in range(texture.FRAME_COUNT):
            values = {self.rows[("hs", seed, frame)] for seed in texture.SEEDS}
            self.assertEqual(len(values), 1, "frame %d" % frame)
        texture.validate_semantics(texture.parse_output(self.stdout))

    def test_audit_manifest_pins(self):
        audit = self.audit
        self.assertEqual(audit["schema_version"], 1)
        self.assertEqual(audit["suite"], "texture_animation")
        self.assertEqual(audit["jar_sha256"], texture.JAR_SHA256)
        self.assertEqual(audit["jar_size"], texture.JAR_SIZE)
        self.assertEqual(audit["jar_source"], texture.JAR_SOURCE)
        self.assertEqual(audit["class_sha256"], texture.CLASS_HASHES)
        self.assertEqual(audit["source_file"], texture.SOURCE_FILE)
        self.assertEqual(set(audit["driver_facts"]), set(texture.DRIVER_FACTS))
        self.assertEqual(audit["scenario"]["types"], list(texture.TYPES))
        self.assertEqual(audit["scenario"]["seeds"], list(texture.SEEDS))
        self.assertEqual(audit["scenario"]["frames"], [0, texture.FRAME_COUNT - 1])
        self.assertEqual(audit["scenario"]["instances"], 18)
        self.assertEqual(audit["scenario"]["ticks"], 1152)
        self.assertEqual(audit["scenario"]["sd_icon_argument"], texture.SD_ICON_ARGUMENT)
        self.assertEqual(audit["scenario"]["hs_random_seed"], texture.HS_RANDOM_SEED)
        self.assertEqual(audit["pinned_icons"], texture.PINNED_ICONS)
        self.assertEqual(audit["pinned_full_frames"], [list(row) for row in texture.PINNED_FRAMES])
        self.assertEqual(audit["jvm"]["add_opens"], list(texture.ADD_OPENS))
        self.assertEqual(audit["jvm"]["runs"], 2)
        self.assertIs(audit["jvm"]["outputs_identical"], True)
        self.assertEqual(audit["row_counts"], {"native": 1152, "frames": 10, "types": 6,
                                               "seeds": 3, "frames_per_instance": 64})
        self.assertEqual(audit["seeding_recipe"]["seed_states"], texture.SEEDING_RECIPE["seed_states"])
        self.assertIn("--write", audit["capture_command"])
        self.assertEqual(set(audit["java_runtime"]), {"version", "vendor", "vm", "platform"})

    # -------------------------------------------------------------- JAR and classes

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_pinned_jar_and_class_hashes(self):
        jar = texture.pinned_jar(JAR)
        self.assertEqual(texture.verify_classes(jar), texture.CLASS_HASHES)
        self.assertEqual(texture.source_files(jar),
                         {name: texture.SOURCE_FILE for name in texture.CLASS_NAMES})

    def test_wrong_jar_hash_and_size_are_rejected(self):
        data = JAR.read_bytes()
        with tempfile.TemporaryDirectory() as local:
            truncated = Path(local) / "truncated.jar"
            truncated.write_bytes(data[:-1])
            with self.assertRaisesRegex(texture.TextureAnimationError, "size"):
                texture.pinned_jar(truncated)
            flipped = Path(local) / "flipped.jar"
            altered = bytearray(data)
            altered[len(altered) // 2] ^= 0xFF
            flipped.write_bytes(bytes(altered))
            with self.assertRaisesRegex(texture.TextureAnimationError, "SHA-256"):
                texture.pinned_jar(flipped)
            with self.assertRaisesRegex(texture.TextureAnimationError, "missing"):
                texture.pinned_jar(Path(local) / "absent.jar")

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_class_hash_is_rejected(self):
        with mock.patch.dict(texture.CLASS_HASHES, {"aw": "0" * 64}):
            with self.assertRaisesRegex(texture.TextureAnimationError, "aw"):
                texture.verify_classes(JAR)

    def test_missing_oracle_source_is_rejected(self):
        with mock.patch.object(texture, "SOURCE", Path("/nonexistent/TextureAnimationOracle.java")):
            with self.assertRaisesRegex(texture.TextureAnimationError, "missing oracle source"):
                texture.source_bytes()
            with self.assertRaisesRegex(texture.TextureAnimationError, "missing oracle source"):
                texture._compile(JAR, self.classes)

    # -------------------------------------------------------------- strict native parsing

    def native_lines(self):
        return self.native.decode("ascii").splitlines()

    def test_malformed_native_headers_are_rejected(self):
        lines = self.native_lines()
        for index, value in ((0, "#TEXTURE_ANIMATION_NATIVE 2 " + texture.JAR_SHA256),
                             (1, "#row type seed frame icon sha"),
                             (0, "#texture_animation_native 1 " + texture.JAR_SHA256)):
            mutated = lines[:]
            mutated[index] = value
            with self.assertRaises(texture.TextureAnimationError):
                texture.parse_native(as_bytes(mutated))

    def test_missing_extra_duplicate_and_reordered_rows_are_rejected(self):
        lines = self.native_lines()
        missing = lines[:-1]
        extra = lines + [lines[2]]
        duplicate = lines[:3] + [lines[2]] + lines[3:]
        reordered = lines[:2] + [lines[3], lines[2]] + lines[4:]
        for mutated in (missing, extra, duplicate, reordered):
            with self.assertRaises(texture.TextureAnimationError):
                texture.parse_native(as_bytes(mutated))

    def test_bad_fields_scenarios_and_icons_are_rejected(self):
        lines = self.native_lines()
        fields = lines[2].split("\t")
        cases = (
            (0, "zz"),      # unknown type
            (1, "2"),       # seed outside the audit scenario
            (1, "00"),      # noncanonical integer
            (2, "64"),      # frame outside the audit scenario
            (3, "238"),     # icon mismatch for cg
            (4, "F" * 64),  # uppercase SHA
            (4, "0" * 63),  # short SHA
        )
        for index, value in cases:
            changed = fields[:]
            changed[index] = value
            mutated = lines[:2] + ["\t".join(changed)] + lines[3:]
            with self.assertRaises(texture.TextureAnimationError):
                texture.parse_native(as_bytes(mutated))

    # -------------------------------------------------------------- strict frames parsing

    def frame_lines(self):
        return self.frames.decode("ascii").splitlines()

    def frames_error(self, lines):
        with self.assertRaises(texture.TextureAnimationError):
            texture.parse_frames(as_bytes(lines), self.rows)

    def test_bad_frame_rows_are_rejected(self):
        lines = self.frame_lines()
        fields = lines[2].split("\t")
        bad_hex = fields[:]
        bad_hex[3] = "g" + bad_hex[3][1:]
        short_hex = fields[:]
        short_hex[3] = short_hex[3][:-1]
        flipped = fields[:]
        flipped[3] = ("0" if flipped[3][0] != "0" else "1") + flipped[3][1:]
        unknown = fields[:]
        unknown[0] = "zz"
        not_pinned = fields[:]
        not_pinned[1], not_pinned[2] = "0", "0"
        for changed in (bad_hex, short_hex, flipped, unknown, not_pinned):
            self.frames_error(lines[:2] + ["\t".join(changed)] + lines[3:])
        self.frames_error(lines[:-1])
        self.frames_error(lines + [lines[2]])
        self.frames_error(lines[:3] + [lines[2]] + lines[3:])
        self.frames_error(lines[:2] + [lines[3], lines[2]] + lines[4:])

    def test_output_section_split_is_strict(self):
        with self.assertRaisesRegex(texture.TextureAnimationError, "frames header"):
            texture.split_output(self.native)
        doubled = self.native + self.frames + self.frames
        with self.assertRaisesRegex(texture.TextureAnimationError, "exactly one"):
            texture.split_output(doubled)
        self.assertEqual(texture.split_output(self.stdout), (self.native, self.frames))

    # -------------------------------------------------------------- audit line

    def audit_line(self):
        states = ",".join(seed + ":" + value for seed, value in texture.SEEDING_RECIPE["seed_states"].items())
        icons = ",".join(kind + ":" + str(texture.PINNED_ICONS[kind]) for kind in texture.TYPES)
        classes = "".join(name + ":" + texture.CLASS_HASHES[name] + "," for name in texture.CLASS_NAMES)
        return ("TEXTURE_ANIMATION_AUDIT\t1\tjar=%s\tjar_size=%d\tclasses=%s\tmethod_descriptors=%s"
                "\tguard_classes=%d\tbootstrap_bytes=28"
                "\tbootstrap_sha=0b280c253ec80f2690447bfc42cadac3ed78f1d388bdbe2d10b340c76daacc4e"
                "\tbootstrap_base64=MTYgYWNoaWV2ZW1lbnRzCjE1MSByZWNpcGVzCg=="
                "\ttypes=cg,if,hs,sd,vs,oh\tseeds=0,1,1234\tframes_per_instance=64\tinstances=18"
                "\tticks=1152\tsd_icon_argument=0\ths_random_seed=100\ticons=%s\tseed_states=%s"
                "\tseed_state_verified=18\toutput_sha256=%s\tjava_runtime=17\tjava_vendor=test"
                "\tjava_vm=test\tplatform=Linux/amd64"
                % (texture.JAR_SHA256, texture.JAR_SIZE, classes, texture.METHOD_DESCRIPTORS,
                   len(texture.CLASS_NAMES), icons, states, checksum(self.stdout))).encode("ascii")

    def test_audit_line_round_trip_and_mutations(self):
        base = self.audit_line()
        audit = texture.parse_audit(base + b"\n")
        texture.validate_audit(audit, self.stdout, JAR)
        mutations = (
            base.replace(b"jar=" + texture.JAR_SHA256.encode(), b"jar=" + b"0" * 64),
            base.replace(b"icons=cg:237", b"icons=cg:238"),
            base.replace(b"0:0005deece66d", b"0:0005deece66c"),
            base.replace(b"output_sha256=" + checksum(self.stdout).encode(), b"output_sha256=" + b"0" * 64),
            base + b"\tjar=duplicate",
            base.replace(b"\tjar_size=1465375", b""),
            base.replace(b"bootstrap_sha=0b28", b"bootstrap_sha=1b28"),
        )
        for mutated in mutations:
            with self.assertRaises(texture.TextureAnimationError):
                texture.validate_audit(texture.parse_audit(mutated + b"\n"), self.stdout, JAR)

    # -------------------------------------------------------------- fixture mutations

    def test_mutated_fixture_files_are_rejected(self):
        capture = texture.parse_output(self.stdout)
        manifest = json.loads(json.dumps(self.audit))
        with tempfile.TemporaryDirectory() as local:
            target = Path(local) / "fixture"
            shutil.copytree(texture.FIXTURE, target)
            with mock.patch.object(texture, "FIXTURE", target):
                texture.check_fixtures(manifest, capture)
                for name, mutated in (
                        ("native.tsv", self.native.replace(b"\t237\t", b"\t238\t", 1)),
                        ("frames.tsv", self.frames[:-2] + b"0\n")):
                    original = target.joinpath(name).read_bytes()
                    target.joinpath(name).write_bytes(mutated)
                    with self.assertRaises(texture.TextureAnimationError):
                        texture.check_fixtures(manifest, capture)
                    target.joinpath(name).write_bytes(original)
                stored = json.loads(target.joinpath("audit.json").read_text("ascii"))
                for key in ("native_tsv_sha256", "jar_sha256", "output_sha256"):
                    altered = json.loads(json.dumps(stored))
                    altered[key] = "0" * 64
                    target.joinpath("audit.json").write_text(json.dumps(altered))
                    with self.assertRaises(texture.TextureAnimationError):
                        texture.check_fixtures(manifest, capture)
                    target.joinpath("audit.json").write_text(json.dumps(stored))
                altered = json.loads(json.dumps(stored))
                altered["java_runtime"]["version"] = ""
                target.joinpath("audit.json").write_text(json.dumps(altered))
                with self.assertRaises(texture.TextureAnimationError):
                    texture.check_fixtures(manifest, capture)

    # -------------------------------------------------------------- live protocol guards

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_nondeterministic_second_run_is_rejected(self):
        with mock.patch.object(texture, "_compile", lambda jar, classes: None), \
                mock.patch.object(texture, "_run_jvm",
                                  side_effect=[fake_result(b"first\n", b""), fake_result(b"second\n", b"")]):
            with self.assertRaisesRegex(texture.TextureAnimationError, "different stdout"):
                texture.live_capture(texture.pinned_jar(JAR))
        with mock.patch.object(texture, "_compile", lambda jar, classes: None), \
                mock.patch.object(texture, "_run_jvm",
                                  side_effect=[fake_result(b"same\n", b"a"), fake_result(b"same\n", b"b")]):
            with self.assertRaisesRegex(texture.TextureAnimationError, "different audit"):
                texture.live_capture(texture.pinned_jar(JAR))

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_missing_add_opens_is_a_documented_error(self):
        jar = texture.pinned_jar(JAR)
        result = texture._run_jvm(jar, self.classes, add_opens=())
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"texture animation oracle requires --add-opens "
                      b"java.base/java.lang=ALL-UNNAMED --add-opens java.base/java.util=ALL-UNNAMED",
                      result.stderr)
        self.assertEqual(result.stdout, b"")


if __name__ == "__main__":
    unittest.main()
