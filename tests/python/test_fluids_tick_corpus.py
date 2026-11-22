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


CORPUS = _load("fluids_tick_corpus", ROOT / "tools/oracle/fluids_tick_corpus.py")
RUN = _load("fluids_tick_run", ROOT / "tools/parity/fluids_tick_run.py")


class FluidsTickCorpusTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.result = CORPUS.fixture_check()
        cls.cases = {case["name"]: case for case in cls.result["cases"]}
        cls.raw = (CORPUS.FIXTURES / "native.tsv").read_bytes()
        cls.lines = cls.raw.decode("ascii").splitlines()
        cls.audit = json.loads((CORPUS.FIXTURES / "audit.json").read_text(encoding="utf-8"))

    def test_pins_and_repeatability(self):
        self.assertEqual(CORPUS.JAR_SHA, "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c")
        self.assertEqual(set(CORPUS.CLASS_HASHES), {"uu", "om", "nx", "rp", "fd", "qy", "lm"})
        self.assertEqual(CORPUS.CLASS_HASHES["lm"],
                         "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2")
        self.assertTrue(self.result["repeatable"])
        self.assertEqual(self.result["native_sha256"],
                         "0e20ae5f01a35b9e6cb3033e9674ba44b2c7b8180680d9db2368ad78e05f0165")
        self.assertEqual(self.result["input_sha256"],
                         "098336336113c6ae584f82344a02671315566db4b5d08157aef9fce7574905f2")
        self.assertEqual(self.audit["captures"], 2)
        self.assertTrue(self.audit["repeat_identical"])
        self.assertFalse(self.audit["save_access"])

    def test_scene_count_shape_and_groups(self):
        self.assertEqual(self.result["case_count"], 45)
        self.assertEqual(self.result["state_count"], 47)
        self.assertGreater(self.result["events"], 1000)
        self.assertEqual([case["name"] for case in self.result["cases"]], CORPUS.SCENES)
        self.assertEqual(self.audit["groups"], {"water": 20, "lava": 12, "queue": 8, "boundary": 5})
        for case in self.result["cases"]:
            self.assertLessEqual(len(case["loaded"]), 25)
            self.assertGreaterEqual(len(case["inputs"]), 1)
            for step in case["steps"]:
                self.assertEqual(len(step["state"]), 100)

    def test_native_methods_and_registry_are_pinned(self):
        self.assertIn("om.a(fd,int,int,int,Random)", CORPUS.METHODS)
        self.assertIn("nx.b(fd,int,int,int,int)", CORPUS.METHODS)
        self.assertIn("nx.a(fd,int,int,int,Random)", CORPUS.METHODS)
        self.assertIn("fd.a(boolean)", CORPUS.METHODS)
        registry = self.result["registry"]
        self.assertEqual(registry["water_flow"], "om@8")
        self.assertEqual(registry["water_still"], "nx@9")
        self.assertEqual(registry["lava_flow"], "om@10")
        self.assertEqual(registry["lava_still"], "nx@11")
        self.assertEqual((registry["rp_e[8]"], registry["rp_e[10]"]), ("5", "30"))

    def test_water_lava_queues_and_boundaries_are_covered(self):
        self.assertIn("water-two-source-supported", self.cases)
        self.assertIn("water-control-unsupported", self.cases)
        self.assertIn("lava-random-tick", self.cases)
        self.assertIn("lava-fast-nether", self.cases)
        self.assertIn("queue-duplicate-requests", self.cases)
        self.assertIn("queue-batch-order", self.cases)
        self.assertIn("boundary-negative-coordinates", self.cases)
        self.assertIn("boundary-y-limit", self.cases)
        random_tick = self.cases["lava-random-tick"]
        self.assertEqual(random_tick["direct"][1], "random-tick")
        self.assertGreater(len(random_tick["steps"][0]["rng_draws"]), 0)

    def test_wrong_jar_is_rejected(self):
        changed = self.raw.replace(
            ("jar=" + CORPUS.JAR_SHA).encode("ascii"), b"jar=" + b"0" * 64, 1)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(changed)

    def test_wrong_class_hash_is_rejected(self):
        changed = self.raw.replace(
            ("lm=" + CORPUS.CLASS_HASHES["lm"]).encode("ascii"), b"lm=" + b"1" * 64, 1)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(changed)

    def test_magic_version_and_header_mutations_are_rejected(self):
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"#FLUIDS_TICK_NATIVE\t1\t",
                                                 b"#FLUIDS_TICK_NATIVE\t9\t", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(CORPUS.SETUP.encode("ascii"), b"#setup\tmutated", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"rp_e[10]=30", b"rp_e[10]=5", 1))

    def test_missing_extra_and_reordered_rows_are_rejected(self):
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"#case_end\twater-still-source\n", b"", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"state\t", b"estat\t", 1))
        rebuilt = self.lines[:]
        positions = [i for i, line in enumerate(self.lines) if line.startswith("case\t")]
        name0 = rebuilt[positions[0]].split("\t")[1]
        name1 = rebuilt[positions[1]].split("\t")[1]
        rebuilt[positions[0]] = rebuilt[positions[0]].replace(name0, name1, 1)
        rebuilt[positions[1]] = rebuilt[positions[1]].replace(name1, name0, 1)
        with self.assertRaises(ValueError):
            CORPUS.parse_native(("\n".join(rebuilt) + "\n").encode("ascii"))

    def test_metadata_and_delay_mutations_are_rejected(self):
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"\tmeta=0\t", b"\tmeta=16\t", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"\tdim=0\t", b"\tdim=7\t", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"rng_after\t0\t", b"rng_after\t99\t", 1))
        # A validly-shaped but different due time is caught by the frozen fixture hash.
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"0:64:0:8:5", b"0:64:0:8:4", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"0:63:0:8:11,0:64:0:8:11", b"0:63:0:8:1", 1))

    def test_event_and_state_mutations_are_rejected(self):
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"\nedit\t", b"\nunknown\t", 1))
        with self.assertRaises(ValueError):
            CORPUS.parse_native(self.raw.replace(b"=8:0;", b"=8:16;", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"=8:0;", b"=8:1;", 1))

    def test_fixture_check_rejects_source_and_input_drift(self):
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw.replace(b"#bounds\t", b"#bounds2\t", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(self.raw[:-2])
        self.assertEqual(CORPUS.fixture_check()["case_count"], 45)

    def test_not_implemented_behavior_without_rust_probe(self):
        status, reason = RUN.probe_status(ROOT)
        if (ROOT / RUN.PROBE).is_file():
            self.assertEqual(status, "available")
        else:
            self.assertEqual(status, "not_implemented")
            self.assertIn("absent", reason)
        report, path = RUN.run_fluids_tick()
        if not (ROOT / RUN.PROBE).is_file():
            self.assertEqual(report["status"], "not_implemented")
            self.assertEqual(report["case_count"], 45)
            self.assertTrue(path.is_file())
            self.assertEqual(json.loads(path.read_text())["status"], "not_implemented")


if __name__ == "__main__":
    unittest.main()
