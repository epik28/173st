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


CORPUS = _load("ticks_mushroom_corpus", ROOT / "tools/oracle/ticks_mushroom_corpus.py")
RUN = _load("ticks_mushroom_run", ROOT / "tools/parity/ticks_mushroom_run.py")
REVIEW = _load("ticks_mushroom_review", ROOT / "tools/parity/ticks_mushroom_review.py")


class TicksMushroomCorpusTests(unittest.TestCase):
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
        self.assertEqual(set(CORPUS.CLASS_HASHES), {"fd", "uu", "tl", "lm"})
        self.assertEqual(CORPUS.CLASS_HASHES["tl"],
                         "1838ab3568ff6100c5d3f0a8d8e270cfab5fb4296ca4ba394d700f13321cdc27")
        self.assertTrue(self.result["repeatable"])
        self.assertEqual(self.result["native_sha256"],
                         "dbba7825ffd5e819f7fef6cdecc8721b4593410e1d5db9a13df2fb7480c75842")
        self.assertEqual(self.result["input_sha256"],
                         "f024667f8b8c5ecee2f4084ceeafe9b76b8c9e60966ccabed0c40138215186d0")
        self.assertEqual(self.audit["captures"], 2)
        self.assertTrue(self.audit["repeat_identical"])
        self.assertFalse(self.audit["save_access"])

    def test_case_shape_and_totals(self):
        self.assertEqual(self.result["case_count"], 7)
        self.assertEqual(self.result["query_count"], 19)
        self.assertEqual(self.result["draw_count"], 35)
        self.assertEqual(self.result["edit_count"], 2)
        self.assertEqual([case["name"] for case in self.result["cases"]], CORPUS.SCENES)
        self.assertEqual(self.audit["case_count"], 7)

    def test_required_scenarios_are_covered(self):
        for name in ("mushroom-spread-39", "mushroom-spread-40", "mushroom-noop",
                     "mushroom-light-ban", "mushroom-opacity-ban",
                     "mushroom-target-occupied", "mushroom-y-boundary"):
            self.assertIn(name, self.cases)
        self.assertEqual(self.cases["mushroom-spread-39"]["blocks"][(0, 64, 0)], (39, 0))
        self.assertEqual(self.cases["mushroom-spread-40"]["blocks"][(0, 64, 0)], (40, 0))

    def test_native_mushroom_semantics_are_pinned(self):
        spread39 = self.cases["mushroom-spread-39"]
        self.assertEqual(spread39["state"]["1,64,1"], (39, 0))
        self.assertEqual(spread39["summary"], {"draws": 7, "edits": 1,
                                                "queue_size": 0, "qy_f": 0})
        spread40 = self.cases["mushroom-spread-40"]
        self.assertEqual(spread40["state"]["0,64,1"], (40, 0))
        noop = self.cases["mushroom-noop"]
        self.assertEqual(noop["summary"]["draws"], 1)
        self.assertEqual(noop["summary"]["edits"], 0)
        light = self.cases["mushroom-light-ban"]
        self.assertEqual(light["summary"]["edits"], 0)
        self.assertNotIn("1,64,1", light["state"])

    def test_wrong_jar_and_class_hash_are_rejected(self):
        changed = self.raw.replace(("jar=" + CORPUS.JAR_SHA).encode("ascii"), b"jar=" + b"0" * 64, 1)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(changed)
        changed = self.raw.replace(("tl=" + CORPUS.CLASS_HASHES["tl"]).encode("ascii"),
                                   b"tl=" + b"1" * 64, 1)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(changed)

    def test_missing_extra_and_reordered_rows_are_rejected(self):
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"#case_end\tmushroom-noop\n", b"", 1))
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
            CORPUS.parse_native(self.raw.replace(b"mushroom-noop", b"mushroom-noop-x", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"summary\tdraws=1\tedits=0",
                                                 b"summary\tdraws=2\tedits=0", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"savelight=13", b"savelight=14", 1))
        # Validly shaped but changed values are caught by the frozen native hash.
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"edit\tf\t1\t64\t1\t39\t1",
                                                  b"edit\tf\t1\t64\t1\t40\t1", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"draw\tnextInt\t100\t0",
                                                  b"draw\tnextInt\t100\t1", 1))

    def test_fixture_check_rejects_source_and_input_drift(self):
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"#bounds\t", b"#bounds2\t", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw[:-2])
        input_bytes = (CORPUS.FIXTURES / "input.tsv").read_bytes()
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(input_override=input_bytes.replace(b"seed=18", b"seed=19", 1))
        self.assertEqual(CORPUS.fixture_check()["case_count"], 7)

    def test_oracle_has_no_save_access(self):
        source = CORPUS.ORACLE.read_text(encoding="utf-8")
        for forbidden in ("getSaveHandler", "level.dat", "FileOutputStream", "FileInputStream"):
            self.assertNotIn(forbidden, source)
        self.assertIn("uu.m[id].a", source)

    def test_probe_status_without_rust_probe_is_not_implemented(self):
        with tempfile.TemporaryDirectory() as temporary:
            status, reason = RUN.probe_status(Path(temporary))
            self.assertEqual(status, "not_implemented")
            self.assertIn("absent", reason)

    def test_runner_with_rust_probe_reports_pass_or_honest_mismatch(self):
        status, _reason = RUN.probe_status(ROOT)
        report, path = RUN.run_ticks_mushroom()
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
