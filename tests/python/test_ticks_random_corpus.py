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


CORPUS = _load("ticks_random_corpus", ROOT / "tools/oracle/ticks_random_corpus.py")
RUN = _load("ticks_random_run", ROOT / "tools/parity/ticks_random_run.py")
REVIEW = _load("ticks_random_review", ROOT / "tools/parity/ticks_random_review.py")


class TicksRandomCorpusTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.result = CORPUS.fixture_check()
        cls.cases = {case["name"]: case for case in cls.result["cases"]}
        cls.raw = (CORPUS.FIXTURES / "native.tsv").read_bytes()
        cls.lines = cls.raw.decode("ascii").splitlines()
        cls.audit = json.loads((CORPUS.FIXTURES / "audit.json").read_text(encoding="utf-8"))

    def test_pins_and_repeatability(self):
        self.assertEqual(CORPUS.JAR_SHA,
                         "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c")
        self.assertEqual(set(CORPUS.CLASS_HASHES),
                         {"fd", "qy", "yy", "uu", "gk", "ne", "lm", "ei",
                          "wp", "he", "ni", "vl", "or", "ri", "tl", "yq", "bk"})
        self.assertEqual(CORPUS.CLASS_HASHES["lm"],
                         "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2")
        self.assertTrue(self.result["repeatable"])
        self.assertEqual(self.result["native_sha256"],
                         "e89c58193ed8d1be61faddffe6c04f642b21c71171fdd89c17e0dd9eb6cd1f9e")
        self.assertEqual(self.result["input_sha256"],
                         "373daa02582b89f6724d816e5bf334abe92b43ded654cf5092bd8a643f39a68a")
        self.assertEqual(self.audit["captures"], 2)
        self.assertTrue(self.audit["repeat_identical"])
        self.assertFalse(self.audit["save_access"])

    def test_case_shape_and_selection_chains(self):
        self.assertEqual(self.result["case_count"], 15)
        self.assertEqual(self.result["selection_count"], 1200)
        self.assertEqual([case["name"] for case in self.result["cases"]], CORPUS.CASES)
        self.assertEqual(self.audit["case_count"], 15)
        for case in self.result["cases"]:
            self.assertEqual(len(case["selections"]), 80)
            for index, selection in enumerate(case["selections"]):
                if index:
                    self.assertEqual(selection[0], case["selections"][index - 1][1])
            self.assertEqual(int(case["state"]["g"]), case["selections"][-1][1])

    def test_required_scenarios_are_covered(self):
        for name in ("air-only", "all-tickable", "mixed-gate", "shared-rng",
                     "callback-mutates-later", "negative-chunk", "lcg-extremes-min",
                     "lcg-extremes-max", "lcg-extremes-zero", "lcg-extremes-neg1",
                     "cave-sound-trigger", "cave-sound-miss", "weather-no-trigger",
                     "rain-branch", "lightning-branch"):
            self.assertIn(name, self.cases)
        self.assertEqual(self.cases["negative-chunk"]["chunk"], (-2, 3))
        self.assertEqual(len(self.cases["all-tickable"]["callbacks"]), 80)
        self.assertEqual([self.cases["lcg-extremes-" + label]["attrs"]["g0"]
                          for label in ("min", "max", "zero", "neg1")],
                         [str(-(2 ** 31)), str(2 ** 31 - 1), "0", "-1"])
        self.assertEqual(self.cases["cave-sound-trigger"]["state"]["q"],
                         str(6000 + int(self.cases["cave-sound-trigger"]["draws"][-3][3])))
        self.assertTrue(any(draw[0] == "cave" for draw in self.cases["cave-sound-trigger"]["draws"]))
        self.assertFalse(any(draw[0] == "cave" and draw[1] == "nextFloat"
                             for draw in self.cases["cave-sound-miss"]["draws"]))
        self.assertEqual(self.cases["rain-branch"]["edits"], [("14", "64", "15", "0", "78")])
        self.assertEqual(self.cases["lightning-branch"]["spawns"], 1)

    def test_callback_mutation_is_visible_to_the_next_selection(self):
        case = self.cases["callback-mutates-later"]
        self.assertEqual(len(case["edits"]), 1)
        x, y, z, before, after = case["edits"][0]
        target = next(selection for selection in case["selections"]
                      if (str(selection[2]), str(selection[3]), str(selection[4])) == (x, y, z))
        self.assertEqual((before, after), ("200", "0"))
        self.assertEqual(target[5], 0)
        self.assertEqual(target[7], 0)

    def test_wrong_jar_and_class_hash_are_rejected(self):
        changed = self.raw.replace(("jar=" + CORPUS.JAR_SHA).encode("ascii"), b"jar=" + b"0" * 64, 1)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(changed)
        changed = self.raw.replace(("yq=" + CORPUS.CLASS_HASHES["yq"]).encode("ascii"),
                                  b"yq=" + b"1" * 64, 1)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(changed)

    def test_missing_extra_and_reordered_rows_are_rejected(self):
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"state\tg=", b"stat\tg=", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw + b"draw\train\tnextInt\t16\t0\n")
        rebuilt = self.lines[:]
        starts = [i for i, line in enumerate(self.lines) if line.startswith("case\t")]
        second, third, fourth = starts[1], starts[2], starts[3]
        block2 = rebuilt[second:third]
        block3 = rebuilt[third:fourth]
        rebuilt[second:fourth] = block3 + block2
        with self.assertRaises(ValueError):
            CORPUS.parse_native(("\n".join(rebuilt) + "\n").encode("ascii"))

    def test_single_field_mutations_are_rejected(self):
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"selection\t0\t", b"selection\t1\t", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"callback\t0\t200\t", b"callback\t1\t200\t", 1))
        air = self.cases["air-only"]["state"]
        old_state = ("state\tg=%s\tq=%s\tdraws=%s\t" % (air["g"], air["q"], air["draws"])).encode()
        new_state = ("state\tg=%s\tq=%s\tdraws=%d\t" % (air["g"], air["q"], int(air["draws"]) - 1)).encode()
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(old_state, new_state, 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"chunk=0,0", b"chunk=0,1", 1))
        # Validly shaped but changed values are caught by the frozen native hash.
        first_ga = self.cases["air-only"]["selections"][0][1]
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(
                ("selection\t0\t%d\t%d" % (self.cases["air-only"]["selections"][0][0], first_ga)).encode(),
                ("selection\t0\t%d\t%d" % (self.cases["air-only"]["selections"][0][0], first_ga + 1)).encode(), 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"pattern\t200", b"pattern\t201", 1))

    def test_fixture_check_rejects_source_and_input_drift(self):
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"#observation\t", b"#observation2\t", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw[:-2])
        input_bytes = (CORPUS.FIXTURES / "input.tsv").read_bytes()
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(input_override=input_bytes.replace(b"pattern\t0", b"pattern\t1", 1))
        self.assertEqual(CORPUS.fixture_check()["case_count"], 15)

    def test_oracle_has_no_save_access(self):
        source = CORPUS.ORACLE.read_text(encoding="utf-8")
        for forbidden in ("getSaveHandler", "level.dat", "FileOutputStream", "FileInputStream"):
            self.assertNotIn(forbidden, source)
        self.assertIn("fd.class", source)
        self.assertIn("P", source)

    def test_not_implemented_behavior_without_rust_probe(self):
        status, reason = RUN.probe_status(ROOT)
        report, path = RUN.run_ticks_random()
        if (ROOT / RUN.PROBE).is_file():
            self.assertEqual(status, "available")
            self.assertIn(report["status"], {"pass", "fail", "error"})
        else:
            self.assertEqual(status, "not_implemented")
            self.assertIn("absent", reason)
            self.assertEqual(report["status"], "not_implemented")
            self.assertIsNone(report["mismatch_count"])
            self.assertFalse(report["probe_present"])
            self.assertTrue(path.is_file())
            saved = json.loads(path.read_text())
            self.assertEqual(saved["status"], "not_implemented")
            reviewed = REVIEW.verify_report(path)
            self.assertEqual(reviewed["status"], "not_implemented")


if __name__ == "__main__":
    unittest.main()
