"""WORLDGEN-EXT-001 LargeBiomes fixture guards and Flat determination tests."""

import copy
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
import unittest.mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/oracle"))
sys.path.insert(0, str(ROOT / "tools/parity"))
import worldgen_corpus as wc
import worldgen_run as wr

FIXTURES = ROOT / wc.EXT_FIXTURES
LEGACY_FIXTURES = ROOT / wc.FIXTURES


class WorldgenExtFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.raw_input = (FIXTURES / "input.tsv").read_bytes()
        cls.output = (FIXTURES / "native.tsv").read_bytes()
        cls.audit = (FIXTURES / "native.audit").read_bytes()
        cls.flat = (FIXTURES / "flat.tsv").read_bytes()
        cls.cases = wc.parse_ext_input(cls.raw_input)
        cls.fields = wc.parse_ext_output(cls.output, cls.cases)
        cls.pinned = json.loads((FIXTURES / "summary.json").read_bytes())
        cls.record = wc.parse_ext_audit(wc.normalize_audit(cls.audit))
        cls.legacy = json.loads((LEGACY_FIXTURES / "summary.json").read_bytes())

    def test_canonical_corpus_reuses_the_worldgen_seed_and_chunk_matrix(self):
        self.assertEqual(self.raw_input, wc.ext_input_bytes())
        self.assertEqual(self.cases, wc.ext_input_rows())
        self.assertEqual(self.cases, wc.input_rows())
        self.assertEqual(len(self.cases), 30)
        self.assertEqual(len({case[0] for case in self.cases}), 30)
        self.assertEqual({case[1] for case in self.cases}, set(wc.SEEDS))
        self.assertEqual({case[2:] for case in self.cases}, set(wc.CHUNKS))

    def test_header_framing_widths_and_two_identical_jvm_captures(self):
        rows = self.output.splitlines()
        self.assertEqual(rows[0].decode("ascii"), wc.EXT_NATIVE_HEADER)
        self.assertEqual(len(rows), 181)
        self.assertEqual(self.pinned["native_sha256"], wc.sha256(self.output))
        self.assertEqual(self.pinned["native_repeat_sha256"], wc.sha256(self.output))
        self.assertEqual(self.pinned["input_sha256"], wc.sha256(self.raw_input))
        self.assertEqual(self.pinned["case_count"], 30)
        self.assertEqual(self.pinned["row_count"], 180)
        first = rows[1].decode("ascii").split("\t")
        self.assertEqual(len(first), 12)
        self.assertEqual([len(value) for value in first[4:11]],
                         [65536, 32768, 512, 512, 4096, 4096, 4096])
        for row in rows[2:7]:
            parts = row.decode("ascii").split("\t")
            self.assertEqual(len(parts[3]), wc.EXT_FIELD_HEX[parts[2]])
        self.assertEqual(wc.EXT_FIELD_HEX["g"], 144)
        self.assertEqual(wc.EXT_FIELD_HEX["d"], 4752)

    def test_audit_identity_counts_and_per_array_shas(self):
        jar = wc.jar_path()
        wc.ext_validate_audit(self.record, self.cases, self.output, jar, self.pinned)
        wc.verify_output_against_audit(self.record, self.fields, self.cases)
        audit = self.record["audit"]
        self.assertEqual(audit["world_type"], "xa.a(1):ay")
        self.assertEqual(audit["provider"], "ay.b():jd")
        self.assertEqual(audit["world_constructors"], "0")
        self.assertEqual(audit["synthetic_fd_ctor_calls"], "0")
        self.assertEqual(audit["save_access"], "false")
        self.assertEqual(audit["save_api_calls"], "0")
        self.assertEqual(audit["case_count"], "30")
        self.assertEqual(audit["bootstrap_base64"], "MTYgYWNoaWV2ZW1lbnRzCjE1MSByZWNpcGVzCg==")
        self.assertEqual(set(self.record["names"]), {case[0] for case in self.cases})
        self.assertTrue(all(len(names) == 256 for names in self.record["names"].values()))

    def test_legacy_worldgen_fixture_and_oracle_are_pinned_unchanged(self):
        self.assertEqual(self.pinned["legacy_oracle_sha256"], self.legacy["oracle_sha256"])
        self.assertEqual(wc.sha256((ROOT / wc.ORACLE).read_bytes()),
                         self.legacy["oracle_sha256"])
        self.assertEqual(wc.sha256((LEGACY_FIXTURES / "input.tsv").read_bytes()),
                         self.legacy["input_sha256"])
        self.assertEqual(wc.sha256((LEGACY_FIXTURES / "native.tsv").read_bytes()),
                         self.legacy["native_sha256"])
        self.assertEqual(wc.sha256((LEGACY_FIXTURES / "native.audit").read_bytes()),
                         self.legacy["audit_sha256"])

    def test_flat_determination_document_matches_javap_evidence(self):
        jar = wc.jar_path()
        document = wc.parse_ext_flat(self.flat, jar)
        self.assertFalse(document["supported"])
        self.assertEqual(document["world_types"],
                         {"-1": "wd", "0": "rh", "1": "ay", "2": "-"})
        self.assertEqual(document["providers"], {"wd": "qn", "rh": "yf", "ay": "jd"})
        if shutil.which("javap") is None:
            self.skipTest("javap unavailable")
        xa = subprocess.run(["javap", "-p", "-c", "-cp", str(jar), "xa"],
                            capture_output=True, check=True).stdout.decode()
        body = xa.split("public static xa a(int);", 1)[1].split("\n\n", 1)[0]
        constructed = [line.split("// class ", 1)[1].strip()
                       for line in body.splitlines() if "// class " in line]
        self.assertEqual(constructed, ["wd", "rh", "ay"])
        self.assertIn("aconst_null", body)
        wd = subprocess.run(["javap", "-p", "-c", "-cp", str(jar), "wd"],
                            capture_output=True, check=True).stdout.decode()
        self.assertIn("// class qn", wd.split("public cl b();", 1)[1].split("\n\n", 1)[0])

    def test_malformed_ext_input_and_output_mutations_are_rejected(self):
        first = self.raw_input.splitlines(keepends=True)[0]
        rows = self.raw_input.splitlines(keepends=True)
        bad_inputs = [b"", self.raw_input.rstrip(b"\n"), b"".join(rows[1:]),
                      (wc.EXT_INPUT_HEADER.replace("large", "flat") + "\n").encode()
                      + b"".join(rows[1:]),
                      self.raw_input + rows[1], first + b"bad\t0\t0\n",
                      self.raw_input.replace(b"\n", b"\r\n"),
                      b"".join(rows[:-1])]
        for bad in bad_inputs:
            with self.subTest(bad=bad[:40]), self.assertRaises(wc.WorldgenError):
                wc.parse_ext_input(bad)
        for label, changed in wc.ext_mutations(self.output, self.cases).items():
            with self.subTest(mutation=label), self.assertRaises(wc.WorldgenError):
                wc.parse_ext_output(changed, self.cases)

    def test_audit_mutations_are_rejected(self):
        changes = [
            (b"world_type=xa.a(1):ay", b"world_type=xa.a(0):rh"),
            (b"provider=ay.b():jd", b"provider=xa.b():yf"),
            (b"save_access=false", b"save_access=true"),
            (b"case_count=30", b"case_count=29"),
            (b"xa_type_calls=30", b"xa_type_calls=29"),
            (b"jd_constructors=30", b"jd_constructors=31"),
            (b"jar=af1fa04b", b"jar=000000000"),
            (b"output_sha256=", b"output_sha256=0"),
            (b"per_array_sha_rows=360", b"per_array_sha_rows=12"),
        ]
        jar = wc.jar_path()
        for old, new in changes:
            with self.subTest(change=old):
                self.assertIn(old, self.audit)
                record = wc.parse_ext_audit(
                    wc.normalize_audit(self.audit.replace(old, new, 1)))
                with self.assertRaises(wc.WorldgenError):
                    wc.ext_validate_audit(record, self.cases, self.output, jar, self.pinned)
        wrong_class = self.audit.replace(b"ay:07b496f2", b"ay:00000000", 1)
        record = wc.parse_ext_audit(wc.normalize_audit(wrong_class))
        with self.assertRaises(wc.WorldgenError):
            wc.ext_validate_audit(record, self.cases, self.output, jar, self.pinned)
        arrays = copy.deepcopy(self.record)
        arrays["arrays"][self.cases[0][0]]["block_ids"] = "0" * 64
        with self.assertRaises(wc.WorldgenError):
            wc.verify_output_against_audit(arrays, self.fields, self.cases)

    def test_flat_document_mutations_are_rejected(self):
        text = self.flat.decode("ascii")
        qn = self.pinned["flat_class_sha256"]["qn"]
        bad = [
            text.replace("supported=false", "supported=true"),
            text.replace("PROVIDER\t1\tay\tjd", "PROVIDER\t1\tay\tyf"),
            text.replace("PROVIDER\t-1\twd\tqn", "PROVIDER\t-1\twd\tjd"),
            text.replace(qn, "0" * 64),
            text.replace("CLASS_SHA256\tqn", "CLASS_SHA256\tjd"),
            text + "EXTRA\trow\n",
            text.replace("\n", "\r\n"),
            "\n".join(reversed(text.splitlines())) + "\n",
            "\n".join(text.splitlines()[:-1]) + "\n",
        ]
        jar = wc.jar_path()
        for bad_text in bad:
            with self.subTest(mutation=bad_text[:60]), self.assertRaises(wc.WorldgenError):
                wc.parse_ext_flat(bad_text.encode("ascii"), jar)

    def test_summary_pin_mutations_are_rejected(self):
        with tempfile.TemporaryDirectory(prefix="worldgen-ext-pin-") as directory:
            root = Path(directory)
            (root / "config").mkdir()
            (root / "config/local.toml").write_text(
                f'[paths]\nclient_jar = "{wc.jar_path()}"\n')
            (root / "tools/oracle/src").mkdir(parents=True)
            for name in (wc.ORACLE.name, wc.EXT_ORACLE.name):
                (root / "tools/oracle/src" / name).symlink_to(ROOT / "tools/oracle/src" / name)
            (root / wc.FIXTURES).parent.mkdir(parents=True, exist_ok=True)
            (root / wc.FIXTURES).symlink_to(LEGACY_FIXTURES)
            shutil.copytree(FIXTURES, root / wc.EXT_FIXTURES)
            wc.ext_check_fixtures(root)
            summary_path = root / wc.EXT_FIXTURES / "summary.json"
            original = json.loads(summary_path.read_text())
            for key, value in (("oracle_sha256", "0" * 64),
                               ("legacy_oracle_sha256", "0" * 64),
                               ("native_sha256", "0" * 64),
                               ("class_sha256", {})):
                changed = copy.deepcopy(original)
                changed[key] = value
                summary_path.write_text(json.dumps(changed, indent=2, sort_keys=True) + "\n")
                with self.subTest(pin=key), self.assertRaises(wc.WorldgenError):
                    wc.ext_check_fixtures(root)
            summary_path.write_text(json.dumps(original, indent=2, sort_keys=True) + "\n")
            wc.ext_check_fixtures(root)

    def test_runner_compare_detects_single_field_mutations(self):
        self.assertEqual(wr.compare_ext(self.output, self.output, self.cases)["mismatch_count"], 0)
        altered = copy.deepcopy(self.fields)
        altered[self.cases[0][0]]["temperature"] = "0" * 4096
        with unittest.mock.patch.object(wr.wc, "parse_ext_output",
                                        side_effect=[self.fields, altered]):
            result = wr.compare_ext(self.output, self.output, self.cases)
        self.assertEqual(result["mismatch_count"], 1)
        self.assertEqual(result["first_mismatch"]["field"], "temperature")
        with unittest.mock.patch.object(wr.wc, "parse_ext_output",
                                        side_effect=[self.fields,
                                                     wc.WorldgenError("bad document")]):
            result = wr.compare_ext(self.output, b"not a document", self.cases)
        self.assertEqual(result["mismatch_count"], 1)
        self.assertEqual(result["first_mismatch"]["field"], "document")

    def test_worldgen_ext_runner_is_not_registered_as_a_pass_without_a_probe(self):
        self.assertEqual(wr.EXT_ORACLE, wc.EXT_ORACLE)
        self.assertEqual(wr.EXT_FIXTURES, wc.EXT_FIXTURES)
        self.assertIn("LargeBiomes", wr.EXT_SCOPE)
        self.assertIn("Flat is absent", wr.EXT_SCOPE)
        self.assertEqual(wc.EXT_FLAT_LINE.split("\t")[:4],
                         [wc.EXT_FLAT_HEADER.split("\t")[0], "1",
                          wc.JAR_SHA, "supported=false"])


@unittest.skipUnless(os.environ.get("BETA_LIVE_WORLDGEN_EXT") == "1",
                     "set BETA_LIVE_WORLDGEN_EXT=1 to run the native LargeBiomes oracle")
class LiveWorldgenExtTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.jar = wc.jar_path()
        cls.raw_input = (FIXTURES / "input.tsv").read_bytes()
        cls.output = (FIXTURES / "native.tsv").read_bytes()
        cls.directory = tempfile.TemporaryDirectory(prefix="worldgen-ext-live-")
        cls.classes = Path(cls.directory.name) / "classes"
        cls.classes.mkdir()
        wc.compile_ext_oracle(cls.jar, cls.classes)

    @classmethod
    def tearDownClass(cls):
        cls.directory.cleanup()

    def run_oracle(self, mode="large", data=b""):
        return subprocess.run(["java", "-XX:-UsePerfData", "-cp",
                               os.pathsep.join((str(self.classes), str(self.jar))),
                               "WorldGenExtOracle", str(self.jar), mode],
                              input=data, capture_output=True, check=False, timeout=120)

    def test_two_independent_jvms_match_pinned_fixture(self):
        first = self.run_oracle(data=self.raw_input)
        second = self.run_oracle(data=self.raw_input)
        for result in (first, second):
            self.assertEqual(result.returncode, 0,
                             result.stderr.decode("utf-8", "replace")[:2000])
        self.assertEqual(first.stdout, second.stdout)
        self.assertEqual(first.stdout, self.output)
        self.assertEqual(wc.normalize_audit(first.stderr),
                         wc.normalize_audit(second.stderr))

    def test_flat_mode_reports_the_pinned_absence(self):
        result = self.run_oracle(mode="flat")
        self.assertEqual(result.returncode, 3)
        self.assertEqual(result.stdout, b"")
        self.assertEqual(result.stderr.decode("ascii"), wc.EXT_FLAT_LINE + "\n")


if __name__ == "__main__":
    unittest.main()
