"""POPULATE-001 offline fixture guards and opt-in native re-execution tests."""

import copy
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import unittest.mock
import zipfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/oracle"))
sys.path.insert(0, str(ROOT / "tools/parity"))
import populate_corpus as pc
import populate_run as pr
import populate_review as prev

FIXTURES = ROOT / pc.FIXTURES
DEFAULT_JAR = pc.DEFAULT_JAR


def fake_jar(directory, corrupt_class=False):
    target = Path(directory) / "fake-client.jar"
    payload = DEFAULT_JAR.read_bytes()
    if corrupt_class:
        with zipfile.ZipFile(io.BytesIO(payload)) as source:
            with zipfile.ZipFile(target, "w") as output:
                for info in source.infolist():
                    data = source.read(info.filename)
                    if info.filename == "dj.class":
                        data = data[:-1] + bytes([data[-1] ^ 1])
                    output.writestr(info, data)
    else:
        target.write_bytes(payload + b"\x00")
    return target


class PopulateFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.raw_input = (FIXTURES / "input.tsv").read_bytes()
        cls.output = (FIXTURES / "native.tsv").read_bytes()
        cls.audit = (FIXTURES / "native.audit").read_bytes()
        cls.cases = pc.parse_input(cls.raw_input)
        cls.parsed = pc.parse_output(cls.output, cls.cases)
        cls.pinned = json.loads((FIXTURES / "summary.json").read_bytes())
        cls.record = pc.parse_audit(pc.normalize_audit(cls.audit))

    def test_canonical_corpus_has_35_cases_and_is_byte_stable(self):
        self.assertEqual(pc.canonical_cases(self.cases), pc.input_rows())
        self.assertEqual(len(self.cases), 35)
        self.assertEqual(len({case["id"] for case in self.cases}), 35)
        self.assertEqual({case["seed"] for case in self.cases}, set(pc.SEEDS))
        self.assertEqual({(case["cx"], case["cz"]) for case in self.cases}, set(pc.CHUNKS))
        self.assertEqual(sum(1 for case in self.cases if case["kind"] == "hell"), 5)
        self.assertEqual(pc.base_input_bytes().count(b"\n"), 35)

    def test_fixture_framing_groups_and_two_captures(self):
        self.assertEqual(self.output, (FIXTURES / "native-repeat.tsv").read_bytes())
        self.assertEqual(pc.normalize_audit(self.audit),
                         pc.normalize_audit((FIXTURES / "native-repeat.audit").read_bytes()))
        self.assertTrue(self.output.startswith(pc.TSV_HEADER))
        self.assertEqual(self.pinned["native_sha256"], pc.sha256(self.output))
        self.assertEqual(self.pinned["input_sha256"], pc.sha256(self.raw_input))
        self.assertEqual(self.pinned["group_sizes"], pc.GROUP_SIZES)
        self.assertEqual([case["id"] for case in self.parsed], [case["id"] for case in self.cases])
        for record in self.parsed:
            self.assertTrue(record["neighbors"])
            self.assertTrue(record["features"])
            self.assertTrue(record["rng"])
            self.assertEqual(len(record["chunk_sha256"]), 4)
            self.assertEqual(sum(1 for entry in record["neighbors"] if entry[2] == "center"), 1)
            self.assertLessEqual(len(record["rng"]), 100000)
            self.assertEqual(record["markers"], [])
        self.assertGreater(sum(len(record["cells"]) for record in self.parsed), 0)

    def test_audit_identity_counts_and_shadow_classes(self):
        jar = pc.jar_path()
        pc.validate_audit(self.record, self.cases, self.output, jar, self.pinned)
        self.assertEqual(self.record["world_constructors"], "0")
        self.assertEqual(self.record["synthetic_fd_ctor_calls"], "0")
        self.assertEqual(self.record["save_access"], "false")
        self.assertEqual(self.record["save_api_calls"], "0")
        self.assertEqual(self.record["case_count"], "35")
        self.assertEqual(self.record["yf_constructors"], "30")
        self.assertEqual(self.record["jd_constructors"], "5")
        self.assertEqual(self.record["population_calls"], "35")
        self.assertEqual(self.record["feature_counts"],
                         self.pinned["audit_constants"]["feature_counts"])
        self.assertEqual(self.record["shadow_classes"].rstrip(",").split(","), list(pc.FEATURES))

    def test_audit_mutations_are_rejected(self):
        changes = [
            (b"world_constructors=0", b"world_constructors=1"),
            (b"synthetic_fd_ctor_calls=0", b"synthetic_fd_ctor_calls=1"),
            (b"save_access=false", b"save_access=true"),
            (b"case_count=35", b"case_count=34"),
            (b"jd_constructors=5", b"jd_constructors=4"),
            (b"population_calls=35", b"population_calls=34"),
            (b"jar=af1fa04b", b"jar=000000000"),
            (b"output_sha256=", b"output_sha256=0"),
            (b"shadow_classes=dj,", b"shadow_classes=zz,"),
        ]
        jar = pc.jar_path()
        for old, new in changes:
            with self.subTest(change=old):
                self.assertIn(old, self.audit)
                audit = pc.parse_audit(pc.normalize_audit(self.audit.replace(old, new, 1)))
                with self.assertRaises(pc.PopulateError):
                    pc.validate_audit(audit, self.cases, self.output, jar, self.pinned)
        wrong_class = self.audit.replace(b"dj:29df1978", b"dj:00000000", 1)
        audit = pc.parse_audit(pc.normalize_audit(wrong_class))
        with self.assertRaises(pc.PopulateError):
            pc.validate_audit(audit, self.cases, self.output, jar, self.pinned)

    def test_malformed_input_and_output_mutations_are_rejected(self):
        first = self.raw_input.splitlines(keepends=True)[0]
        parts = first.decode().rstrip("\n").split("\t")
        short = ("\t".join(parts[:6]) + "\n").encode()
        bad_hex = list(parts)
        bad_hex[5] = "zz"
        bad_kind = list(parts)
        bad_kind[4] = "flat"
        bad_inputs = [b"", self.raw_input.rstrip(b"\n"), first + first, first + short,
                      ("\t".join(bad_hex) + "\n").encode(), ("\t".join(bad_kind) + "\n").encode(),
                      first.rstrip(b"\n") + b"\textra\n", b"\xff\t0\t0\t0\n"]
        for bad in bad_inputs:
            with self.subTest(bad=bad[:40]), self.assertRaises(pc.PopulateError):
                pc.parse_input(bad)
        pinned = self.pinned["native_sha256"]
        for label, changed in pc.mutations(self.output, self.cases).items():
            with self.subTest(mutation=label):
                try:
                    pc.parse_output(changed, self.cases)
                except pc.PopulateError:
                    continue
                self.assertNotEqual(pc.sha256(changed), pinned)

    def test_wrong_jar_and_tampered_native_classes_are_rejected(self):
        with tempfile.TemporaryDirectory(prefix="populate-jar-guard-") as directory:
            wrong = fake_jar(directory)
            self.assertNotEqual(pc.sha256(wrong.read_bytes()), pc.JAR_SHA)
            local = Path(directory) / "config/local.toml"
            local.parent.mkdir(parents=True, exist_ok=True)
            local.write_text(f'[paths]\nclient_jar = "{wrong.name}"\n')
            with self.assertRaises(pc.PopulateError):
                pc.jar_path(Path(directory))
            tampered = fake_jar(directory, corrupt_class=True)
            self.assertNotEqual(pc.native_hashes(tampered), self.pinned["class_sha256"])

    def test_runner_detects_single_field_mutations_and_rejects_non_pass_reports(self):
        self.assertEqual(pr.compare(self.output, self.output, self.cases)["mismatch_count"], 0)
        altered = copy.deepcopy(self.parsed)
        altered[0]["cells"][0]["after"] = (99, 9)
        with unittest.mock.patch.object(pr, "parse_output", side_effect=[self.parsed, altered]):
            result = pr.compare(self.output, self.output, self.cases)
        self.assertEqual(result["mismatch_count"], 1)
        self.assertEqual(result["first_mismatch"]["group"], "cells")
        self.assertEqual(prev.mutation_checks(self.output, self.cases), len(pc.mutations(self.output, self.cases)))
        for bad in prev.malformed_inputs(self.raw_input):
            with self.subTest(bad=bad[:40]):
                try:
                    pc.parse_input(bad)
                except pc.PopulateError:
                    continue
                self.fail("malformed input was accepted")
        with self.assertRaises(SystemExit):
            prev.verify_populate(Path("/tmp/no-populate-report.json"),
                                 {"suite": "populate", "status": "not_implemented"})

    def test_strict_exit_code_is_nonzero_for_not_implemented(self):
        from run import exit_code
        self.assertNotEqual(exit_code("not_implemented", True), 0)
        self.assertNotEqual(exit_code("skip", True), 0)
        self.assertEqual(exit_code("pass", True), 0)


@unittest.skipUnless(os.environ.get("BETA_LIVE_POPULATE") == "1",
                     "set BETA_LIVE_POPULATE=1 to run the native populate oracle")
class LivePopulateTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.jar = pc.jar_path()
        cls.raw_input = (FIXTURES / "input.tsv").read_bytes()
        cls.output = (FIXTURES / "native.tsv").read_bytes()
        cls.directory = tempfile.TemporaryDirectory(prefix="populate-live-")
        cls.classes = Path(cls.directory.name) / "classes"
        cls.classes.mkdir()
        pc.compile_oracle(cls.jar, cls.classes)

    @classmethod
    def tearDownClass(cls):
        cls.directory.cleanup()

    def run_oracle(self, jar, data, base=False):
        command = ["java", "-XX:-UsePerfData", "-cp",
                   os.pathsep.join((str(self.classes), str(jar))), "PopulateOracle"]
        command += (["--base", str(jar)] if base else [str(jar)])
        return subprocess.run(command, input=data, capture_output=True, check=False, timeout=240)

    def test_two_independent_jvms_match_pinned_fixture(self):
        first = self.run_oracle(self.jar, self.raw_input)
        second = self.run_oracle(self.jar, self.raw_input)
        for result in (first, second):
            self.assertEqual(result.returncode, 0, result.stderr.decode("utf-8", "replace")[:2000])
        self.assertEqual(first.stdout, second.stdout)
        self.assertEqual(first.stdout, self.output)
        self.assertEqual(pc.normalize_audit(first.stderr), pc.normalize_audit(second.stderr))

    def test_wrong_jar_and_late_malformed_row_are_rejected_without_stdout(self):
        with tempfile.TemporaryDirectory(prefix="populate-live-guard-") as directory:
            wrong = fake_jar(directory)
            result = self.run_oracle(wrong, self.raw_input)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, b"")
            self.assertIn(b"wrong client JAR SHA-256", result.stderr)
        bad = self.raw_input + b"late\t0\t0\n"
        result = self.run_oracle(self.jar, bad)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, b"")
        self.assertIn(b"invalid/duplicate id", result.stderr)


if __name__ == "__main__":
    unittest.main()
