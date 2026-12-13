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


CORPUS = _load("ticks_queue_corpus", ROOT / "tools/oracle/ticks_queue_corpus.py")
RUN = _load("ticks_queue_run", ROOT / "tools/parity/ticks_queue_run.py")
REVIEW = _load("ticks_queue_review", ROOT / "tools/parity/ticks_queue_review.py")


class TicksQueueCorpusTests(unittest.TestCase):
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
                         {"fd", "qy", "yy", "uu", "gk", "ne", "lm", "ei"})
        self.assertEqual(CORPUS.CLASS_HASHES["qy"],
                         "500a13a82592d4aa09a9b36de409138962f7a43e31f5bd6906976d4d01630c83")
        self.assertTrue(self.result["repeatable"])
        self.assertEqual(self.result["native_sha256"],
                         "7ef3553fce7d8deca881b2bb0e318aec0fe831032f4c5b1107b61307b7273090")
        self.assertEqual(self.result["input_sha256"],
                         "b7f31ce0db55f0909beb9129388243f80e013d50b9415b6a796ec4a5926efa7c")
        self.assertEqual(self.audit["captures"], 2)
        self.assertTrue(self.audit["repeat_identical"])
        self.assertFalse(self.audit["save_access"])

    def test_case_and_step_shape(self):
        self.assertEqual(self.result["case_count"], 18)
        self.assertEqual(self.result["step_count"], 43)
        self.assertEqual(self.result["pump_count"], 23)
        self.assertEqual([case["name"] for case in self.result["cases"]], CORPUS.SCENES)
        self.assertEqual(self.audit["case_count"], 18)
        for case in self.result["cases"]:
            self.assertTrue(case["steps"])
            for step in case["steps"]:
                summary = step["summary"]
                self.assertEqual(int(summary["e_size"]), int(summary["f_size"]))
                self.assertEqual(summary["remaining"] == "1", int(summary["e_size"]) > 0)

    def test_required_scenarios_are_covered(self):
        for name in ("dedup-due-preserved", "dedup-sequence-consumed",
                     "same-pos-different-id", "due-then-sequence-order",
                     "pump-limit-1000", "time-gate", "pump-forced", "stale-block-id",
                     "unloaded-at-schedule", "unloaded-at-pump", "y-boundary",
                     "delay-zero-negative", "remote-immediate", "block-id-zero",
                     "reschedule-after-commit", "nested-schedule-on-instant-fall",
                     "rng-shared-across-callbacks", "due-overflow-wrap"):
            self.assertIn(name, self.cases)
        self.assertTrue(self.cases["pump-limit-1000"]["steps"][0]["queue_summary"])
        self.assertEqual(self.cases["pump-limit-1000"]["steps"][1]["summary"]["pump"], "1")
        self.assertEqual(self.cases["pump-limit-1000"]["steps"][2]["summary"]["pump"], "0")
        self.assertEqual(self.cases["nested-schedule-on-instant-fall"]["steps"][1]["events"]["schedule_event"], 2)

    def test_native_fd_semantics_are_pinned(self):
        # fd.c consumes a sequence even on refusal; due is set from worldTime + delay whenever id > 0.
        dedup = self.cases["dedup-due-preserved"]["steps"][0]
        self.assertEqual(dedup["queue"], [(0, 64, 0, 201, 5, 0)])
        self.assertEqual(dedup["summary"]["qy_f"], 2)
        negative = self.cases["delay-zero-negative"]["steps"][0]
        self.assertEqual({entry[4] for entry in negative["queue"]}, {-5, 0})
        boundary = self.cases["y-boundary"]["steps"][0]
        self.assertEqual([entry[1] for entry in boundary["queue"]], [-8, 0, 127, 135])
        self.assertEqual(boundary["summary"]["qy_f"], 6)
        overflow = self.cases["due-overflow-wrap"]["steps"][0]
        self.assertLess(overflow["queue"][0][4], 0)
        self.assertEqual(self.cases["due-overflow-wrap"]["steps"][1]["events"]["callback"], 1)

    def test_wrong_jar_and_class_hash_are_rejected(self):
        changed = self.raw.replace(("jar=" + CORPUS.JAR_SHA).encode("ascii"), b"jar=" + b"0" * 64, 1)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(changed)
        changed = self.raw.replace(("gk=" + CORPUS.CLASS_HASHES["gk"]).encode("ascii"),
                                  b"gk=" + b"1" * 64, 1)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(changed)

    def test_missing_extra_and_reordered_rows_are_rejected(self):
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"#case_end\tdedup-due-preserved\n", b"", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw + b"event\tcallback\t201\t0\t64\t0\t0\n")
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
            CORPUS.parse_native(self.raw.replace(b"dedup-due-preserved", b"dedup-due-preserved-x", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"loaded=-2,-2;-2,-1", b"loaded=-2,-2;-3,-1", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"queue\t0:64:0:201:5:0", b"queue\t0:64:0:201:5:1", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"queue\t1:64:0:201:1:1,2:64:0:201:3:2,0:64:0:201:5:0",
                                                 b"queue\t2:64:0:201:3:2,1:64:0:201:1:1,0:64:0:201:5:0", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"identities\t0:64:0:201;1:64:0:201",
                                                 b"identities\t1:64:0:201;0:64:0:201", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"summary\tpump=0\tremaining=0",
                                                 b"summary\tpump=0\tremaining=1", 1))
        # Validly shaped but changed values are caught by the frozen native hash.
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"0:-8:0:201:0:1", b"0:-8:0:201:0:2", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"event\tset\t0\t63\t0\t12", b"event\tset\t0\t63\t0\t13", 1))

    def test_fixture_check_rejects_source_and_input_drift(self):
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"#bounds\t", b"#bounds2\t", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw[:-2])
        input_bytes = (CORPUS.FIXTURES / "input.tsv").read_bytes()
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(input_override=input_bytes.replace(b"pump\t0", b"pump\t1", 1))
        self.assertEqual(CORPUS.fixture_check()["case_count"], 18)

    def test_oracle_has_no_save_access(self):
        source = CORPUS.ORACLE.read_text(encoding="utf-8")
        for forbidden in ("getSaveHandler", "level.dat", "FileOutputStream", "FileInputStream"):
            self.assertNotIn(forbidden, source)
        self.assertIn("fd.class", source)
        self.assertIn("qy.class", source)

    def test_not_implemented_behavior_without_rust_probe(self):
        status, reason = RUN.probe_status(ROOT)
        report, path = RUN.run_ticks_queue()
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
