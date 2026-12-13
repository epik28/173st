import hashlib
import importlib.util
import json
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))


def _load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CORPUS = _load("redstone_corpus", ROOT / "tools/oracle/redstone_corpus.py")


def steps_by_label(case):
    return {step["label"]: step for step in case["steps"]}


class RedstoneCorpusTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.core = CORPUS.fixture_check("core")
        cls.ext = CORPUS.fixture_check("extended")
        cls.core_cases = {case["name"]: case for case in cls.core["cases"]}
        cls.ext_cases = {case["name"]: case for case in cls.ext["cases"]}
        cls.core_raw = (CORPUS.SUITES["core"][1] / "native.tsv").read_bytes()
        cls.ext_raw = (CORPUS.SUITES["extended"][1] / "native.tsv").read_bytes()
        cls.core_audit = json.loads(
            (CORPUS.SUITES["core"][1] / "audit.json").read_text(encoding="utf-8"))
        cls.ext_audit = json.loads(
            (CORPUS.SUITES["extended"][1] / "audit.json").read_text(encoding="utf-8"))

    def test_pins_and_repeatability(self):
        self.assertEqual(CORPUS.JAR_SHA,
                         "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c")
        self.assertEqual(set(CORPUS.CLASS_HASHES), {
            "fd", "lm", "uu", "sm", "db", "wo", "jq", "xr", "oi", "bv",
            "le", "xq", "az", "uk", "ut", "h"})
        self.assertEqual(CORPUS.CLASS_HASHES["fd"],
                         "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100")
        self.assertEqual(CORPUS.CLASS_HASHES["sm"],
                         "8aab533178604f8388735bbb00b74bf2afaf2eeb49c98edd6822293e2dc0e903")
        self.assertTrue(self.core["repeatable"])
        self.assertTrue(self.ext["repeatable"])
        self.assertEqual(self.core["native_sha256"],
                         "271ef0d2138161b928a19dfea4a7c24d4aa0d414e7f3beb0b7170802192faef7")
        self.assertEqual(self.core["input_sha256"],
                         "9f14213eb3f9bf277d5d212df4fbed7e3d6943255b8a8b2c6c25a791d03b4880")
        self.assertEqual(self.ext["native_sha256"],
                         "a69a567c52c1aba06d46e65cbb39dd2b12c4b33e2404e993901ebe93e35a5e10")
        self.assertEqual(self.ext["input_sha256"],
                         "d6d29847acef1ef070094d364aef27fa68755fea558b892a93b4ec982813cab5")
        for audit in (self.core_audit, self.ext_audit):
            self.assertEqual(audit["captures"], 2)
            self.assertTrue(audit["repeat_identical"])
            self.assertFalse(audit["save_access"])
            self.assertEqual(audit["jar_sha256"], CORPUS.JAR_SHA)
            self.assertEqual(audit["class_sha256"], CORPUS.CLASS_HASHES)
            self.assertEqual(audit["oracle_source_sha256"],
                             hashlib.sha256(CORPUS.ORACLE.read_bytes()).hexdigest())

    def test_case_and_step_shape(self):
        self.assertEqual(self.core["case_count"], 9)
        self.assertEqual(self.core["step_count"], 47)
        self.assertEqual(self.core["event_count"], 653)
        self.assertEqual(self.ext["case_count"], 13)
        self.assertEqual(self.ext["step_count"], 72)
        self.assertEqual(self.ext["event_count"], 921)
        self.assertEqual([c["name"] for c in self.core["cases"]], CORPUS.CORE_CASES)
        self.assertEqual([c["name"] for c in self.ext["cases"]], CORPUS.EXTENDED_CASES)
        for result in (self.core, self.ext):
            for case in result["cases"]:
                self.assertLessEqual(len(case["places"]), 64)
                self.assertLessEqual(len(case["steps"]), 40)
                self.assertTrue(case["steps"])
                for step in case["steps"]:
                    self.assertLessEqual(step["event_rows"], 512)
                    self.assertLessEqual(len(step["queue"]), 1005)
                    self.assertEqual(step["summary"]["e_size"], len(step["queue"]))
                    self.assertEqual(step["summary"]["f_size"], len(step["identities"]))
                    self.assertEqual(list(step["power"]), list(step["state"]))

    def test_wire_and_lever_semantics(self):
        case = steps_by_label(self.core_cases["wire-line-lever"])
        self.assertEqual(case["on"]["state"][(-1, 64, 0)], (55, 15))
        self.assertEqual(case["on"]["state"][(0, 64, 0)], (55, 14))
        self.assertEqual(case["on"]["state"][(1, 64, 0)], (55, 13))
        self.assertEqual(case["off"]["state"][(-1, 64, 0)], (55, 0))

        weak = steps_by_label(self.core_cases["wire-weak-through-stone"])
        # Weak power reads on the stone; the far wire and door stay dead.
        self.assertEqual(weak["on"]["power"][(0, 64, 0)], (1, 1))
        self.assertEqual(weak["on"]["state"][(-1, 64, 0)], (55, 15))
        self.assertEqual(weak["on"]["state"][(1, 64, 0)], (55, 0))
        self.assertEqual(weak["on"]["state"][(2, 64, 0)], (64, 0))

        direct = steps_by_label(self.core_cases["lever-direct-power"])
        self.assertEqual(direct["on"]["state"][(-1, 64, 0)], (69, 10))
        self.assertEqual(direct["on"]["power"][(0, 64, 0)], (1, 1))
        self.assertEqual(direct["on"]["state"][(1, 64, 0)], (55, 15))
        self.assertEqual(direct["off"]["state"][(1, 64, 0)], (55, 0))

    def test_torch_inversion_delay_exactly_two(self):
        case = steps_by_label(self.core_cases["torch-inversion"])
        self.assertEqual(case["power-on"]["queue"], [(1, 64, 0, 76, 2, 0)])
        self.assertEqual(case["power-on"]["time"] + 2, case["power-on"]["queue"][0][4])
        self.assertEqual(case["pump1"]["state"][(1, 64, 0)], (76, 1))
        self.assertEqual(case["pump2"]["state"][(1, 64, 0)], (75, 1))
        self.assertEqual(case["pump3"]["state"][(1, 64, 0)], (75, 1))
        self.assertEqual(case["pump4"]["state"][(1, 64, 0)], (76, 1))
        self.assertEqual(case["pump4"]["time"] - case["power-off"]["time"], 2)

    def test_repeater_delays_and_cycling(self):
        case = steps_by_label(self.core_cases["repeater-delay-2-4-8"])
        self.assertEqual(case["in-on"]["queue"], [(0, 64, 0, 93, 2, 0)])
        self.assertEqual(case["pump1"]["state"][(0, 64, 0)], (93, 0))
        self.assertEqual(case["pump2"]["state"][(0, 64, 0)], (94, 0))
        self.assertEqual(case["pump2"]["state"][(0, 64, -1)], (55, 15))
        self.assertEqual(case["in-on4"]["queue"][0][4], 8)   # t=4 + delay 4
        self.assertEqual(case["pump7"]["state"][(0, 64, 0)], (93, 4))
        self.assertEqual(case["pump8"]["state"][(0, 64, 0)], (94, 4))
        self.assertEqual(case["cycle6"]["state"][(0, 64, 0)], (93, 8))
        self.assertEqual(case["cycle8"]["state"][(0, 64, 0)], (93, 12))
        self.assertEqual(case["in-on8"]["queue"][0][4], 20)  # t=12 + delay 8
        self.assertEqual(case["pump19"]["state"][(0, 64, 0)], (93, 12))
        self.assertEqual(case["pump20"]["state"][(0, 64, 0)], (94, 12))
        self.assertEqual(case["pump28"]["state"][(0, 64, 0)], (93, 12))
        self.assertEqual(case["pump28"]["queue"], [])

    def test_button_and_plate_pulses(self):
        button = steps_by_label(self.core_cases["button-pulse"])
        self.assertEqual(button["press"]["queue"], [(0, 64, 0, 77, 20, 0)])
        self.assertEqual(button["press"]["state"][(0, 64, 0)], (77, 9))
        self.assertEqual(button["press"]["state"][(1, 64, 0)], (55, 15))
        self.assertEqual(button["pump19"]["state"][(0, 64, 0)], (77, 9))
        self.assertEqual(button["pump20"]["state"][(0, 64, 0)], (77, 1))
        self.assertEqual(button["pump20"]["state"][(1, 64, 0)], (55, 0))
        self.assertEqual(button["press2"]["queue"], [(0, 64, 0, 77, 40, 1)])

        wood = steps_by_label(self.core_cases["plate-wood-player"])
        self.assertEqual(wood["press"]["state"][(0, 64, 0)], (72, 1))
        self.assertEqual(wood["press"]["state"][(1, 64, 0)], (55, 15))
        self.assertEqual(wood["press"]["queue"], [(0, 64, 0, 72, 20, 0)])
        self.assertEqual(wood["release"]["state"][(0, 64, 0)], (72, 0))
        self.assertEqual(wood["drain"]["queue"], [])

        stone = steps_by_label(self.core_cases["plate-stone-mob"])
        self.assertEqual(stone["press"]["state"][(0, 64, 0)], (70, 1))
        self.assertEqual(stone["release"]["state"][(0, 64, 0)], (70, 0))

        rejected = steps_by_label(self.core_cases["plate-stone-player-rejected"])
        self.assertEqual(rejected["player-try"]["state"][(0, 64, 0)], (70, 0))
        self.assertEqual(rejected["player-try"]["state"][(1, 64, 0)], (55, 0))
        self.assertEqual(rejected["mob-press"]["state"][(0, 64, 0)], (70, 1))
        self.assertEqual(rejected["player-release"]["state"][(0, 64, 0)], (70, 0))

    def test_extended_torch_burnout_and_repeater_lock(self):
        burnout = steps_by_label(self.ext_cases["x-torch-burnout"])
        self.assertEqual(burnout["hc0b"]["state"][(1, 64, 0)], (75, 1))
        self.assertEqual(burnout["hc13b"]["state"][(1, 64, 0)], (76, 1))
        # 8th off-transition: burned-out fizz + smoke, torch still switches off.
        self.assertEqual(burnout["hc14b"]["state"][(1, 64, 0)], (75, 1))
        self.assertEqual(burnout["hc14b"]["events"]["fx"], 5)
        # Next turn-on attempt is locked out with the power lever off.
        self.assertEqual(burnout["hc15b"]["state"][(1, 64, 0)], (75, 1))
        self.assertEqual(burnout["hc15b"]["state"][(0, 64, -1)], (69, 4))
        self.assertEqual(burnout["hc15b"]["events"]["setblock"], 0)

        locked = steps_by_label(self.ext_cases["x-repeater-locked"])
        self.assertEqual(locked["side-on"]["state"][(1, 64, 0)], (69, 13))
        self.assertEqual(locked["side-on"]["state"][(0, 64, 0)], (93, 0))
        self.assertEqual(locked["pump2"]["state"][(0, 64, 0)], (94, 0))
        self.assertEqual(locked["pump2"]["state"][(1, 64, 0)], (69, 13))
        self.assertEqual(locked["pump4"]["state"][(0, 64, 0)], (93, 0))

    def test_extended_doors(self):
        iron = steps_by_label(self.ext_cases["x-door-iron-power"])
        self.assertEqual(iron["on"]["state"][(0, 64, 0)], (71, 4))
        self.assertEqual(iron["on"]["state"][(0, 65, 0)], (71, 12))
        self.assertEqual(iron["off"]["state"][(0, 64, 0)], (71, 0))
        self.assertEqual(iron["off"]["state"][(0, 65, 0)], (71, 8))

        wood = steps_by_label(self.ext_cases["x-door-wood-click"])
        self.assertEqual(wood["click-bottom"]["state"][(0, 64, 0)], (64, 4))
        self.assertEqual(wood["click-bottom"]["state"][(0, 65, 0)], (64, 12))
        self.assertEqual(wood["click-top"]["state"][(0, 64, 0)], (64, 0))
        self.assertEqual(wood["click-bottom2"]["state"][(0, 64, 0)], (64, 4))

    def test_extended_pistons(self):
        push = steps_by_label(self.ext_cases["x-piston-push"])
        # Post-blockEvent transient: head 36 + moving-block uk tiles.
        self.assertEqual(push["extend"]["state"][(0, 64, 0)], (33, 13))
        self.assertEqual(push["extend"]["state"][(1, 64, 0)], (36, 5))
        self.assertEqual(push["extend"]["state"][(2, 64, 0)], (36, 0))
        self.assertEqual(push["extend"]["tiles"][(1, 64, 0)],
                         ("uk", (34, 5, 5, 1, 0, "00000000", "00000000")))
        self.assertEqual(push["extend"]["tiles"][(2, 64, 0)],
                         ("uk", (1, 0, 5, 1, 0, "00000000", "00000000")))
        self.assertEqual(push["extend"]["events"]["blockevent"], 1)
        self.assertEqual(push["retract"]["state"][(0, 64, 0)], (36, 5))
        self.assertEqual(push["retract"]["tiles"][(0, 64, 0)],
                         ("uk", (33, 5, 5, 0, 1, "00000000", "00000000")))

        sticky = steps_by_label(self.ext_cases["x-piston-sticky-pull"])
        self.assertEqual(sticky["snapshot"]["state"][(0, 64, 0)], (29, 13))
        self.assertEqual(sticky["snapshot"]["tiles"][(1, 64, 0)],
                         ("uk", (34, 5, 5, 1, 0, "00000000", "00000000")))
        self.assertEqual(sticky["retract"]["state"][(2, 64, 0)], (0, 0))
        self.assertEqual(sticky["retract"]["state"][(1, 64, 0)], (36, 0))
        self.assertEqual(sticky["retract"]["tiles"][(1, 64, 0)],
                         ("uk", (1, 0, 5, 0, 0, "00000000", "00000000")))

        limit = steps_by_label(self.ext_cases["x-piston-limit13"])
        self.assertEqual(limit["blocked13"]["state"][(-6, 64, 0)], (33, 5))
        self.assertEqual(limit["blocked13"]["state"][(-7, 64, 0)], (69, 13))
        self.assertEqual(limit["blocked13"]["events"]["blockevent"], 0)
        self.assertEqual(limit["push12"]["state"][(-6, 64, 0)], (33, 13))
        self.assertEqual(limit["push12"]["events"]["blockevent"], 1)

        obsidian = steps_by_label(self.ext_cases["x-piston-obsidian"])
        self.assertEqual(obsidian["blocked"]["state"][(0, 64, 0)], (33, 5))
        self.assertEqual(obsidian["blocked"]["state"][(1, 64, 0)], (49, 0))
        self.assertEqual(obsidian["blocked"]["events"]["blockevent"], 0)
        self.assertEqual(obsidian["push"]["state"][(1, 64, 0)], (36, 5))
        self.assertEqual(obsidian["push"]["events"]["blockevent"], 1)

    def test_extended_dispensers_wire_and_wall_button(self):
        empty = steps_by_label(self.ext_cases["x-dispenser-empty"])
        self.assertEqual(empty["on"]["queue"], [(0, 64, 0, 23, 4, 0)])
        self.assertEqual(empty["pump4"]["events"]["spawn"], 0)
        self.assertGreaterEqual(empty["pump4"]["events"]["blockfx"], 1)
        self.assertEqual(empty["pump4"]["tiles"][(0, 64, 0)], ("az", [None] * 9))

        arrow = steps_by_label(self.ext_cases["x-dispenser-arrow"])
        self.assertEqual(arrow["on"]["tiles"][(0, 64, 0)][1][0], (262, 2, 0))
        self.assertEqual(arrow["pump4"]["events"]["spawn"], 1)
        self.assertEqual(arrow["pump4"]["events"]["blockfx"], 2)
        self.assertEqual(arrow["pump4"]["tiles"][(0, 64, 0)][1][0], (262, 1, 0))

        slope = steps_by_label(self.ext_cases["x-wire-slope"])
        self.assertEqual(slope["on"]["state"][(0, 64, 0)], (55, 15))
        self.assertEqual(slope["on"]["state"][(1, 65, 0)], (55, 14))
        self.assertEqual(slope["off"]["state"][(1, 65, 0)], (55, 0))

        lost = steps_by_label(self.ext_cases["x-wire-support-lost"])
        self.assertEqual(lost["on"]["state"][(0, 64, 0)], (55, 15))
        self.assertEqual(lost["remove-support"]["state"][(0, 64, 0)], (0, 0))
        self.assertEqual(lost["remove-support"]["events"]["spawn"], 1)

        wall = steps_by_label(self.ext_cases["x-button-wall"])
        self.assertEqual(wall["press"]["state"][(1, 64, 0)], (77, 9))
        self.assertEqual(wall["press"]["state"][(2, 64, 0)], (55, 15))
        self.assertEqual(wall["press"]["queue"], [(1, 64, 0, 77, 20, 0)])
        self.assertEqual(wall["pump20"]["state"][(1, 64, 0)], (77, 1))

    def test_wrong_jar_and_class_hash_are_rejected(self):
        changed = self.core_raw.replace(("jar=" + CORPUS.JAR_SHA).encode("ascii"),
                                        b"jar=" + b"0" * 64, 1)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(changed, CORPUS.CORE_CASES)
        changed = self.core_raw.replace(
            ("sm=" + CORPUS.CLASS_HASHES["sm"]).encode("ascii"), b"sm=" + b"1" * 64, 1)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(changed, CORPUS.CORE_CASES)
        changed = self.ext_raw.replace(
            ("uk=" + CORPUS.CLASS_HASHES["uk"]).encode("ascii"), b"uk=" + b"2" * 64, 1)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(changed, CORPUS.EXTENDED_CASES)

    def test_missing_extra_and_reordered_rows_are_rejected(self):
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.core_raw.replace(
                b"#case_end\twire-line-lever\n", b"", 1), CORPUS.CORE_CASES)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.core_raw + b"event\tnotify\t0\t64\t0\t55\n",
                                CORPUS.CORE_CASES)
        lines = self.core_raw.decode("ascii").splitlines()
        starts = [i for i, line in enumerate(lines) if line.startswith("case\t")]
        ends = [i for i, line in enumerate(lines) if line.startswith("#case_end\t")]
        block1 = lines[starts[0]:ends[0] + 1]
        block2 = lines[starts[1]:ends[1] + 1]
        rebuilt = lines[:starts[0]] + block2 + block1 + lines[ends[1] + 1:]
        with self.assertRaises(ValueError):
            CORPUS.parse_native(("\n".join(rebuilt) + "\n").encode("ascii"),
                                CORPUS.CORE_CASES)
        # power/state order swapped inside a step
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.core_raw.replace(
                b"power\t-2,63,0=0:0", b"state\t-2,63,0=1:0", 1), CORPUS.CORE_CASES)

    def test_single_field_mutations_are_rejected(self):
        # Structurally valid single-field edits fail the frozen audit hash.
        with self.assertRaises(ValueError):
            CORPUS.fixture_check("core", raw_override=self.core_raw.replace(
                b"-1,64,0=55:15", b"-1,64,0=55:14", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check("core", raw_override=self.core_raw.replace(
                b"queue\t1:64:0:76:2:0", b"queue\t1:64:0:76:3:0", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check("core", raw_override=self.core_raw.replace(
                b"#setup\t", b"#setupx\t", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check("core", raw_override=self.core_raw.replace(
                b"token=none", b"token=mob", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check("extended", raw_override=self.ext_raw.replace(
                b"262:2:0", b"262:3:0", 1))
        # Parser-level rejections (no audit needed):
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.core_raw.replace(
                b"queue\t0:64:0:93:2:0", b"queue\t0:64:0:93:2:9", 1), CORPUS.CORE_CASES)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.core_raw.replace(
                b"summary\ttime=1", b"summary\ttime=9", 1), CORPUS.CORE_CASES)

    def test_fixture_check_rejects_input_drift(self):
        input_bytes = (CORPUS.SUITES["core"][1] / "input.tsv").read_bytes()
        with self.assertRaises(ValueError):
            CORPUS.fixture_check("core", input_override=input_bytes.replace(
                b"act\tpump", b"act\tpump_force", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check("core", raw_override=self.core_raw[:-2])
        self.assertEqual(CORPUS.fixture_check("core")["case_count"], 9)
        self.assertEqual(CORPUS.fixture_check("extended")["case_count"], 13)

    def test_oracle_tracked_methods_and_no_save_access(self):
        source = CORPUS.ORACLE.read_text(encoding="utf-8")
        for forbidden in ("getSaveHandler", "level.dat", "FileOutputStream", "FileInputStream"):
            self.assertNotIn(forbidden, source)
        for signature in (
                "public void c(int x, int y, int z, int id, int delay)",
                "public boolean f(int x, int y, int z, int id)",
                "public boolean b(int x, int y, int z, int id, int meta)",
                "public void d(int x, int y, int z, int meta)",
                "public boolean e(int x, int y, int z, int meta)",
                "public void i(int x, int y, int z, int id)",
                "public void d(int x, int y, int z, int a, int b)",
                "public void a(gs player, int id, int x, int y, int z, int param)",
                "public void e(int id, int x, int y, int z, int param)",
                "public boolean b(sn entity)",
                "public void a(int x, int y, int z, ow tile)",
                "public void p(int x, int y, int z)",
                "public List b(sn entity, eq box)",
                "public List a(Class clazz, eq box)",
                "protected int next(int bits)",
                "class DummyPlayer extends gs"):
            self.assertIn(signature, source)
        self.assertIn('getField(null, db.class, "b")', source)
        self.assertIn(CORPUS.JAR_SHA, source)


if __name__ == "__main__":
    unittest.main()
