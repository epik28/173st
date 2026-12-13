"""Integrity and guard tests for the native dimensions corpus (DIMENSIONS-001-C01)."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import types
from unittest import mock
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "tools/oracle/dimensions_corpus.py"
spec = importlib.util.spec_from_file_location("dimensions_corpus", SCRIPT)
corpus = importlib.util.module_from_spec(spec)
spec.loader.exec_module(corpus)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    return checksum(Path(path).read_bytes())


def fake_result(stdout, stderr, returncode=0):
    return types.SimpleNamespace(returncode=returncode, stdout=stdout, stderr=stderr)


class DimensionsCorpusTests(unittest.TestCase):
    def setUp(self):
        self.input = (corpus.FIXTURE / "input.tsv").read_bytes()
        self.portal = (corpus.FIXTURE / "portal-native.tsv").read_bytes()
        self.transport = (corpus.FIXTURE / "transport-native.tsv").read_bytes()
        self.weather = (corpus.FIXTURE / "weather-multi-native.tsv").read_bytes()
        self.manifest = json.loads((corpus.FIXTURE / "audit.json").read_text())
        self.provenance = (corpus.FIXTURE / "provenance.json").read_bytes()

    def fake_captures(self, oracle, mutated_stdout=None, mutated_audit=None):
        data = {"portal": self.portal, "transport": self.transport, "weather-multi": self.weather}[oracle]
        if mutated_stdout is not None:
            data = mutated_stdout
        stderr = corpus.audit_bytes(self.manifest["native_audit"].get(oracle, "")) if mutated_audit is None else mutated_audit
        if oracle == "weather-multi":
            stderr = b""
        return (fake_result(data, stderr), fake_result(data, stderr))

    def test_pins_match_committed_files(self):
        self.assertEqual(sha(corpus.JAR), corpus.JAR_SHA)
        self.assertEqual(checksum(self.input), corpus.INPUT_SHA256)
        self.assertEqual(self.manifest["native_tsv_sha256"]["portal"], checksum(self.portal))
        self.assertEqual(self.manifest["native_tsv_sha256"]["transport"], checksum(self.transport))
        self.assertEqual(self.manifest["native_tsv_sha256"]["weather-multi"], checksum(self.weather))
        self.assertEqual(self.manifest["oracle_source_sha256"]["portal"], sha(corpus.PORTAL_SOURCE))
        self.assertEqual(self.manifest["oracle_source_sha256"]["transport"], sha(corpus.TRANSPORT_SOURCE))
        self.assertEqual(self.manifest["oracle_source_sha256"]["weather"], sha(corpus.WEATHER_SOURCE))
        self.assertEqual(self.manifest["oracle_source_sha256"]["light_update"], sha(corpus.LIGHT_SOURCE))
        self.assertEqual(self.manifest["class_sha256"], corpus.class_hashes(corpus.JAR))
        self.assertEqual(len(self.manifest["class_sha256"]), len(corpus.CLASS_NAMES))
        self.assertEqual(corpus.provenance_bytes(self.manifest), self.provenance)
        self.assertEqual(self.manifest["jvm_runs"], 2)
        self.assertIs(self.manifest["outputs_identical"], True)
        self.assertEqual(self.manifest["case_count"], 28)
        self.assertEqual(self.manifest["case_counts"], {"portal": 15, "transport": 9, "weather-multi": 4})
        self.assertEqual(self.manifest["invocation_counts"]["portal"]["ye_calls"], 8)
        self.assertEqual(self.manifest["invocation_counts"]["portal"]["ur_b_calls"], 2)
        self.assertEqual(self.manifest["invocation_counts"]["transport"]["boat_ticks"], 30)
        self.assertEqual(self.manifest["invocation_counts"]["transport"]["drop_count"], 5)
        # Existing weather fixtures are frozen pins, not regenerated here.
        self.assertEqual(sha(ROOT / "tests/fixtures/weather_tick/native.tsv"),
                         corpus.WEATHER_EXISTING_NATIVE_SHA256)
        self.assertEqual(sha(ROOT / "tests/fixtures/weather_tick/query-native.tsv"),
                         corpus.WEATHER_EXISTING_QUERY_SHA256)

    def test_case_count_shape_and_semantics(self):
        cases = corpus.parse_input(self.input)
        self.assertEqual(len(cases), 28)
        self.assertEqual(tuple(c.id for c in cases), tuple(c.id for c in corpus.CASES))
        self.assertTrue(all(c.ticks <= 5 for c in cases))
        portal = corpus.parse_portal_native(self.portal, corpus.PORTAL_CASES)

        def state_of(entries):
            return next(v for k, v in entries if k == "state")

        activate = state_of(portal["portal-activate-x"])
        self.assertEqual(activate["portal_count"], 6)
        self.assertEqual(activate["cells"][(5, 65, 8)], 90)
        corner = state_of(portal["portal-activate-missing-geometric-corner"])
        self.assertEqual(corner["portal_count"], 6)
        self.assertEqual(corner["cells"][(4, 68, 8)], 0)
        invalid = state_of(portal["portal-invalid-missing-bottom"])
        self.assertEqual(invalid["fire_cell"], 0)
        transport = corpus.parse_transport_native(self.transport, corpus.TRANSPORT_CASES)
        drops = [v for k, v in transport["boat-damage-drop"] if k == "drop"]
        self.assertEqual([(d["item_id"], d["count"], d["damage"]) for d in drops],
                         [(5, 1, 0), (5, 1, 0), (5, 1, 0), (280, 1, 0), (280, 1, 0)])
        cart_ticks = [v for k, v in transport["minecart-straight-x"] if k == "tick"]
        self.assertTrue(all(t["rail_id"] == 66 and t["rail_meta"] == 1 for t in cart_ticks))
        weather = corpus.parse_weather_multi(self.weather, corpus.WEATHER_CASES)
        self.assertEqual([r["rain_time"] for r in weather["mw-no-cross"]], [49, 48, 47])
        self.assertEqual(weather["mw-nether-no-weather"][2]["curr_rain"], "3e4ccccd")

    def test_malformed_rows_are_rejected(self):
        for oracle, data, cases, parser in (
                ("portal", self.portal, corpus.PORTAL_CASES, corpus.parse_portal_native),
                ("transport", self.transport, corpus.TRANSPORT_CASES, corpus.parse_transport_native)):
            rows = data.decode("ascii").splitlines()
            with self.assertRaises(corpus.DimensionsError):
                parser(("\n".join(rows[:-1]) + "\n").encode("ascii"), cases)
            with self.assertRaises(corpus.DimensionsError):
                parser((data.decode("ascii") + rows[2] + "\n").encode("ascii"), cases)
            swapped = rows[:]
            swapped[2], swapped[3] = swapped[3], swapped[2]
            with self.assertRaises(corpus.DimensionsError):
                parser(("\n".join(swapped) + "\n").encode("ascii"), cases)
            with self.assertRaises(corpus.DimensionsError):
                parser(data.replace(b"payload", b"payloa", 1), cases)
        # A single mutated field in the travel scale must break the exact semantics.
        broken = self.portal.replace(b"scaled_x=4024200000000000", b"scaled_x=4024300000000000", 1)
        with self.assertRaises(corpus.DimensionsError):
            corpus.parse_portal_native(broken, corpus.PORTAL_CASES)
        broken_weather = self.weather.replace(b"mw-no-cross\t1", b"mw-no-cross\t9", 1)
        with self.assertRaises(corpus.DimensionsError):
            corpus.parse_weather_multi(broken_weather, corpus.WEATHER_CASES)
        with self.assertRaises(corpus.DimensionsError) as caught:
            corpus.parse_input(self.input.replace(b"\t42\taxis=x", b"\t042\taxis=x", 1))
        self.assertIn("noncanonical", str(caught.exception))

    def test_wrong_jar_and_class_hash_guards(self):
        with tempfile.TemporaryDirectory() as local:
            wrong = Path(local) / "wrong.jar"
            wrong.write_bytes(b"not the pinned client jar")
            with self.assertRaisesRegex(corpus.DimensionsError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(wrong)
            altered = Path(local) / "altered.jar"
            with zipfile.ZipFile(corpus.JAR) as source, zipfile.ZipFile(altered, "w") as target:
                for item in source.infolist():
                    data = source.read(item.filename)
                    if item.filename == "ak.class":
                        data += b"\x00"
                    target.writestr(item, data)
            self.assertNotEqual(corpus.class_hashes(altered)["ak"], corpus.class_hashes(corpus.JAR)["ak"])
            with self.assertRaisesRegex(corpus.DimensionsError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(altered)
            classes = Path(local) / "classes"
            build = subprocess.run(["javac", "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
                                    "-cp", str(corpus.JAR), "-d", str(classes), str(corpus.PORTAL_SOURCE)],
                                   capture_output=True, timeout=180)
            self.assertEqual(build.returncode, 0, build.stderr.decode("utf-8", "replace"))
            for bad_jar in (wrong, altered):
                run = subprocess.run(["java", "-cp", str(classes) + os.pathsep + str(corpus.JAR),
                                      "DimensionsPortalOracle", str(bad_jar)],
                                     capture_output=True, timeout=180)
                self.assertNotEqual(run.returncode, 0)
                self.assertTrue(run.stderr)

    def test_live_mutations_fail_exact_compare(self):
        # compare_live re-runs check_fixtures first (static pins), then compares
        # live captures. Mutating the in-memory capture must be rejected there.
        rows = self.portal.decode("ascii").splitlines()
        first = rows[2].split("\t")
        first[3] = first[3] + "x"
        mutated = ("\n".join(rows[:2] + ["\t".join(first)] + rows[3:]) + "\n").encode("ascii")
        captures = {
            "portal": self.fake_captures("portal", mutated_stdout=mutated),
            "transport": self.fake_captures("transport"),
            "weather-multi": self.fake_captures("weather-multi"),
        }
        with mock.patch.object(corpus, "live_capture", return_value=captures):
            with self.assertRaisesRegex(corpus.DimensionsError, "differs from fixture"):
                corpus.compare_live()

    def test_failed_process_is_rejected(self):
        failed = types.SimpleNamespace(returncode=1, stdout=b"", stderr=b"oracle exploded")
        with self.assertRaisesRegex(corpus.DimensionsError, "failed"):
            corpus._require_clean(failed, "native")

    def test_strict_runner_is_not_implemented_without_rust_probe(self):
        if (ROOT / "crates/beta-core/examples/dimensions_probe.rs").is_file():
            self.skipTest("Rust dimensions_probe is present; not_implemented guard is not applicable")
        result = subprocess.run(
            [sys.executable, "tools/parity/run.py", "dimensions", "--strict"],
            cwd=ROOT, capture_output=True, timeout=900)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not_implemented", (result.stdout + result.stderr).decode("utf-8", "replace"))


if __name__ == "__main__":
    unittest.main()
