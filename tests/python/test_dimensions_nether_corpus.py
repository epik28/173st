"""Integrity and guard tests for the native Nether corpus (DIMENSIONS-003-C01)."""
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
SCRIPT = ROOT / "tools/oracle/nether_corpus.py"
spec = importlib.util.spec_from_file_location("nether_corpus", SCRIPT)
corpus = importlib.util.module_from_spec(spec)
spec.loader.exec_module(corpus)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    return checksum(Path(path).read_bytes())


def fake_result(stdout, stderr, returncode=0):
    return types.SimpleNamespace(returncode=returncode, stdout=stdout, stderr=stderr)


class NetherCorpusTests(unittest.TestCase):
    def setUp(self):
        base = ROOT / corpus.FIXTURE
        self.input = (base / "input.tsv").read_bytes()
        self.native = (base / "native.tsv").read_bytes()
        self.repeat = (base / "native-repeat.tsv").read_bytes()
        self.audit = corpus.normalize_audit((base / "native.audit").read_bytes())
        self.audit_repeat = corpus.normalize_audit((base / "native-repeat.audit").read_bytes())
        self.manifest = json.loads((base / "summary.json").read_text())

    def test_pins_match_committed_files(self):
        self.assertEqual(sha(corpus.jar_path()), corpus.JAR_SHA)
        self.assertEqual(sha(corpus.DEFAULT_JAR), corpus.JAR_SHA)
        self.assertEqual(corpus.class_hashes(corpus.DEFAULT_JAR), corpus.CLASS_SHA256)
        self.assertEqual(self.manifest["jar_sha256"], corpus.JAR_SHA)
        self.assertEqual(self.manifest["jar_size"], corpus.JAR_SIZE)
        self.assertEqual(self.manifest["classes"], corpus.CLASS_SHA256)
        self.assertEqual(self.manifest["input.tsv"], checksum(self.input))
        self.assertEqual(self.manifest["native.tsv"], checksum(self.native))
        self.assertEqual(self.manifest["native-repeat.tsv"], checksum(self.repeat))
        self.assertEqual(self.manifest["native.audit"], checksum(self.audit))
        self.assertEqual(self.manifest["native-repeat.audit"], checksum(self.audit_repeat))
        self.assertEqual(self.manifest["oracle_source_sha256"], sha(ROOT / corpus.ORACLE))
        self.assertEqual(self.manifest["jvm_runs"], 2)
        self.assertIs(self.manifest["outputs_identical"], True)
        self.assertEqual(self.manifest["case_count"], 30)
        self.assertEqual(self.manifest["wd_row"], corpus.WD_ROW)
        self.assertEqual(self.input, corpus.input_bytes())

    def test_canonical_matrix_and_documents(self):
        cases = corpus.parse_input(self.input, max_rows=corpus.MAX_ROWS)
        self.assertEqual(cases, corpus.input_rows())
        self.assertEqual(len(cases), len(corpus.SEEDS) * len(corpus.CHUNKS))
        self.assertEqual([len(batch) for batch in corpus.batches(cases)], [25, 5])
        document = corpus.parse_native(self.native, cases)
        self.assertEqual([item["kind"] for item in document["documents"]],
                         ["chunks", "chunks", "wd"])
        self.assertEqual([item["rows"] for item in document["documents"]], [25, 5, None])
        self.assertEqual(list(document["chunk_order"]), [case[0] for case in cases])
        self.assertEqual(document["wd"], corpus.WD_EXPECTED)

    def test_native_chunk_facts(self):
        document = corpus.parse_native(self.native)
        first = document["chunks"]["s00c00"]
        self.assertEqual(first["histogram"],
                         "0:5317,7:1548,13:3,87:25900")
        self.assertEqual(len(first["block_ids"]), 65536)
        self.assertEqual(len(first["metadata"]), 32768)
        self.assertEqual(set(first["metadata"]), {"0"})
        self.assertEqual(len(first["height"]), 512)
        for name in ("density", "p", "q", "r"):
            self.assertEqual(len(first[name]), corpus.FIELD_HEX[name])
        density = bytes.fromhex(first["density"])
        self.assertEqual(len(density), 425 * 8)
        self.assertEqual((first["seed"], first["cx"], first["cz"]), ("0", "0", "0"))
        self.assertIn("11:", document["chunks"]["s00c04"]["histogram"])  # lava sea
        self.assertIn("13:", document["chunks"]["s00c00"]["histogram"])  # gravel column

    def test_wd_facts(self):
        wd = corpus.parse_native(self.native)["wd"]
        self.assertEqual(wd["dimension"], "-1")
        self.assertEqual(wd["provider"], "wd")
        self.assertEqual(wd["chunk_provider"], "qn")
        self.assertEqual(wd["manager"], "hd")
        self.assertEqual(wd["biome"], "Hell")
        self.assertEqual(wd["has_sky"], "false")
        self.assertEqual(wd["sun"], "3f000000")  # 0.5f
        self.assertEqual(wd["fog_a"], "3fc99999a0000000")
        self.assertEqual(wd["fog_b"], wd["fog_c"])
        self.assertEqual(len(wd["fog_colors"].split(",")), 16)
        self.assertEqual(wd["c"], "true")

    def test_audit_pins(self):
        record = corpus.parse_audit(self.audit)
        self.assertEqual(self.audit, self.audit_repeat)
        self.assertEqual(len(record["audits"]), 3)
        self.assertEqual(len(record["arrays"]), 30 * len(corpus.ARRAY_ORDER))
        for cid in ("s00c00", "s05c04"):
            self.assertEqual(record["arrays"][(cid, "height_getchunk")], corpus.ZERO_HEIGHT_SHA)
        document = corpus.parse_native(self.native)
        corpus.validate_audit(record, document["documents"], self.manifest, corpus.DEFAULT_JAR)
        corpus.verify_arrays(record, document["chunks"])

    def test_malformed_rows_are_rejected(self):
        cases = corpus.parse_input(self.input, max_rows=corpus.MAX_ROWS)
        for name, mutated in corpus.mutations(self.native).items():
            with self.subTest(name=name):
                with self.assertRaises(corpus.NetherError):
                    corpus.parse_native(mutated, cases)
        document = corpus.parse_native(self.native, cases)
        record = corpus.parse_audit(self.audit)
        # Array SHAs make even a syntactically valid single-field change fail.
        rows = self.native.splitlines(keepends=True)
        chunk = rows[1].split(b"\t")
        chunk[7] = (b"0" if chunk[7][0:1] != b"0" else b"1") + chunk[7][1:]
        mutated = b"".join(rows[:1] + [b"\t".join(chunk) + b"\n"] + rows[2:])
        with self.assertRaises(corpus.NetherError):
            corpus.verify_arrays(record, corpus.parse_native(mutated, cases)["chunks"])
        wd_rows = self.native.splitlines(keepends=True)
        index = [i for i, row in enumerate(wd_rows) if row.startswith(b"wd\t")][0]
        fields = wd_rows[index].split(b"\t")
        fields[2] = b"0"
        with self.assertRaises(corpus.NetherError):
            corpus.parse_native(b"".join(wd_rows[:index] + [b"\t".join(fields)] + wd_rows[index + 1:]))

    def test_document_limits_and_headers(self):
        header = b"#DIMENSIONS_NETHER_CHUNKS\t1\tjar=" + corpus.JAR_SHA.encode() + b"\trows="
        row = self.native.splitlines(keepends=True)[1]
        with self.assertRaises(corpus.NetherError):
            corpus.parse_native(header + b"26\n" + row * 26)
        with self.assertRaises(corpus.NetherError):
            corpus.parse_native(header + b"0\n")
        with self.assertRaises(corpus.NetherError):
            corpus.parse_native(header + b"1\n" + row.replace(corpus.JAR_SHA.encode(), b"0" * 64))
        with self.assertRaises(corpus.NetherError):
            corpus.parse_native(self.native.replace(b"rows=25", b"rows=24", 1))
        with self.assertRaises(corpus.NetherError):
            corpus.parse_input(b"".join(f"x{i:02d}\t0\t0\t0\n".encode() for i in range(26)))
        corpus.parse_input(b"".join(f"x{i:02d}\t0\t0\t0\n".encode() for i in range(25)))

    def test_wrong_jar_and_class_hash_guards(self):
        with tempfile.TemporaryDirectory() as local:
            wrong = Path(local) / "wrong.jar"
            wrong.write_bytes(b"not the pinned client jar")
            with self.assertRaisesRegex(corpus.NetherError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(wrong)
            altered = Path(local) / "altered.jar"
            with zipfile.ZipFile(corpus.DEFAULT_JAR) as source, zipfile.ZipFile(altered, "w") as target:
                for item in source.infolist():
                    data = source.read(item.filename)
                    if item.filename == "qn.class":
                        data += b"\x00"
                    target.writestr(item, data)
            with self.assertRaisesRegex(corpus.NetherError, "class hashes differ"):
                corpus.class_hashes(altered)
            with self.assertRaisesRegex(corpus.NetherError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(altered)
            if not corpus.DEFAULT_JAR.is_file():
                return
            classes = Path(local) / "classes"
            corpus.compile_oracle(corpus.DEFAULT_JAR, classes)
            for bad in (wrong, altered):
                result = subprocess.run(
                    ["java", "-cp", str(classes) + os.pathsep + str(corpus.DEFAULT_JAR),
                     "DimensionsNetherOracle", str(bad)],
                    input=b"s00c00\t0\t0\t0\n", capture_output=True, timeout=180)
                self.assertNotEqual(result.returncode, 0)
                self.assertTrue(result.stderr)

    def test_two_identical_jvm_runs_are_required(self):
        jar = corpus.DEFAULT_JAR
        with mock.patch.object(corpus, "pinned_jar", side_effect=lambda value: value), \
                mock.patch.object(corpus, "compile_oracle"):
            with mock.patch.object(corpus, "run_oracle", side_effect=[fake_result(b"a", b""),
                                                                     fake_result(b"b", b"")]):
                with self.assertRaisesRegex(corpus.NetherError, "not byte-identical"):
                    corpus.live_capture(jar)
            with mock.patch.object(corpus, "run_oracle",
                                   side_effect=[fake_result(b"", b"boom", returncode=1)]):
                with self.assertRaisesRegex(corpus.NetherError, "native oracle failed"):
                    corpus.live_capture(jar)

    def test_live_mutations_fail_exact_compare(self):
        rows = self.native.splitlines(keepends=True)
        chunk = rows[1].split(b"\t")
        chunk[5] = (b"0" if chunk[5][0:1] != b"0" else b"1") + chunk[5][1:]
        mutated = b"".join(rows[:1] + [b"\t".join(chunk) + b"\n"] + rows[2:])
        captures = [(mutated, b""), (rows[1], b""), (rows[-1], b"")]
        with mock.patch.object(corpus, "live_capture", return_value=captures):
            with self.assertRaisesRegex(corpus.NetherError, "differs from fixture"):
                corpus.compare_live()

    def test_missing_jar_is_an_error_not_a_pass(self):
        with mock.patch.object(corpus, "jar_path", side_effect=corpus.NetherError("pinned client JAR is unavailable")):
            with self.assertRaises(corpus.NetherError):
                corpus.write_fixtures()
            with self.assertRaises(corpus.NetherError):
                corpus.compare_live()
            # The offline pin check still works without the JAR.
            corpus.check_fixtures()

    def test_strict_runner_is_not_implemented_without_rust_probe(self):
        if (ROOT / "crates/beta-core/examples/worldgen_nether_probe.rs").is_file():
            self.skipTest("Rust worldgen_nether_probe is present; not_implemented guard is not applicable")
        result = subprocess.run([sys.executable, "tools/parity/run.py", "nether", "--strict"],
                                cwd=ROOT, capture_output=True, timeout=900)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not_implemented", (result.stdout + result.stderr).decode("utf-8", "replace"))

    def test_nether_group_is_registered(self):
        result = subprocess.run([sys.executable, "tools/parity/run.py", "list"],
                                cwd=ROOT, capture_output=True, timeout=120)
        self.assertEqual(result.returncode, 0)
        self.assertIn(b"nether: DIMENSIONS-003", result.stdout)


if __name__ == "__main__":
    unittest.main()
