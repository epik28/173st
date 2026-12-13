"""Integrity and guard tests for the native mob model geometry corpus (ENTITIES-002-C01)."""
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
SCRIPT = ROOT / "tools/oracle/entities_render_corpus.py"
spec = importlib.util.spec_from_file_location("entities_render_corpus", SCRIPT)
corpus = importlib.util.module_from_spec(spec)
spec.loader.exec_module(corpus)
DATA = 1 + len(corpus.CLASS_NAMES) + len(corpus.ROW_HEADERS)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    return checksum(Path(path).read_bytes())


def expected_stderr():
    jar = corpus.default_jar()
    return b"".join(
        f"AUDIT {key} {value}\n".encode("ascii")
        for key, values in corpus.expected_audit(jar, corpus.class_hashes(jar)).items()
        for value in values)


class EntitiesRenderCorpusTests(unittest.TestCase):
    def setUp(self):
        self.native = (corpus.FIXTURE / "native.tsv").read_bytes()
        self.manifest = json.loads((corpus.FIXTURE / "audit.json").read_text())
        self.provenance = (corpus.FIXTURE / "provenance.md").read_bytes()

    def test_pins_match_committed_files(self):
        self.assertEqual(sha(corpus.default_jar()), corpus.JAR_SHA)
        self.assertEqual(sha(corpus.SOURCE), self.manifest["source_sha256"]["EntityRenderOracle.java"])
        self.assertEqual(sha(corpus.STUB), self.manifest["source_sha256"]["GL11.java"])
        self.assertEqual(self.manifest["gl_stub_sha256"], corpus.stub_sha())
        self.assertEqual(self.manifest["output_sha256"], checksum(self.native))
        self.assertEqual(self.manifest["capture_output_sha256"],
                         [checksum(self.native), checksum(self.native)])
        self.assertEqual(self.manifest["class_sha256"], corpus.class_hashes(corpus.default_jar()))
        self.assertEqual(len(self.manifest["class_sha256"]), len(corpus.CLASS_NAMES))
        self.assertEqual(self.manifest["method_signatures"], list(corpus.METHOD_SIGNATURES))
        self.assertEqual(corpus.provenance(self.manifest), self.provenance)
        self.assertEqual(self.manifest["case_count"], 4)
        self.assertEqual(self.manifest["part_count"], 28)
        self.assertEqual(self.manifest["vertex_count"], 672)
        self.assertEqual(self.manifest["row_count"], 704)
        self.assertEqual(self.manifest["part_counts"], corpus.PART_COUNTS)
        self.assertEqual(self.manifest["rendered_counts"], corpus.RENDERED_COUNTS)

    def test_shape_order_and_counts(self):
        rows = corpus.parse_native(self.native, corpus.class_hashes(corpus.default_jar()))
        self.assertEqual(len(rows), 704)
        summary = corpus.summarize(rows)
        self.assertEqual(summary["case_count"], 4)
        self.assertEqual(summary["part_count"], 28)
        self.assertEqual(summary["vertex_count"], 672)
        cases = [fields for kind, fields in rows if kind == "case"]
        self.assertEqual([fields[0] for fields in cases], list(corpus.MOBS))
        self.assertEqual([fields[1] for fields in cases], list(corpus.MODELS))
        self.assertEqual([int(fields[8]) for fields in cases], [7, 6, 6, 9])
        self.assertEqual([int(fields[9]) for fields in cases], [168, 144, 144, 216])
        for fields in cases:
            self.assertEqual(tuple(fields[2:8]), corpus.POSE_BITS)
        parts = [fields for kind, fields in rows if kind == "part"]
        self.assertEqual([int(fields[2]) for fields in parts], list(range(28)))
        self.assertEqual([fields[3] for fields in parts],
                         [name for model in corpus.MODELS for name in corpus.PARTS_BY_MODEL[model]])
        vertices = [fields for kind, fields in rows if kind == "vertex"]
        self.assertEqual(len(vertices), 672)
        self.assertEqual([int(fields[2]) for fields in vertices],
                         [index for index in range(28) for _ in range(24)])

    def test_malformed_rows_and_headers_are_rejected(self):
        text = self.native.decode("ascii")
        lines = text.splitlines()
        with self.assertRaisesRegex(ValueError, "exactly 704 rows"):
            corpus.parse_native(("\n".join(lines[:-1]) + "\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "exactly 704 rows"):
            corpus.parse_native((text + lines[DATA] + "\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "case rows are not in"):
            corpus.parse_native(("\n".join([lines[0]] + lines[1:DATA] + [lines[DATA + 1], lines[DATA]]
                                          + lines[DATA + 2:]) + "\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "malformed or reordered"):
            corpus.parse_native(("\n".join([lines[0], lines[2], lines[1]] + lines[3:]) + "\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "part_index is not the global|part order differs"):
            corpus.parse_native(("\n".join(lines[:DATA + corpus.CASE_COUNT + 4]
                                          + [lines[DATA + corpus.CASE_COUNT + 5], lines[DATA + corpus.CASE_COUNT + 4]]
                                          + lines[DATA + corpus.CASE_COUNT + 6:]) + "\n").encode("ascii"))
        vertex = DATA + corpus.CASE_COUNT + corpus.PART_COUNT
        with self.assertRaisesRegex(ValueError, "vertex order differs"):
            corpus.parse_native(("\n".join(lines[:vertex + 1] + [lines[vertex + 2], lines[vertex + 1]]
                                          + lines[vertex + 3:]) + "\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "header or JAR hash mismatch"):
            corpus.parse_native(text.replace(corpus.JAR_SHA, "0" * 64, 1).encode("ascii"))
        broken = lines[:]
        broken[DATA] = "\t".join(broken[DATA].split("\t")[:-1])
        with self.assertRaisesRegex(ValueError, "malformed case row"):
            corpus.parse_native(("\n".join(broken) + "\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "non-canonical integer"):
            corpus.parse_native(text.replace("\t7\t168\n", "\t07\t168\n", 1).encode("ascii"))
        with self.assertRaisesRegex(ValueError, "boolean must be 0/1"):
            corpus.parse_native(text.replace("\t0\t1\t0\t1\n", "\t0\t2\t0\t1\n", 1).encode("ascii"))
        lines_nan = lines[:]
        vertex_start = DATA + corpus.CASE_COUNT + corpus.PART_COUNT
        nan_fields = lines_nan[vertex_start].split("\t")
        nan_fields[6] = "7fc00000"
        lines_nan[vertex_start] = "\t".join(nan_fields)
        with self.assertRaisesRegex(ValueError, "non-finite float bits"):
            corpus.parse_native(("\n".join(lines_nan) + "\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "pose differs from P0"):
            corpus.parse_native(text.replace("\t00000000\t00000000\t00000000\t00000000\t00000000\t3d800000\t7\t168\n",
                                             "\t00000001\t00000000\t00000000\t00000000\t00000000\t3d800000\t7\t168\n",
                                             1).encode("ascii"))
        with self.assertRaisesRegex(ValueError, "rendered mask differs"):
            corpus.parse_native(text.replace("\t0\t1\t0\t0\n", "\t0\t1\t0\t1\n", 1).encode("ascii"))
        wrong_class_hash = lines[:]
        fields = wrong_class_hash[1].split(" ")
        fields[2] = "0" * 64
        wrong_class_hash[1] = " ".join(fields)
        with self.assertRaisesRegex(ValueError, "differs from the pinned JAR"):
            corpus.parse_native(("\n".join(wrong_class_hash) + "\n").encode("ascii"),
                                corpus.class_hashes(corpus.default_jar()))

    def test_audit_mismatch_is_rejected(self):
        jar = corpus.default_jar()
        hashes = corpus.class_hashes(jar)
        corpus.validate_audit(expected_stderr(), jar, hashes)
        mutated = expected_stderr().replace(b"AUDIT pose P0;", b"AUDIT pose P1;", 1)
        with self.assertRaisesRegex(ValueError, "native audit mismatch"):
            corpus.validate_audit(mutated, jar, hashes)

    def test_wrong_jar_and_failed_process_are_rejected(self):
        with tempfile.TemporaryDirectory() as local:
            wrong = Path(local) / "wrong.jar"
            wrong.write_bytes(b"not the pinned client jar")
            with self.assertRaisesRegex(ValueError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(wrong)
        with tempfile.TemporaryDirectory() as local:
            compiled = types.SimpleNamespace(returncode=0, stdout=b"", stderr=b"")
            failed = types.SimpleNamespace(returncode=1, stdout=b"", stderr=b"oracle exploded")
            with mock.patch.object(corpus.subprocess, "run", side_effect=[compiled, failed]):
                with self.assertRaisesRegex(ValueError, "native oracle failed"):
                    corpus.capture(corpus.default_jar(), Path(local))

    def test_changed_class_hash_and_wrong_jar_java_guard(self):
        with tempfile.TemporaryDirectory() as local:
            altered = Path(local) / "altered.jar"
            with zipfile.ZipFile(corpus.default_jar()) as source, zipfile.ZipFile(altered, "w") as target:
                for item in source.infolist():
                    data = source.read(item.filename)
                    if item.filename == "ko.class":
                        data += b"\x00"
                    target.writestr(item, data)
            self.assertNotEqual(corpus.class_hashes(altered)["ko"],
                                corpus.class_hashes(corpus.default_jar())["ko"])
            with self.assertRaisesRegex(ValueError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(altered)
            classes = Path(local) / "classes"
            build = subprocess.run(["javac", "--release", "8", "-encoding", "UTF-8",
                                    "-cp", str(corpus.default_jar()), "-d", str(classes),
                                    str(corpus.STUB), str(corpus.SOURCE)],
                                   capture_output=True, timeout=60)
            self.assertEqual(build.returncode, 0, build.stderr.decode("utf-8", "replace"))
            run = subprocess.run(["java", "-cp", str(classes) + os.pathsep + str(corpus.default_jar()),
                                  "EntityRenderOracle", str(altered), str(corpus.STUB)],
                                 capture_output=True, timeout=60)
            self.assertNotEqual(run.returncode, 0)
            self.assertTrue(run.stderr)

    def test_live_mutations_fail_exact_compare(self):
        stderr = expected_stderr()
        with tempfile.TemporaryDirectory() as local:
            fixture = Path(local) / "fixture"
            fixture.mkdir()
            (fixture / "native.tsv").write_bytes(self.native)
            (fixture / "provenance.md").write_bytes(self.provenance)
            (fixture / "audit.json").write_text(json.dumps(self.manifest))
            calls = []

            def fake_capture(jar, build):
                calls.append(1)
                return self.native, stderr

            with mock.patch.object(corpus, "FIXTURE", fixture), \
                    mock.patch.object(corpus, "capture", side_effect=fake_capture), \
                    mock.patch("builtins.print"):
                corpus.run(corpus.default_jar(), True, True)
                self.assertEqual(len(calls), 2)
                corpus.run(corpus.default_jar(), True, False)
                lines = self.native.decode("ascii").splitlines()
                mutations = {}
                vertex = DATA + corpus.CASE_COUNT + corpus.PART_COUNT
                fields = lines[vertex].split("\t")
                fields[6] = f"{int(fields[6], 16) ^ 1:08x}"
                unsigned = list(lines)
                unsigned[vertex] = "\t".join(fields)
                mutations["vertex-bit"] = ("\n".join(unsigned) + "\n").encode("ascii")
                fields = lines[vertex].split("\t")
                fields[9] = f"{int(fields[9], 16) ^ 1:08x}"
                uv = list(lines)
                uv[vertex] = "\t".join(fields)
                mutations["uv-1ulp"] = ("\n".join(uv) + "\n").encode("ascii")
                for name, mutated in mutations.items():
                    with mock.patch.object(corpus, "capture", side_effect=lambda j, b, m=mutated: (m, stderr)):
                        with self.assertRaisesRegex(ValueError, "differs at line"):
                            corpus.run(corpus.default_jar(), True, False)
                for name, mutated in (("rendered-mask", self.native.replace(b"\t0\t1\t0\t0\n", b"\t0\t1\t0\t1\n", 1)),
                                      ("pose", self.native.replace(b"\t00000000\t00000000\t00000000\t00000000\t00000000\t3d800000\t7\t168\n",
                                                                   b"\t00000001\t00000000\t00000000\t00000000\t00000000\t3d800000\t7\t168\n", 1)),
                                      ("case-order", b"\n".join(self.native.splitlines()[:DATA] + [self.native.splitlines()[DATA + 1], self.native.splitlines()[DATA]] + self.native.splitlines()[DATA + 2:]) + b"\n"),
                                      ("truncation", b"\n".join(self.native.splitlines()[:-1]) + b"\n")):
                    with mock.patch.object(corpus, "capture", side_effect=lambda j, b, m=mutated: (m, stderr)):
                        with self.assertRaises(ValueError):
                            corpus.run(corpus.default_jar(), True, False)

    def test_strict_runner_is_not_implemented_without_rust_probe(self):
        if (ROOT / "crates/beta-view/examples/mob_model_probe.rs").is_file():
            self.skipTest("Rust mob_model_probe is present; not_implemented guard is not applicable")
        result = subprocess.run(
            [sys.executable, "tools/parity/run.py", "entities-render", "--strict"],
            cwd=ROOT, capture_output=True, timeout=180)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not_implemented", (result.stdout + result.stderr).decode("utf-8", "replace"))


if __name__ == "__main__":
    unittest.main()
