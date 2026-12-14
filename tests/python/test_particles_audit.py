"""Integrity, guard and mutation tests for the particle native oracle (PRESENT-002-C01)."""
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
SCRIPT = ROOT / "tools/oracle/particles_audit.py"
spec = importlib.util.spec_from_file_location("particles_audit", SCRIPT)
particles = importlib.util.module_from_spec(spec)
spec.loader.exec_module(particles)
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
HAS_JAR = JAR.is_file()


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def fake_result(stdout, stderr, returncode=0):
    return types.SimpleNamespace(returncode=returncode, stdout=stdout, stderr=stderr)


def as_bytes(lines):
    return ("\n".join(lines) + "\n").encode("ascii")


class ParticleFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.native = (particles.FIXTURE / "native.tsv").read_bytes()
        cls.spawn = (particles.FIXTURE / "spawn.tsv").read_bytes()
        cls.render = (particles.FIXTURE / "render.tsv").read_bytes()
        cls.audit = json.loads((particles.FIXTURE / "audit.json").read_text("ascii"))
        cls.native_rows = particles.parse_native(cls.native)
        cls.spawn_rows = particles.parse_spawn(cls.spawn)
        cls.render_rows = particles.parse_render(cls.render)
        cls.stdout = cls.native + cls.spawn + cls.render
        cls._temp = tempfile.TemporaryDirectory(prefix="particles-test-")
        cls.classes = Path(cls._temp.name) / "classes"
        cls.classes.mkdir()
        if HAS_JAR:
            particles._compile(particles.pinned_jar(JAR), cls.classes)

    @classmethod
    def tearDownClass(cls):
        cls._temp.cleanup()

    # -------------------------------------------------------------- pinned fixture shape

    def test_fixture_shape_and_pins(self):
        self.assertEqual(len(self.native_rows), 808)
        self.assertEqual(len(self.spawn_rows), 192)
        self.assertEqual(len(self.render_rows), 8)
        self.assertEqual(tuple(self.native_rows), particles.NATIVE_KEYS)
        self.assertEqual(tuple(self.render_rows), particles.RENDER_KEYS)
        for block in particles.SPAWN_BLOCKS:
            rows = [key for key in self.spawn_rows if key[0] == block]
            self.assertEqual(rows, [(block, index) for index in range(64)])
            for key in rows:
                self.assertEqual(self.spawn_rows[key][3], "1")
        for key in particles.RENDER_KEYS:
            row = self.render_rows[key]
            self.assertEqual(int(row[2]), particles.RENDER_INT_COUNT)
            self.assertEqual(len(row[3]), particles.RENDER_INT_COUNT * 8)
        self.assertEqual(checksum(self.native), self.audit["native_tsv_sha256"])
        self.assertEqual(checksum(self.spawn), self.audit["spawn_tsv_sha256"])
        self.assertEqual(checksum(self.render), self.audit["render_tsv_sha256"])
        self.assertEqual(checksum(self.stdout), self.audit["output_sha256"])
        capture = particles.parse_output(self.stdout)
        self.assertEqual(capture.native_rows, self.native_rows)
        self.assertEqual(capture.spawn_rows, self.spawn_rows)
        self.assertEqual(capture.render_rows, self.render_rows)

    def test_dead_particles_keep_ticking(self):
        for kind in particles.TYPES:
            for seed in particles.SEEDS:
                dead = [int(self.native_rows[(kind, seed, tick)][13])
                        for tick in range(particles.TICKS + 1)]
                first = dead.index(1)
                self.assertLess(first, particles.TICKS)
                self.assertEqual(dead[-1], 1)
                self.assertEqual(dead, sorted(dead))

    def test_audit_manifest_pins(self):
        audit = self.audit
        self.assertEqual(audit["schema_version"], 1)
        self.assertEqual(audit["suite"], "particles")
        self.assertEqual(audit["jar_sha256"], particles.JAR_SHA256)
        self.assertEqual(audit["jar_size"], particles.JAR_SIZE)
        self.assertEqual(audit["jar_source"], particles.JAR_SOURCE)
        self.assertEqual(audit["class_sha256"], particles.CLASS_HASHES)
        self.assertEqual(audit["source_file"], particles.SOURCE_FILE)
        self.assertEqual(set(audit["driver_facts"]), set(particles.DRIVER_FACTS))
        self.assertEqual(audit["driver_facts"]["sn_bs_descriptor"], "Ljava/util/Random;")
        self.assertIn("offset 228", audit["driver_facts"]["sn_init_b_call"])
        self.assertEqual(set(audit["subclass_inventory"]["direct"]),
                         set(particles.DIRECT_SUBCLASSES))
        self.assertEqual(len(audit["subclass_inventory"]["direct"]), 15)
        self.assertEqual(audit["subclass_inventory"]["indirect"],
                         {"sy": {"extends": "xd", "constructors": ["(Lfd;DDDDDD)V"]}})
        self.assertEqual(audit["scenario"]["types"], list(particles.TYPES))
        self.assertEqual(audit["scenario"]["seeds"], list(particles.SEEDS))
        self.assertEqual(audit["scenario"]["spawn_blocks"], list(particles.SPAWN_BLOCKS))
        self.assertEqual(audit["scenario"]["spawn_per_block"], 64)
        self.assertEqual(audit["scenario"]["spawn_layer"], 1)
        self.assertEqual(audit["scenario"]["render_ticks"], [0, 5])
        self.assertEqual(audit["jvm"]["add_opens"], list(particles.ADD_OPENS))
        self.assertEqual(audit["jvm"]["runs"], 2)
        self.assertIs(audit["jvm"]["outputs_identical"], True)
        self.assertEqual(audit["row_counts"], {"native": 808, "spawn": 192, "render": 8,
                                              "scenarios": 8, "ticks_per_instance": 100})
        self.assertEqual(audit["exclusions"]["spawn"], ["max_age", "c", "d", "g"])
        self.assertEqual(audit["seeding_recipe"]["math_random"]["seed_states"],
                         particles.SEED_STATES)
        self.assertEqual(audit["seeding_recipe"]["particle_random"]["seed_states"],
                         particles.SEED_STATES)
        self.assertEqual(len(audit["stub_overrides"]), 8)
        self.assertIn("--write", audit["capture_command"])
        self.assertEqual(set(audit["java_runtime"]), {"version", "vendor", "vm", "platform"})

    # -------------------------------------------------------------- JAR and classes

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_pinned_jar_and_class_hashes(self):
        jar = particles.pinned_jar(JAR)
        self.assertEqual(particles.verify_classes(jar), particles.CLASS_HASHES)
        self.assertEqual(particles.source_files(jar),
                         {name: particles.SOURCE_FILE for name in particles.CLASS_NAMES})

    def test_wrong_jar_hash_and_size_are_rejected(self):
        data = JAR.read_bytes()
        with tempfile.TemporaryDirectory() as local:
            truncated = Path(local) / "truncated.jar"
            truncated.write_bytes(data[:-1])
            with self.assertRaisesRegex(particles.ParticleError, "size"):
                particles.pinned_jar(truncated)
            flipped = Path(local) / "flipped.jar"
            altered = bytearray(data)
            altered[len(altered) // 2] ^= 0xFF
            flipped.write_bytes(bytes(altered))
            with self.assertRaisesRegex(particles.ParticleError, "SHA-256"):
                particles.pinned_jar(flipped)
            with self.assertRaisesRegex(particles.ParticleError, "missing"):
                particles.pinned_jar(Path(local) / "absent.jar")

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_wrong_class_hash_is_rejected(self):
        with mock.patch.dict(particles.CLASS_HASHES, {"xw": "0" * 64}):
            with self.assertRaisesRegex(particles.ParticleError, "xw"):
                particles.verify_classes(JAR)

    def test_missing_oracle_source_is_rejected(self):
        with mock.patch.object(particles, "SOURCE", Path("/nonexistent/ParticleOracle.java")):
            with self.assertRaisesRegex(particles.ParticleError, "missing oracle source"):
                particles.source_bytes()
            with self.assertRaisesRegex(particles.ParticleError, "missing oracle source"):
                particles._compile(JAR, self.classes)

    # -------------------------------------------------------------- strict native parsing

    def native_lines(self):
        return self.native.decode("ascii").splitlines()

    def test_malformed_native_headers_are_rejected(self):
        lines = self.native_lines()
        for index, value in ((0, "#PARTICLES_NATIVE 2 " + particles.JAR_SHA256),
                             (1, "#scenario type seed posx"),
                             (10, "#row type seed tick posx"),
                             (0, "#particles_native 1 " + particles.JAR_SHA256)):
            mutated = lines[:]
            mutated[index] = value
            with self.assertRaises(particles.ParticleError):
                particles.parse_native(as_bytes(mutated))

    def test_missing_extra_duplicate_and_reordered_tick_rows_are_rejected(self):
        lines = self.native_lines()
        missing = lines[:-1]
        extra = lines + [lines[11]]
        duplicate = lines[:12] + [lines[11]] + lines[12:]
        reordered = lines[:11] + [lines[12], lines[11]] + lines[13:]
        for mutated in (missing, extra, duplicate, reordered):
            with self.assertRaises(particles.ParticleError):
                particles.parse_native(as_bytes(mutated))

    def test_bad_native_fields_are_rejected(self):
        lines = self.native_lines()
        fields = lines[11].split("\t")
        cases = (
            (0, "zz"),                           # unknown type
            (1, "1"),                            # seed outside the audit scenario
            (1, "00"),                           # noncanonical integer
            (2, "101"),                          # tick outside the audit scenario
            (2, "00"),                           # noncanonical tick
            (3, "3fe000000000000"),               # short f64
            (4, "40502000000000000"),             # long f64
            (5, "3FB999999999999A"),              # uppercase f64
            (12, "2"),                           # boolean not 0/1
            (13, "true"),                        # boolean not 0/1
            (14, "07"),                          # noncanonical tex
            (15, "-1"),                          # age outside domain
            (17, "400c588"),                     # short f32
        )
        for index, value in cases:
            changed = fields[:]
            changed[index] = value
            mutated = lines[:11] + ["\t".join(changed)] + lines[12:]
            with self.assertRaises(particles.ParticleError):
                particles.parse_native(as_bytes(mutated))

    def test_scenario_pins_are_rejected_when_mutated(self):
        lines = self.native_lines()
        fields = lines[2].split("\t")
        for index, value in ((2, particles.f64(0.25)), (5, particles.f64(0.25)),
                             (8, "1"), (9, "3f800000")):
            changed = fields[:]
            changed[index] = value
            mutated = lines[:2] + ["\t".join(changed)] + lines[3:]
            with self.assertRaises(particles.ParticleError):
                particles.parse_native(as_bytes(mutated))

    # -------------------------------------------------------------- strict spawn parsing

    def spawn_lines(self):
        return self.spawn.decode("ascii").splitlines()

    def spawn_error(self, lines):
        with self.assertRaises(particles.ParticleError):
            particles.parse_spawn(as_bytes(lines))

    def test_spawn_headers_and_excluded_columns_are_rejected(self):
        lines = self.spawn_lines()
        for index, value in ((0, "#PARTICLES_SPAWN 2 " + particles.JAR_SHA256),
                             (1, "#excluded c,d,g"),
                             (2, "#row block meta index layer posx posy posz velx vely velz "
                                 "tex gravity red green blue age max_age"),
                             (2, "#row block meta index layer posx posy posz velx vely velz "
                                 "tex gravity red green blue age c"),
                             (2, "#row block meta index layer posx posy posz velx vely velz "
                                 "tex gravity red green blue age d"),
                             (2, "#row block meta index layer posx posy posz velx vely velz "
                                 "tex gravity red green blue age g")):
            mutated = lines[:]
            mutated[index] = value
            self.spawn_error(mutated)

    def test_spawn_counts_order_and_layer_are_rejected(self):
        lines = self.spawn_lines()
        self.spawn_error(lines[:-1])
        self.spawn_error(lines + [lines[3]])
        fields = lines[3].split("\t")
        wrong_layer = fields[:]
        wrong_layer[3] = "0"
        wrong_index = fields[:]
        wrong_index[2] = "1"
        wrong_block = fields[:]
        wrong_block[0] = "4"
        outside = fields[:]
        outside[4] = particles.f64(9.5)
        bad_hex = fields[:]
        bad_hex[7] = bad_hex[7].upper()
        noncanonical = fields[:]
        noncanonical[15] = "00"
        for changed in (wrong_layer, wrong_index, wrong_block, outside, bad_hex, noncanonical):
            self.spawn_error(lines[:3] + ["\t".join(changed)] + lines[4:])

    # -------------------------------------------------------------- strict render parsing

    def render_lines(self):
        return self.render.decode("ascii").splitlines()

    def render_error(self, lines):
        with self.assertRaises(particles.ParticleError):
            particles.parse_render(as_bytes(lines))

    def test_render_headers_and_setup_are_rejected(self):
        lines = self.render_lines()
        for index, value in ((0, "#PARTICLES_RENDER 2 " + particles.JAR_SHA256),
                             (1, lines[1].replace("partial=0.5", "partial=0.25")),
                             (1, lines[1].replace("l=12.5", "l=12.25")),
                             (2, "#row type tick int_count ints")):
            mutated = lines[:]
            mutated[index] = value
            self.render_error(mutated)

    def test_render_counts_and_buffers_are_rejected(self):
        lines = self.render_lines()
        self.render_error(lines[:-1])
        self.render_error(lines + [lines[3]])
        self.render_error(lines[:3] + [lines[4], lines[3]] + lines[5:])
        self.render_error(lines[:3] + [lines[3]] + lines[3:])
        fields = lines[3].split("\t")
        cases = (
            (2, "47"),                                  # int count mismatch
            (2, "048"),                                 # noncanonical int
            (3, fields[3][:-2]),                         # short buffer
            (3, fields[3] + "00"),                       # long buffer
            (3, fields[3].upper()),                      # uppercase hex
            (3, "g" + fields[3][1:]),                    # not hex
            (0, "zz"),                                  # unknown type
            (1, "3"),                                   # tick outside the audit scenario
        )
        for index, value in cases:
            changed = fields[:]
            changed[index] = value
            self.render_error(lines[:3] + ["\t".join(changed)] + lines[4:])

    def test_output_section_split_is_strict(self):
        with self.assertRaisesRegex(particles.ParticleError, "spawn header"):
            particles.split_output(self.native)
        with self.assertRaisesRegex(particles.ParticleError, "render header"):
            particles.split_output(self.native + self.spawn)
        doubled = self.native + self.spawn + self.render + self.render
        with self.assertRaisesRegex(particles.ParticleError, "exactly one"):
            particles.split_output(doubled)
        self.assertEqual(particles.split_output(self.stdout), (self.native, self.spawn, self.render))

    # -------------------------------------------------------------- audit line

    def audit_line(self):
        states = ",".join(seed + ":" + value for seed, value in particles.SEED_STATES.items())
        classes = "".join(name + ":" + particles.CLASS_HASHES[name] + "," for name in particles.CLASS_NAMES)
        return ("PARTICLES_AUDIT\t1\tjar=%s\tjar_size=%d\tclasses=%s\tguard_classes=%d"
                "\tbootstrap_bytes=28"
                "\tbootstrap_sha=0b280c253ec80f2690447bfc42cadac3ed78f1d388bdbe2d10b340c76daacc4e"
                "\tbootstrap_base64=MTYgYWNoaWV2ZW1lbnRzCjE1MSByZWNpcGVzCg=="
                "\ttypes=xn,qu,gy,qm\tseeds=0,1234\tticks_per_instance=100\tseeded_particles=16"
                "\tnative_ticks=800\trender_ticks_executed=20\tstub_declared_methods=8"
                "\tspawn_blocks=1,4,79\tspawn_per_block=64\trender_ticks=0,5"
                "\tmath_states=%s\tbs_states=%s"
                "\tstub_overrides=a(sn,eq):List;a(III)I;f(III):ln;e(III)I;a(IIIIII):Z;i(III):Z;c(III):F;a(IIII):F"
                "\toutput_sha256=%s\tjava_runtime=17\tjava_vendor=test\tjava_vm=test"
                "\tplatform=Linux/amd64"
                % (particles.JAR_SHA256, particles.JAR_SIZE, classes, len(particles.CLASS_NAMES),
                   states, states, checksum(self.stdout))).encode("ascii")

    def test_audit_line_round_trip_and_mutations(self):
        base = self.audit_line()
        audit = particles.parse_audit(base + b"\n")
        particles.validate_audit(audit, self.stdout, JAR)
        mutations = (
            base.replace(b"jar=" + particles.JAR_SHA256.encode(), b"jar=" + b"0" * 64),
            base.replace(b"types=xn,qu,gy,qm", b"types=xn,qu,gy"),
            base.replace(b"0:0005deece66d", b"0:0005deece66c"),
            base.replace(b"seeded_particles=16", b"seeded_particles=15"),
            base.replace(b"native_ticks=800", b"native_ticks=799"),
            base.replace(b"render_ticks_executed=20", b"render_ticks_executed=21"),
            base.replace(b"stub_declared_methods=8", b"stub_declared_methods=7"),
            base.replace(b"spawn_per_block=64", b"spawn_per_block=63"),
            base.replace(b"output_sha256=" + checksum(self.stdout).encode(), b"output_sha256=" + b"0" * 64),
            base.replace(b"i(III):Z", b"i(III)I"),
            base + b"\tjar=duplicate",
            base.replace(b"\tguard_classes=26", b""),
            base.replace(b"bootstrap_sha=0b28", b"bootstrap_sha=1b28"),
        )
        for mutated in mutations:
            with self.assertRaises(particles.ParticleError):
                particles.validate_audit(particles.parse_audit(mutated + b"\n"), self.stdout, JAR)

    # -------------------------------------------------------------- fixture mutations

    def test_mutated_fixture_files_are_rejected(self):
        capture = particles.parse_output(self.stdout)
        manifest = json.loads(json.dumps(self.audit))
        with tempfile.TemporaryDirectory() as local:
            target = Path(local) / "fixture"
            shutil.copytree(particles.FIXTURE, target)
            with mock.patch.object(particles, "FIXTURE", target):
                particles.check_fixtures(manifest, capture)
                spawn_lines = self.spawn.decode("ascii").splitlines()
                spawn_fields = spawn_lines[3].split("\t")
                spawn_fields[11] = ("0" if spawn_fields[11][0] != "0" else "1") + spawn_fields[11][1:]
                render_lines = self.render.decode("ascii").splitlines()
                render_fields = render_lines[3].split("\t")
                render_fields[3] = ("0" if render_fields[3][0] != "0" else "1") + render_fields[3][1:]
                for name, mutated in (
                        ("native.tsv", self.native.replace(b"\t3fe0000000000000\t",
                                                         b"\t3fe0000000000001\t", 1)),
                        ("spawn.tsv", as_bytes(spawn_lines[:3] + ["\t".join(spawn_fields)] + spawn_lines[4:])),
                        ("render.tsv", as_bytes(render_lines[:3] + ["\t".join(render_fields)] + render_lines[4:]))):
                    original = target.joinpath(name).read_bytes()
                    target.joinpath(name).write_bytes(mutated)
                    with self.assertRaises(particles.ParticleError):
                        particles.check_fixtures(manifest, capture)
                    target.joinpath(name).write_bytes(original)
                stored = json.loads(target.joinpath("audit.json").read_text("ascii"))
                for key in ("native_tsv_sha256", "spawn_tsv_sha256", "render_tsv_sha256",
                            "jar_sha256", "output_sha256", "exclusions"):
                    altered = json.loads(json.dumps(stored))
                    altered[key] = "0" * 64 if key != "exclusions" else {"spawn": ["c"]}
                    target.joinpath("audit.json").write_text(json.dumps(altered))
                    with self.assertRaises(particles.ParticleError):
                        particles.check_fixtures(manifest, capture)
                    target.joinpath("audit.json").write_text(json.dumps(stored))
                altered = json.loads(json.dumps(stored))
                altered["java_runtime"]["version"] = ""
                target.joinpath("audit.json").write_text(json.dumps(altered))
                with self.assertRaises(particles.ParticleError):
                    particles.check_fixtures(manifest, capture)
                target.joinpath("audit.json").write_text(json.dumps(stored))
                target.joinpath("provenance.md").write_bytes(b"mutated\n")
                with self.assertRaises(particles.ParticleError):
                    particles.check_fixtures(manifest, capture)

    # -------------------------------------------------------------- live protocol guards

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_nondeterministic_second_run_is_rejected(self):
        with mock.patch.object(particles, "_compile", lambda jar, classes: None), \
                mock.patch.object(particles, "_run_jvm",
                                  side_effect=[fake_result(b"first\n", b""),
                                               fake_result(b"second\n", b"")]):
            with self.assertRaisesRegex(particles.ParticleError, "different stdout"):
                particles.live_capture(particles.pinned_jar(JAR))
        with mock.patch.object(particles, "_compile", lambda jar, classes: None), \
                mock.patch.object(particles, "_run_jvm",
                                  side_effect=[fake_result(b"same\n", b"a"),
                                               fake_result(b"same\n", b"b")]):
            with self.assertRaisesRegex(particles.ParticleError, "different audit"):
                particles.live_capture(particles.pinned_jar(JAR))

    @unittest.skipUnless(HAS_JAR, "pinned client JAR not present")
    def test_missing_add_opens_is_a_documented_error(self):
        jar = particles.pinned_jar(JAR)
        result = particles._run_jvm(jar, self.classes, add_opens=())
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"particle oracle requires --add-opens "
                      b"java.base/java.lang=ALL-UNNAMED --add-opens java.base/java.util=ALL-UNNAMED",
                      result.stderr)
        self.assertEqual(result.stdout, b"")


if __name__ == "__main__":
    unittest.main()
