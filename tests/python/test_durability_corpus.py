"""Integrity and guard tests for the native durability corpus (SURVIVAL-001-C01)."""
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
SCRIPT = ROOT / "tools/oracle/durability_corpus.py"
spec = importlib.util.spec_from_file_location("durability_corpus", SCRIPT)
corpus = importlib.util.module_from_spec(spec)
spec.loader.exec_module(corpus)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    return checksum(Path(path).read_bytes())


def fake_result(stdout, stderr):
    return types.SimpleNamespace(returncode=0, stdout=stdout, stderr=stderr)


class DurabilityCorpusTests(unittest.TestCase):
    def setUp(self):
        self.native = (corpus.FIXTURE / "native.tsv").read_bytes()
        self.input = (corpus.FIXTURE / "input.tsv").read_bytes()
        self.manifest = json.loads((corpus.FIXTURE / "audit.json").read_text())
        self.provenance = (corpus.FIXTURE / "provenance.md").read_bytes()
        self.config = corpus.parse_input(self.input)

    def fake_capture(self, native=None, stderr=None):
        native = self.native if native is None else native
        stderr = corpus.audit_bytes(self.manifest["native_audit"]) if stderr is None else stderr
        return fake_result(native, stderr), fake_result(native, stderr)

    def test_pins_match_committed_files(self):
        self.assertEqual(sha(corpus.JAR), corpus.JAR_SHA)
        self.assertEqual(checksum(self.input), corpus.INPUT_SHA256)
        self.assertEqual(checksum(self.input), "bd64fdc7a0587e6e68726bfff42d7f5132fdabdcecda9f633c64ab4072ce25df")
        self.assertEqual(self.input, corpus.INPUT_TEXT)
        self.assertEqual(self.manifest["native_tsv_sha256"], checksum(self.native))
        self.assertEqual(self.manifest["oracle_source_sha256"], sha(corpus.SOURCE))
        self.assertEqual(self.manifest["class_sha256"], corpus.class_hashes(corpus.JAR))
        self.assertEqual(sorted(self.manifest["class_sha256"]), sorted(corpus.CLASS_NAMES))
        self.assertEqual(corpus.provenance(self.manifest), self.provenance)
        self.assertEqual(self.manifest["jvm_runs"], 2)
        self.assertIs(self.manifest["outputs_identical"], True)
        self.assertEqual(self.manifest["case_count"], 288)
        self.assertEqual(self.manifest["row_count"], 2591)

    def test_matrix_shape_and_order(self):
        parsed, maxima = corpus.parse_native(self.native, self.config)
        self.assertEqual(len(parsed), 2591)
        self.assertEqual(maxima, {256: 250, 267: 250, 276: 1561, 359: 238})
        self.assertEqual(sum(1 for row in parsed if row[9] != "-"), 68)
        self.assertEqual(parsed[0][0], "i256_c1_d0_a-1_hnone")
        self.assertEqual(parsed[0][6], "-1")
        self.assertEqual(parsed[287][0], "i359_c2_d238_a239_hplayer")
        self.assertEqual(parsed[288][0], "i256_repeat_s1")
        self.assertEqual(parsed[-1][0], "i359_repeat_s239")
        self.assertEqual(parsed[-1][5:7], ("0", "0"))

    def test_malformed_rows_are_rejected(self):
        lines = self.native.decode("ascii").splitlines()
        with self.assertRaisesRegex(corpus.DurabilityError, "row count|repeat"):
            corpus.parse_native(("\n".join(lines[:-1]) + "\n").encode("ascii"), self.config)
        with self.assertRaisesRegex(corpus.DurabilityError, "row count|repeat"):
            corpus.parse_native((self.native.decode() + lines[1] + "\n").encode("ascii"), self.config)
        swapped = lines[:]
        swapped[1], swapped[2] = swapped[2], swapped[1]
        with self.assertRaisesRegex(corpus.DurabilityError, "out of order"):
            corpus.parse_native(("\n".join(swapped) + "\n").encode("ascii"), self.config)
        bad_max = lines[:]
        fields = bad_max[1].split("\t")
        fields[7] = str(int(fields[7]) + 1)
        bad_max[1] = "\t".join(fields)
        with self.assertRaisesRegex(corpus.DurabilityError, "max damage changed"):
            corpus.parse_native(("\n".join(bad_max) + "\n").encode("ascii"), self.config)
        bad_stat = lines[:]
        fields = bad_stat[-1].split("\t")
        fields[9] = "-"
        bad_stat[-1] = "\t".join(fields)
        with self.assertRaisesRegex(corpus.DurabilityError, "stat|repeat"):
            corpus.parse_native(("\n".join(bad_stat) + "\n").encode("ascii"), self.config)
        with self.assertRaisesRegex(corpus.DurabilityError, "header mismatch"):
            corpus.parse_native(self.native.replace(b"stat_event", b"stat_events", 1), self.config)
        with self.assertRaisesRegex(corpus.DurabilityError, "JAR hash"):
            corpus.parse_input(corpus.INPUT_TEXT.replace(corpus.JAR_SHA.encode(), b"0" * 64, 1))

    def test_wrong_jar_and_failed_process_are_rejected(self):
        with tempfile.TemporaryDirectory() as local:
            wrong = Path(local) / "wrong.jar"
            wrong.write_bytes(b"not the pinned client jar")
            with self.assertRaisesRegex(corpus.DurabilityError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(wrong)
        failed = types.SimpleNamespace(returncode=1, stdout=b"", stderr=b"oracle exploded")
        with self.assertRaisesRegex(corpus.DurabilityError, "failed"):
            corpus._require_clean(failed, "durability")
        javac_failed = types.SimpleNamespace(returncode=1, stdout=b"", stderr=b"bad javac")
        with tempfile.TemporaryDirectory() as local, \
                mock.patch.object(corpus.subprocess, "run", return_value=javac_failed):
            with self.assertRaisesRegex(corpus.DurabilityError, "javac failed"):
                corpus.compile_oracle(corpus.JAR, Path(local) / "classes")

    def test_changed_class_hash_and_wrong_jar_java_guard(self):
        with tempfile.TemporaryDirectory() as local:
            altered = Path(local) / "altered.jar"
            with zipfile.ZipFile(corpus.JAR) as source, zipfile.ZipFile(altered, "w") as target:
                for item in source.infolist():
                    data = source.read(item.filename)
                    if item.filename == "iz.class":
                        data += b"\x00"
                    target.writestr(item, data)
            self.assertNotEqual(corpus.class_hashes(altered)["iz"], corpus.class_hashes(corpus.JAR)["iz"])
            with self.assertRaisesRegex(corpus.DurabilityError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(altered)
            classes = Path(local) / "classes"
            build = subprocess.run(["javac", "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
                                    "-cp", str(corpus.JAR), "-d", str(classes), str(corpus.SOURCE)],
                                   capture_output=True, timeout=120)
            self.assertEqual(build.returncode, 0, build.stderr.decode("utf-8", "replace"))
            run = subprocess.run(["java", "-cp", str(classes) + os.pathsep + str(corpus.JAR),
                                  "DurabilityOracle", str(altered)], input=corpus.INPUT_TEXT,
                                 capture_output=True, timeout=120)
            self.assertNotEqual(run.returncode, 0)
            self.assertTrue(run.stderr)

    def test_live_mutations_fail_exact_compare(self):
        with mock.patch.object(corpus, "live_capture", return_value=self.fake_capture()):
            corpus.compare_live()
        lines = self.native.decode("ascii").splitlines()
        fields = lines[1].split("\t")
        fields[6] = str(int(fields[6]) + 1)
        mutated = ("\n".join([lines[0], "\t".join(fields)] + lines[2:]) + "\n").encode("ascii")
        with mock.patch.object(corpus, "live_capture", return_value=self.fake_capture(native=mutated)):
            with self.assertRaisesRegex(corpus.DurabilityError, "differs from fixture"):
                corpus.compare_live()
        bad_audit = corpus.audit_bytes(self.manifest["native_audit"]).replace(b"stat_calls=", b"stat_calls=0")
        with mock.patch.object(corpus, "live_capture", return_value=self.fake_capture(stderr=bad_audit)):
            with self.assertRaises(corpus.DurabilityError):
                corpus.compare_live()

    def test_strict_runner_is_not_implemented_without_rust_probe(self):
        if (ROOT / "crates/beta-core/examples/durability_probe.rs").is_file():
            self.skipTest("Rust durability_probe is present; not_implemented guard is not applicable")
        result = subprocess.run(
            [sys.executable, "tools/parity/run.py", "durability", "--strict"],
            cwd=ROOT, capture_output=True, timeout=300)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not_implemented", (result.stdout + result.stderr).decode("utf-8", "replace"))


if __name__ == "__main__":
    unittest.main()
