import importlib.util
import json
import tempfile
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


CORPUS = _load("ticks_fire_corpus", ROOT / "tools/oracle/ticks_fire_corpus.py")
RUN = _load("ticks_fire_run", ROOT / "tools/parity/ticks_fire_run.py")
REVIEW = _load("ticks_fire_review", ROOT / "tools/parity/ticks_fire_review.py")


class TicksFireCorpusTests(unittest.TestCase):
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
        self.assertEqual(set(CORPUS.CLASS_HASHES), {"fd", "uu", "yq", "lm"})
        self.assertEqual(CORPUS.CLASS_HASHES["yq"],
                         "f50b918dc91679185ed42e84ef5e16262ec9f69ab3c84fb9cd083db3ceda79c6")
        self.assertTrue(self.result["repeatable"])
        self.assertEqual(self.result["native_sha256"],
                         "f2905b804a7655ed2357190e98343c8c182ef5ca820797cf86353b078a4a2bad")
        self.assertEqual(self.result["input_sha256"],
                         "80b763cca241f476deed264f6099f303a17f75e1493ba4c1e005d17ae8095d2b")
        self.assertEqual(self.audit["captures"], 2)
        self.assertTrue(self.audit["repeat_identical"])
        self.assertFalse(self.audit["save_access"])

    def test_case_shape_and_totals(self):
        self.assertEqual(self.result["case_count"], 16)
        self.assertEqual(self.result["query_count"], 3041)
        self.assertEqual(self.result["draw_count"], 127)
        self.assertEqual(self.result["edit_count"], 18)
        self.assertEqual([case["name"] for case in self.result["cases"]], CORPUS.SCENES)
        self.assertEqual(self.audit["case_count"], 16)
        self.assertEqual(self.audit["totals"]["edit_b"], 4)
        self.assertEqual(self.audit["totals"]["sound_calls"], 1)
        self.assertEqual(self.audit["totals"]["particle_calls"], 7)

    def test_required_scenarios_are_covered(self):
        for name in ("idle-meta0", "idle-meta15", "burnable-wood-meta7",
                     "burnable-leaves-meta15", "no-support", "rain-exposed",
                     "rain-sheltered", "spread-into-air", "fire-neighbors",
                     "y-zero", "loaded-edge", "infinite-burn-netherrack",
                     "non-burnable-surround", "animate-support-smoke",
                     "animate-free-particles", "animate-free-sound"):
            self.assertIn(name, self.cases)

    def test_native_fire_semantics_are_pinned(self):
        idle0 = self.cases["idle-meta0"]
        self.assertEqual(idle0["queue"], [(0, 64, 0, 51, 1040, 0)])
        self.assertEqual(idle0["state"]["0,64,0"], (51, 0))
        self.assertEqual(idle0["summary"]["edits"], 1)
        idle15 = self.cases["idle-meta15"]
        self.assertNotIn("0,64,0", idle15["state"])
        self.assertEqual(idle15["summary"]["draws"], 0)
        exposed = self.cases["rain-exposed"]
        self.assertEqual(exposed["summary"]["qy_f"], 0)
        self.assertEqual(exposed["queue"], [])
        edge = self.cases["loaded-edge"]
        self.assertEqual(edge["queue"], [])
        self.assertEqual(edge["summary"]["qy_f"], 1)
        netherrack = self.cases["infinite-burn-netherrack"]
        self.assertEqual(netherrack["summary"]["queue_size"], 1)
        spread = self.cases["spread-into-air"]
        self.assertEqual(spread["state"]["-1,65,0"], (51, 0))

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
            CORPUS.parse_native(self.raw.replace(b"#case_end\tidle-meta0\n", b"", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw + b"q\tair\t0\t64\t0\t1\n")
        rebuilt = self.lines[:]
        starts = [i for i, line in enumerate(self.lines) if line.startswith("case\t")]
        ends = [i for i, line in enumerate(self.lines) if line.startswith("#case_end\t")]
        first = (starts[0], ends[0])
        second = (starts[1], ends[1])
        block1 = rebuilt[first[0]:first[1] + 1]
        block2 = rebuilt[second[0]:second[1] + 1]
        rebuilt[first[0]:second[1] + 1] = block2 + block1
        with self.assertRaises(ValueError):
            CORPUS.parse_native(("\n".join(rebuilt) + "\n").encode("ascii"))

    def test_single_field_mutations_are_rejected(self):
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"idle-meta0", b"idle-meta0-x", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"queue\t0:64:0:51:1040:0", b"queue\t0:64:0:51:1040:9", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"summary\tdraws=1\tedits=1", b"summary\tdraws=2\tedits=1", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"state\t0,63,0=1:0;0,64,0=51:0",
                                                 b"state\t0,64,0=51:0;0,63,0=1:0", 1))
        # Validly shaped but changed values are caught by the frozen native hash.
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"draw\tnextInt\t3\t1", b"draw\tnextInt\t3\t2", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"edit\tmeta\t0\t64\t0\t0\t1",
                                                  b"edit\tmeta\t0\t64\t0\t1\t1", 1))

    def test_fixture_check_rejects_source_and_input_drift(self):
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"#bounds\t", b"#bounds2\t", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw[:-2])
        input_bytes = (CORPUS.FIXTURES / "input.tsv").read_bytes()
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(input_override=input_bytes.replace(b"seed=101", b"seed=102", 1))
        self.assertEqual(CORPUS.fixture_check()["case_count"], 16)

    def test_oracle_has_no_save_access(self):
        source = CORPUS.ORACLE.read_text(encoding="utf-8")
        for forbidden in ("getSaveHandler", "level.dat", "FileOutputStream", "FileInputStream"):
            self.assertNotIn(forbidden, source)
        self.assertIn("uu.as.a", source)
        self.assertIn("uu.as.b", source)

    def test_probe_status_without_rust_probe_is_not_implemented(self):
        with tempfile.TemporaryDirectory() as temporary:
            status, reason = RUN.probe_status(Path(temporary))
            self.assertEqual(status, "not_implemented")
            self.assertIn("absent", reason)

    def test_runner_with_rust_probe_reports_pass_or_honest_mismatch(self):
        status, _reason = RUN.probe_status(ROOT)
        report, path = RUN.run_ticks_fire()
        if (ROOT / RUN.PROBE).is_file():
            self.assertEqual(status, "available")
            self.assertIn(report["status"], {"pass", "fail", "error"})
            if report["status"] == "pass":
                reviewed = REVIEW.verify_report(path)
                self.assertEqual(reviewed["status"], "pass")
        else:
            self.assertEqual(report["status"], "not_implemented")
            self.assertIsNone(report["mismatch_count"])
            self.assertFalse(report["probe_present"])
            self.assertTrue(path.is_file())


if __name__ == "__main__":
    unittest.main()
