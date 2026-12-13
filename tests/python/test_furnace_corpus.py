"""Integrity and guard tests for the native furnace corpus (SURVIVAL-001-C01)."""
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
SCRIPT = ROOT / "tools/oracle/furnace_corpus.py"
spec = importlib.util.spec_from_file_location("furnace_corpus", SCRIPT)
corpus = importlib.util.module_from_spec(spec)
spec.loader.exec_module(corpus)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    return checksum(Path(path).read_bytes())


def fake_result(stdout, stderr):
    return types.SimpleNamespace(returncode=0, stdout=stdout, stderr=stderr)


class FurnaceCorpusTests(unittest.TestCase):
    def setUp(self):
        self.native = (corpus.FIXTURE / "native.tsv").read_bytes()
        self.registry = (corpus.FIXTURE / "registry.tsv").read_bytes()
        self.input = (corpus.FIXTURE / "input.tsv").read_bytes()
        self.manifest = json.loads((corpus.FIXTURE / "audit.json").read_text())
        self.provenance = (corpus.FIXTURE / "provenance.md").read_bytes()

    def fake_captures(self, native=None, registry=None, stderr=None):
        native = self.native if native is None else native
        registry = self.registry if registry is None else registry
        audit = corpus.audit_bytes(self.manifest["native_audit"]["ticks"]) if stderr is None else stderr
        audit_registry = corpus.audit_bytes(self.manifest["native_audit"]["registry"]) if stderr is None else stderr
        return {"ticks": (fake_result(native, audit), fake_result(native, audit)),
                "registry": (fake_result(registry, audit_registry), fake_result(registry, audit_registry))}

    def test_pins_match_committed_files(self):
        self.assertEqual(sha(corpus.JAR), corpus.JAR_SHA)
        self.assertEqual(checksum(self.input), corpus.INPUT_SHA256)
        self.assertEqual(checksum(self.input), "3f55cc589ffff2d96677f8e899a3970a50b2c983e2f21ee9a8ee04b8828960e6")
        self.assertEqual(self.manifest["native_tsv_sha256"], checksum(self.native))
        self.assertEqual(self.manifest["registry_tsv_sha256"], checksum(self.registry))
        self.assertEqual(self.manifest["oracle_source_sha256"], sha(corpus.SOURCE))
        self.assertEqual(self.manifest["class_sha256"], corpus.class_hashes(corpus.JAR))
        self.assertEqual(len(self.manifest["class_sha256"]), len(corpus.CLASS_NAMES))
        self.assertEqual(corpus.provenance(self.manifest), self.provenance)
        self.assertEqual(self.manifest["jvm_runs"], 2)
        self.assertIs(self.manifest["outputs_identical"], True)
        self.assertEqual(self.manifest["case_count"], 17)
        self.assertEqual(self.manifest["tick_rows"], 3938)
        self.assertEqual((self.manifest["recipe_rows"], self.manifest["fuel_rows"]), (10, 19))

    def test_case_count_shape_and_order(self):
        cases = corpus.parse_input(self.input)
        self.assertEqual(tuple(cases), corpus.CASES)
        rows = corpus.parse_native(self.native, cases)
        self.assertEqual(len(rows), 3938)
        registry = corpus.parse_registry(self.registry)
        self.assertEqual(sum(1 for row in registry if row[0] == "recipe"), 10)
        self.assertEqual(sum(1 for row in registry if row[0] == "fuel"), 19)
        self.assertEqual([int(row[1]) for row in registry if row[0] == "recipe"],
                         [4, 12, 14, 15, 17, 56, 81, 319, 337, 349])
        self.assertIn("recipe\t15\t265\t1\t0\t-", [row for row in self.registry.decode().splitlines()])
        self.assertIn("fuel\t263\t-\t-\t-\t1600", self.registry.decode().splitlines())
        self.assertIn("fuel\t327\t-\t-\t-\t20000", self.registry.decode().splitlines())
        lit = [row for row in rows if row[0] == "lit_on"]
        self.assertEqual(lit[0][-1], "set_block=62;set_meta=2;set_te;mark_dirty")
        remote = [row for row in rows if row[0] == "remote_world"]
        self.assertEqual(remote[0][-1], "-")

    def test_malformed_rows_and_headers_are_rejected(self):
        cases = corpus.parse_input(self.input)
        lines = self.native.decode("ascii").splitlines()
        with self.assertRaisesRegex(corpus.FurnaceError, "row count"):
            corpus.parse_native(("\n".join(lines[:-1]) + "\n").encode("ascii"), cases)
        with self.assertRaisesRegex(corpus.FurnaceError, "row count"):
            corpus.parse_native((self.native.decode("ascii") + lines[1] + "\n").encode("ascii"), cases)
        swapped = lines[:]
        swapped[1], swapped[2] = swapped[2], swapped[1]
        with self.assertRaisesRegex(corpus.FurnaceError, "order mismatch"):
            corpus.parse_native(("\n".join(swapped) + "\n").encode("ascii"), cases)
        with self.assertRaisesRegex(corpus.FurnaceError, "header mismatch"):
            corpus.parse_native(self.native.replace(b"events", b"eventz", 1), cases)
        broken = lines[:]
        broken[1] = broken[1].replace("\t-\t", ";bad")
        with self.assertRaises(corpus.FurnaceError):
            corpus.parse_native(("\n".join(broken) + "\n").encode("ascii"), cases)
        with self.assertRaisesRegex(corpus.FurnaceError, "noncanonical"):
            corpus.parse_input(self.input.replace(b"\t0\t100\n", b"\t00\t100\n", 1))
        registry = self.registry.decode("ascii").splitlines()
        with self.assertRaisesRegex(corpus.FurnaceError, "ascending"):
            corpus.parse_registry(("\n".join([registry[0], registry[2], registry[1]] + registry[3:]) + "\n").encode())
        with self.assertRaisesRegex(corpus.FurnaceError, "precede"):
            corpus.parse_registry(("\n".join([registry[0], registry[11], registry[1]] + registry[2:11] + registry[12:]) + "\n").encode())

    def test_wrong_jar_and_failed_process_are_rejected(self):
        with tempfile.TemporaryDirectory() as local:
            wrong = Path(local) / "wrong.jar"
            wrong.write_bytes(b"not the pinned client jar")
            with self.assertRaisesRegex(corpus.FurnaceError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(wrong)
        failed = types.SimpleNamespace(returncode=1, stdout=b"", stderr=b"oracle exploded")
        with self.assertRaisesRegex(corpus.FurnaceError, "failed"):
            corpus._require_clean(failed, "native")
        javac_failed = types.SimpleNamespace(returncode=1, stdout=b"", stderr=b"bad javac")
        with tempfile.TemporaryDirectory() as local, \
                mock.patch.object(corpus.subprocess, "run", return_value=javac_failed):
            with self.assertRaisesRegex(corpus.FurnaceError, "javac failed"):
                corpus.compile_oracle(corpus.JAR, Path(local) / "classes")

    def test_changed_class_hash_and_wrong_jar_java_guard(self):
        with tempfile.TemporaryDirectory() as local:
            altered = Path(local) / "altered.jar"
            with zipfile.ZipFile(corpus.JAR) as source, zipfile.ZipFile(altered, "w") as target:
                for item in source.infolist():
                    data = source.read(item.filename)
                    if item.filename == "sk.class":
                        data += b"\x00"
                    target.writestr(item, data)
            self.assertNotEqual(corpus.class_hashes(altered)["sk"], corpus.class_hashes(corpus.JAR)["sk"])
            with self.assertRaisesRegex(corpus.FurnaceError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(altered)
            classes = Path(local) / "classes"
            build = subprocess.run(["javac", "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
                                    "-cp", str(corpus.JAR), "-d", str(classes), str(corpus.SOURCE)],
                                   capture_output=True, timeout=120)
            self.assertEqual(build.returncode, 0, build.stderr.decode("utf-8", "replace"))
            run = subprocess.run(["java", "-cp", str(classes) + os.pathsep + str(corpus.JAR),
                                  "FurnaceOracle", str(altered), "registry"], capture_output=True, timeout=120)
            self.assertNotEqual(run.returncode, 0)
            self.assertTrue(run.stderr)

    def test_live_mutations_fail_exact_compare(self):
        with mock.patch.object(corpus, "live_capture", return_value=self.fake_captures()):
            corpus.compare_live()
        lines = self.native.decode("ascii").splitlines()
        first = lines[1].split("\t")
        first[3] = str(int(first[3]) + 1)
        mutated_native = ("\n".join([lines[0], "\t".join(first)] + lines[2:]) + "\n").encode("ascii")
        with mock.patch.object(corpus, "live_capture", return_value=self.fake_captures(native=mutated_native)):
            with self.assertRaisesRegex(corpus.FurnaceError, "differs from fixture"):
                corpus.compare_live()
        reg = self.registry.decode("ascii").splitlines()
        reg_first = reg[1].split("\t")
        reg_first[3] = str(int(reg_first[3]) + 1)
        mutated_registry = ("\n".join([reg[0], "\t".join(reg_first)] + reg[2:]) + "\n").encode("ascii")
        with mock.patch.object(corpus, "live_capture", return_value=self.fake_captures(registry=mutated_registry)):
            with self.assertRaisesRegex(corpus.FurnaceError, "differs from fixture"):
                corpus.compare_live()
        bad_audit = corpus.audit_bytes(self.manifest["native_audit"]["ticks"]).replace(
            b"k_calls=", b"k_calls=9")
        with mock.patch.object(corpus, "live_capture", return_value=self.fake_captures(stderr=bad_audit)):
            with self.assertRaises(corpus.FurnaceError):
                corpus.compare_live()

    def test_strict_runner_is_not_implemented_without_rust_probe(self):
        if (ROOT / "crates/beta-core/examples/furnace_probe.rs").is_file():
            self.skipTest("Rust furnace_probe is present; not_implemented guard is not applicable")
        result = subprocess.run(
            [sys.executable, "tools/parity/run.py", "furnace", "--strict"],
            cwd=ROOT, capture_output=True, timeout=300)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not_implemented", (result.stdout + result.stderr).decode("utf-8", "replace"))


if __name__ == "__main__":
    unittest.main()
