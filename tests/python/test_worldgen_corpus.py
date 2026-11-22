"""WORLDGEN-001 offline fixture guards and opt-in native re-execution tests."""

import copy
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
import unittest.mock
import zipfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/oracle"))
sys.path.insert(0, str(ROOT / "tools/parity"))
import worldgen_corpus as wc
import worldgen_run as wr
import worldgen_review as wrev

FIXTURES = ROOT / wc.FIXTURES
DEFAULT_JAR = wc.DEFAULT_JAR


def fake_jar(directory, corrupt_class=False):
    target = Path(directory) / "fake-client.jar"
    payload = DEFAULT_JAR.read_bytes()
    if corrupt_class:
        with zipfile.ZipFile(io.BytesIO(payload)) as source:
            with zipfile.ZipFile(target, "w") as output:
                for info in source.infolist():
                    data = source.read(info.filename)
                    if info.filename == "xv.class":
                        data = data[:-1] + bytes([data[-1] ^ 1])
                    output.writestr(info, data)
    else:
        target.write_bytes(payload + b"\x00")
    return target


class WorldgenFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.raw_input = (FIXTURES / "input.tsv").read_bytes()
        cls.output = (FIXTURES / "native.tsv").read_bytes()
        cls.audit = (FIXTURES / "native.audit").read_bytes()
        cls.cases = wc.parse_input(cls.raw_input)
        cls.fields = wc.parse_output(cls.output, cls.cases)
        cls.pinned = json.loads((FIXTURES / "summary.json").read_bytes())
        cls.record = wc.parse_audit(wc.normalize_audit(cls.audit))

    def test_canonical_corpus_has_30_cases_and_is_byte_stable(self):
        self.assertEqual(self.raw_input, wc.input_bytes())
        self.assertEqual(self.cases, wc.input_rows())
        self.assertEqual(len(self.cases), 30)
        self.assertEqual(len({case[0] for case in self.cases}), 30)
        self.assertEqual({case[1] for case in self.cases}, set(wc.SEEDS))
        self.assertEqual({case[2:] for case in self.cases}, set(wc.CHUNKS))

    def test_fixture_framing_widths_shas_and_two_captures(self):
        self.assertEqual(self.output, (FIXTURES / "native-repeat.tsv").read_bytes())
        self.assertEqual(wc.normalize_audit(self.audit),
                         wc.normalize_audit((FIXTURES / "native-repeat.audit").read_bytes()))
        self.assertEqual(len(self.output.splitlines()), 180)
        self.assertEqual(self.pinned["native_sha256"], wc.sha256(self.output))
        self.assertEqual(self.pinned["input_sha256"], wc.sha256(self.raw_input))
        first = self.output.splitlines()[0].decode("ascii").split("\t")
        self.assertEqual(len(first), 12)
        self.assertEqual([len(value) for value in first[4:11]],
                         [65536, 32768, 512, 512, 4096, 4096, 4096])
        row = self.output.splitlines()[1].decode("ascii").split("\t")
        self.assertEqual(row[1:3], ["noise", "g"])
        self.assertEqual(len(row[3]), 400)

    def test_audit_identity_counts_and_per_array_shas(self):
        jar = wc.jar_path()
        wc.validate_audit(self.record, self.cases, self.output, jar, self.pinned)
        wc.verify_output_against_audit(self.record, self.fields, self.cases)
        audit = self.record["audit"]
        self.assertEqual(audit["world_constructors"], "0")
        self.assertEqual(audit["save_access"], "false")
        self.assertEqual(audit["world_type"], "xa.a(0):rh")
        self.assertEqual(audit["case_count"], "30")
        self.assertEqual(audit["bootstrap_base64"], "MTYgYWNoaWV2ZW1lbnRzCjE1MSByZWNpcGVzCg==")
        self.assertEqual(set(self.record["names"]), {case[0] for case in self.cases})
        self.assertTrue(all(len(names) == 256 for names in self.record["names"].values()))

    def test_audit_mutations_are_rejected(self):
        changes = [
            (b"world_constructors=0", b"world_constructors=1"),
            (b"save_access=false", b"save_access=true"),
            (b"world_type=xa.a(0):rh", b"world_type=ay"),
            (b"xv_constructors=30", b"xv_constructors=29"),
            (b"jar=af1fa04b", b"jar=000000000"),
            (b"output_sha256=", b"output_sha256=0"),
            (b"per_array_sha_rows=360", b"per_array_sha_rows=12"),
        ]
        jar = wc.jar_path()
        for old, new in changes:
            with self.subTest(change=old):
                self.assertIn(old, self.audit)
                record = wc.parse_audit(wc.normalize_audit(self.audit.replace(old, new, 1)))
                with self.assertRaises(wc.WorldgenError):
                    wc.validate_audit(record, self.cases, self.output, jar, self.pinned)
        wrong_class = self.audit.replace(b"xv:2d6974e4", b"xv:00000000", 1)
        record = wc.parse_audit(wc.normalize_audit(wrong_class))
        with self.assertRaises(wc.WorldgenError):
            wc.validate_audit(record, self.cases, self.output, jar, self.pinned)
        arrays = json.loads(json.dumps(self.record))
        arrays["arrays"][self.cases[0][0]]["block_ids"] = "0" * 64
        with self.assertRaises(wc.WorldgenError):
            wc.verify_output_against_audit(arrays, self.fields, self.cases)

    def test_malformed_input_and_output_mutations_are_rejected(self):
        first = self.raw_input.splitlines(keepends=True)[0]
        bad_inputs = [b"", self.raw_input.rstrip(b"\n"), first + first,
                      first + b"extra\t0\t0\t0\textra\n", b"x\t0\t0\t0\r\n",
                      b"x\t9223372036854775808\t0\t0\n",
                      b"x\t0\t2147483648\t0\n", b"x\t+1\t0\t0\n",
                      b"x\t0\t01\t0\n", b"x\t0\t0\n", b"\xff\t0\t0\t0\n"]
        for bad in bad_inputs:
            with self.subTest(bad=bad[:40]), self.assertRaises(wc.WorldgenError):
                wc.parse_input(bad)
        for label, changed in wc.mutations(self.output, self.cases).items():
            with self.subTest(mutation=label), self.assertRaises(wc.WorldgenError):
                wc.parse_output(changed, self.cases)

    def test_wrong_jar_and_tampered_native_classes_are_rejected(self):
        with tempfile.TemporaryDirectory(prefix="worldgen-jar-guard-") as directory:
            wrong = fake_jar(directory)
            self.assertNotEqual(wc.sha256(wrong.read_bytes()), wc.JAR_SHA)
            local = Path(directory) / "config/local.toml"
            local.parent.mkdir(parents=True, exist_ok=True)
            local.write_text(f'[paths]\nclient_jar = "{wrong.name}"\n')
            with self.assertRaises(wc.WorldgenError):
                wc.jar_path(Path(directory))
            tampered = fake_jar(directory, corrupt_class=True)
            self.assertNotEqual(wc.native_hashes(tampered), self.pinned["class_sha256"])

    def test_runner_detects_single_field_mutations_and_rejects_non_pass_reports(self):
        self.assertEqual(wr.compare(self.output, self.output, self.cases)["mismatch_count"], 0)
        altered = copy.deepcopy(self.fields)
        altered[self.cases[0][0]]["temperature"] = "0" * 4096
        with unittest.mock.patch.object(wr, "parse_output", side_effect=[self.fields, altered]):
            result = wr.compare(self.output, self.output, self.cases)
        self.assertEqual(result["mismatch_count"], 1)
        self.assertEqual(result["first_mismatch"]["field"], "temperature")
        self.assertEqual(wrev.mutation_checks(self.output, self.cases), 5)
        for bad in wrev.malformed_inputs(self.raw_input):
            with self.subTest(bad=bad[:40]), self.assertRaises(wc.WorldgenError):
                wc.parse_input(bad)
        with self.assertRaises(SystemExit):
            wrev.verify_worldgen(Path("/tmp/no-worldgen-report.json"),
                                 {"suite": "worldgen", "status": "not_implemented"})


@unittest.skipUnless(os.environ.get("BETA_LIVE_WORLDGEN") == "1",
                     "set BETA_LIVE_WORLDGEN=1 to run the native worldgen oracle")
class LiveWorldgenTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.jar = wc.jar_path()
        cls.raw_input = (FIXTURES / "input.tsv").read_bytes()
        cls.output = (FIXTURES / "native.tsv").read_bytes()
        cls.directory = tempfile.TemporaryDirectory(prefix="worldgen-live-")
        cls.classes = Path(cls.directory.name) / "classes"
        cls.classes.mkdir()
        wc.compile_oracle(cls.jar, cls.classes)

    @classmethod
    def tearDownClass(cls):
        cls.directory.cleanup()

    def run_oracle(self, jar, data):
        return subprocess.run(["java", "-XX:-UsePerfData", "-cp",
                               os.pathsep.join((str(self.classes), str(jar))),
                               "WorldGenOracle", str(jar)],
                              input=data, capture_output=True, check=False, timeout=120)

    def test_two_independent_jvms_match_pinned_fixture(self):
        first = self.run_oracle(self.jar, self.raw_input)
        second = self.run_oracle(self.jar, self.raw_input)
        for result in (first, second):
            self.assertEqual(result.returncode, 0, result.stderr.decode("utf-8", "replace")[:2000])
        self.assertEqual(first.stdout, second.stdout)
        self.assertEqual(first.stdout, self.output)
        self.assertEqual(wc.normalize_audit(first.stderr), wc.normalize_audit(second.stderr))

    def test_wrong_jar_and_late_malformed_row_are_rejected_without_stdout(self):
        with tempfile.TemporaryDirectory(prefix="worldgen-live-guard-") as directory:
            wrong = fake_jar(directory)
            result = self.run_oracle(wrong, b"x\t0\t0\t0\n")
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
