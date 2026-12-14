"""Integrity, guard and mutation tests for the SoundPool native oracle (PRESENT-003-C01)."""
import hashlib
import importlib.util
import json
import shutil
import tempfile
import types
from pathlib import Path
from unittest import mock
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "tools/oracle/sound_pool_corpus.py"
spec = importlib.util.spec_from_file_location("sound_pool_corpus", SCRIPT)
sound = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sound)
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
HAS_JAR = JAR.is_file()


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def fake_result(stdout, stderr, returncode=0):
    return types.SimpleNamespace(returncode=returncode, stdout=stdout, stderr=stderr)


def as_bytes(lines):
    return ("\n".join(lines) + "\n").encode("ascii")


class SoundPoolFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.native = (sound.FIXTURE / "native.tsv").read_bytes()
        cls.manifest = json.loads((sound.FIXTURE / "audit.json").read_text("ascii"))
        cls.capture = sound.parse_output(cls.native)
        cls.rows = cls.capture.rows
        cls._temp = tempfile.TemporaryDirectory(prefix="sound-pool-test-")
        cls.classes = Path(cls._temp.name) / "classes"
        cls.classes.mkdir()
        if HAS_JAR:
            sound._compile(sound.pinned_jar(JAR), cls.classes)

    @classmethod
    def tearDownClass(cls):
        cls._temp.cleanup()

    # -------------------------------------------------------------- pinned fixture shape

    def test_fixture_shape_and_pins(self):
        self.assertEqual(len(self.rows), 69)
        self.assertEqual(sound.row_counts(self.rows),
                         {"total": 69, "norm": 14, "reject": 3, "no_strip": 1,
                          "probe": 3, "select": 24, "global": 24})
        self.assertEqual(sound.validate_map_sizes(self.rows), sound.EXPECTED_MAP_SIZES)
        self.assertEqual([row.input for row in self.rows if row.kind == "norm"],
                         list(sound.FILES))
        self.assertEqual(checksum(self.native), self.manifest["native_tsv_sha256"])
        self.assertEqual(checksum(self.native), self.manifest["output_sha256"])
        self.assertEqual(sound.parse_native(self.native), self.rows)

    def test_selection_sequences_depend_on_the_seed(self):
        for kind in ("select", "global"):
            sequences = {}
            for row in self.rows:
                if row.kind == kind:
                    sequences.setdefault(int(row.seed), []).append(row.output)
            self.assertEqual(set(sequences), set(sound.SEEDS))
            self.assertGreater(len({tuple(value) for value in sequences.values()}), 1, kind)

    def test_manifest_pins(self):
        manifest = self.manifest
        self.assertEqual(manifest["schema_version"], 1)
        self.assertEqual(manifest["suite"], "sound_pool")
        self.assertEqual(manifest["jar_sha256"], sound.JAR_SHA256)
        self.assertEqual(manifest["jar_size"], sound.JAR_SIZE)
        self.assertEqual(manifest["jar_source"], sound.JAR_SOURCE)
        self.assertEqual(manifest["class_sha256"], sound.CLASS_HASHES)
        self.assertEqual(manifest["source_file"], sound.SOURCE_FILE)
        self.assertEqual(manifest["method_descriptors"], sound.METHOD_DESCRIPTORS)
        self.assertEqual(manifest["registration_order"], list(sound.FILES))
        self.assertEqual(manifest["rejected_names"], list(sound.REJECTS))
        self.assertEqual(manifest["no_strip_file"], sound.NO_STRIP_FILE)
        self.assertEqual(manifest["select_key"], sound.SELECT_KEY)
        self.assertEqual(manifest["absent_key"], sound.ABSENT_KEY)
        self.assertEqual(manifest["map_sizes"], sound.EXPECTED_MAP_SIZES)
        self.assertEqual(manifest["scenario"]["seeds"], list(sound.SEEDS))
        self.assertEqual(manifest["scenario"]["calls_per_block"], sound.CALLS)
        self.assertEqual(manifest["scenario"]["next_int_calls"], 48)
        self.assertEqual(manifest["jvm"]["runs"], 2)
        self.assertIs(manifest["jvm"]["outputs_identical"], True)
        self.assertEqual(manifest["jvm"]["add_opens"], [])
        self.assertEqual(manifest["bootstrap"]["bytes"], 0)
        self.assertEqual(manifest["bootstrap"]["base64"], "")
        self.assertEqual(manifest["oracle_source_sha256"], checksum(sound.SOURCE.read_bytes()))
        self.assertIn("--live --write", manifest["capture_command"])
        self.assertEqual(set(manifest["java_runtime"]), {"version", "vendor", "vm", "platform"})
        sound.validate_manifest(manifest, self.native)

    # -------------------------------------------------------------- JAR and classes

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_pinned_jar_and_class_hashes(self):
        jar = sound.pinned_jar(JAR)
        self.assertEqual(sound.verify_classes(jar), sound.CLASS_HASHES)
        self.assertEqual(sound.source_files(jar),
                         {name: sound.SOURCE_FILE for name in sound.CLASS_NAMES})

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_jar_hash_and_size_are_rejected(self):
        data = JAR.read_bytes()
        with tempfile.TemporaryDirectory() as local:
            truncated = Path(local) / "truncated.jar"
            truncated.write_bytes(data[:-1])
            with self.assertRaisesRegex(sound.SoundPoolError, "size"):
                sound.pinned_jar(truncated)
            flipped = Path(local) / "flipped.jar"
            altered = bytearray(data)
            altered[len(altered) // 2] ^= 0xFF
            flipped.write_bytes(bytes(altered))
            with self.assertRaisesRegex(sound.SoundPoolError, "SHA-256"):
                sound.pinned_jar(flipped)
            with self.assertRaisesRegex(sound.SoundPoolError, "missing"):
                sound.pinned_jar(Path(local) / "absent.jar")

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_class_hash_is_rejected(self):
        for name in sound.CLASS_NAMES:
            with mock.patch.dict(sound.CLASS_HASHES, {name: "0" * 64}):
                with self.assertRaisesRegex(sound.SoundPoolError, name):
                    sound.verify_classes(JAR)

    def test_missing_oracle_source_is_rejected(self):
        with mock.patch.object(sound, "SOURCE", Path("/nonexistent/SoundPoolOracle.java")):
            with self.assertRaisesRegex(sound.SoundPoolError, "missing oracle source"):
                sound.source_bytes()
            with self.assertRaisesRegex(sound.SoundPoolError, "missing oracle source"):
                sound._compile(JAR, self.classes)

    # -------------------------------------------------------------- strict native parsing

    def native_lines(self):
        return self.native.decode("ascii").splitlines()

    def test_malformed_native_headers_are_rejected(self):
        lines = self.native_lines()
        for index, value in ((0, "#SOUND_POOL_NATIVE 2 " + sound.JAR_SHA256),
                             (1, "#row kind input seed call output normalized"),
                             (0, "#sound_pool_native 1 " + sound.JAR_SHA256)):
            mutated = lines[:]
            mutated[index] = value
            with self.assertRaises(sound.SoundPoolError):
                sound.parse_native(as_bytes(mutated))

    def test_missing_extra_duplicate_and_reordered_rows_are_rejected(self):
        lines = self.native_lines()
        missing = lines[:-1]
        extra = lines + [lines[2]]
        duplicate = lines[:3] + [lines[2]] + lines[3:]
        reordered = lines[:2] + [lines[3], lines[2]] + lines[4:]
        for mutated in (missing, extra, duplicate, reordered):
            with self.assertRaises(sound.SoundPoolError):
                sound.parse_native(as_bytes(mutated))

    def test_every_single_field_mutation_is_rejected(self):
        lines = self.native_lines()
        for index in range(2, len(lines)):
            fields = lines[index].split("\t")
            for column in range(len(fields)):
                changed = fields[:]
                changed[column] = "999999"
                mutated = lines[:index] + ["\t".join(changed)] + lines[index + 1:]
                with self.assertRaises(sound.SoundPoolError,
                                       msg="row %d column %d" % (index + 1, column)):
                    sound.parse_native(as_bytes(mutated))

    def test_seed_independent_selection_sequence_is_rejected(self):
        lines = self.native_lines()
        seed_zero = [line for line in lines if line.startswith("select\tsound.mob.pig.say\t0\t")]
        mutated = []
        index = 0
        for line in lines:
            if line.startswith("select\tsound.mob.pig.say\t1\t"):
                fields = seed_zero[index].split("\t")
                fields[2], fields[3] = "1", str(index)
                mutated.append("\t".join(fields))
                index += 1
            else:
                mutated.append(line)
        with self.assertRaisesRegex(sound.SoundPoolError, "do not depend on the seed"):
            sound.parse_native(as_bytes(mutated))

    # -------------------------------------------------------------- audit line

    def audit_line(self):
        classes = "".join(name + ":" + sound.CLASS_HASHES[name] + "," for name in sound.CLASS_NAMES)
        return ("SOUND_POOL_AUDIT\t1\tjar=%s\tjar_size=%d\tclasses=%s\tmethod_descriptors=%s"
                "\tguard_classes=%d\tbootstrap_bytes=0\tbootstrap_sha=%s\tbootstrap_base64="
                "\tfiles=%d\trejected_names=%d\tregistrations=%d\tmap_keys=%d\tmap_sizes=%s"
                "\tseeds=0,1,1234\tcalls_per_block=%d\tselect_calls=%d\tglobal_calls=%d"
                "\tnext_int_calls=%d\tshadow_verified=%d\tnull_results=3\tprobe_rows=3"
                "\treject_rows=%d\tno_strip_rows=1\toutput_sha256=%s\tjava_runtime=17"
                "\tjava_vendor=test\tjava_vm=test\tplatform=Linux/amd64"
                % (sound.JAR_SHA256, sound.JAR_SIZE, classes, sound.METHOD_DESCRIPTORS,
                   len(sound.CLASS_NAMES), checksum(b""), len(sound.FILES), len(sound.REJECTS),
                   len(sound.REGISTRATION_ORDER), len(sound.EXPECTED_MAP_SIZES),
                   sound.map_sizes_text(), sound.CALLS, len(sound.SEEDS) * sound.CALLS,
                   len(sound.SEEDS) * sound.CALLS, 2 * len(sound.SEEDS) * sound.CALLS,
                   2 * len(sound.SEEDS) * sound.CALLS, len(sound.REJECTS),
                   checksum(self.native))).encode("ascii")

    def test_audit_line_round_trip_and_mutations(self):
        base = self.audit_line()
        audit = sound.parse_audit(base + b"\n")
        sound.validate_audit(audit, self.native)
        mutations = (
            base.replace(b"jar=" + sound.JAR_SHA256.encode(), b"jar=" + b"0" * 64),
            base.replace(b"sound.mob.pig.say:4", b"sound.mob.pig.say:3"),
            base.replace(b"shadow_verified=48", b"shadow_verified=47"),
            base.replace(b"output_sha256=" + checksum(self.native).encode(),
                         b"output_sha256=" + b"0" * 64),
            base + b"\tjar=duplicate",
            base.replace(b"\tjar_size=1465375", b""),
            base.replace(b"bootstrap_sha=" + checksum(b"").encode()[:8],
                         b"bootstrap_sha=0" + checksum(b"").encode()[1:8]),
        )
        for mutated in mutations:
            with self.assertRaises(sound.SoundPoolError):
                sound.validate_audit(sound.parse_audit(mutated + b"\n"), self.native)

    # -------------------------------------------------------------- fixture mutations

    def test_mutated_fixture_files_are_rejected(self):
        manifest = json.loads(json.dumps(self.manifest))
        with tempfile.TemporaryDirectory() as local:
            target = Path(local) / "fixture"
            shutil.copytree(sound.FIXTURE, target)
            with mock.patch.object(sound, "FIXTURE", target):
                sound.check_fixtures(manifest, self.capture)
                native = target.joinpath("native.tsv").read_bytes()
                target.joinpath("native.tsv").write_bytes(
                    native.replace(b"sound.mob.pig.say1x", b"sound.mob.pig.say1y", 1))
                with self.assertRaises(sound.SoundPoolError):
                    sound.check_fixtures(manifest, self.capture)
                target.joinpath("native.tsv").write_bytes(native)
                stored = json.loads(target.joinpath("audit.json").read_text("ascii"))
                for key in ("native_tsv_sha256", "jar_sha256", "output_sha256", "map_sizes"):
                    altered = json.loads(json.dumps(stored))
                    altered[key] = "0" * 64
                    target.joinpath("audit.json").write_text(json.dumps(altered))
                    with self.assertRaises(sound.SoundPoolError):
                        sound.check_fixtures(manifest, self.capture)
                    target.joinpath("audit.json").write_text(json.dumps(stored))
                provenance = target.joinpath("provenance.md").read_bytes()
                target.joinpath("provenance.md").write_bytes(provenance + b"mutated\n")
                with self.assertRaises(sound.SoundPoolError):
                    sound.check_fixtures(manifest, self.capture)

    # -------------------------------------------------------------- live protocol guards

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_nondeterministic_second_run_is_rejected(self):
        with mock.patch.object(sound, "_compile", lambda jar, classes: None), \
                mock.patch.object(sound, "_run_jvm",
                                  side_effect=[fake_result(b"first\n", b""), fake_result(b"second\n", b"")]):
            with self.assertRaisesRegex(sound.SoundPoolError, "different stdout"):
                sound.live_capture(sound.pinned_jar(JAR))
        with mock.patch.object(sound, "_compile", lambda jar, classes: None), \
                mock.patch.object(sound, "_run_jvm",
                                  side_effect=[fake_result(b"same\n", b"a"), fake_result(b"same\n", b"b")]):
            with self.assertRaisesRegex(sound.SoundPoolError, "different audit"):
                sound.live_capture(sound.pinned_jar(JAR))

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_failed_jvm_and_empty_output_are_rejected(self):
        for result, message in ((fake_result(b"", b"boom", 1), "failed"),
                                (fake_result(b"", b"", 0), "no output")):
            with mock.patch.object(sound, "_compile", lambda jar, classes: None), \
                    mock.patch.object(sound, "_run_jvm", side_effect=[result, result]):
                with self.assertRaisesRegex(sound.SoundPoolError, message):
                    sound.live_capture(sound.pinned_jar(JAR))

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_write_does_not_touch_fixtures_when_capture_fails(self):
        before = {path.name: path.read_bytes() for path in sound.FIXTURE.iterdir()}
        with mock.patch.object(sound, "live_capture",
                               side_effect=sound.SoundPoolError("two JVM runs produced different stdout")):
            with self.assertRaises(sound.SoundPoolError):
                sound.write_fixtures(jar=JAR)
        after = {path.name: path.read_bytes() for path in sound.FIXTURE.iterdir()}
        self.assertEqual(before, after)


if __name__ == "__main__":
    unittest.main()
