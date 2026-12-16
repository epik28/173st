"""Integrity and guard tests for the native entities corpus (ENTITIES-001-C01)."""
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
DATA = 1 + len(corpus.CLASS_NAMES) + len(corpus.ROW_HEADERS) if False else 26
SCRIPT = ROOT / "tools/oracle/entities_corpus.py"
spec = importlib.util.spec_from_file_location("entities_corpus", SCRIPT)
corpus = importlib.util.module_from_spec(spec)
spec.loader.exec_module(corpus)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    return checksum(Path(path).read_bytes())


class EntitiesCorpusTests(unittest.TestCase):
    def setUp(self):
        self.native = (corpus.FIXTURE / "native.tsv").read_bytes()
        self.manifest = json.loads((corpus.FIXTURE / "audit.json").read_text())
        self.provenance = (corpus.FIXTURE / "provenance.md").read_bytes()

    def test_pins_match_committed_files(self):
        self.assertEqual(sha(corpus.JAR), corpus.JAR_SHA)
        self.assertEqual(sha(corpus.SOURCE), self.manifest["source_sha256"]["EntityMobOracle.java"])
        self.assertEqual(self.manifest["output_sha256"], checksum(self.native))
        self.assertEqual(self.manifest["capture_output_sha256"],
                         [checksum(self.native), checksum(self.native)])
        self.assertEqual(self.manifest["class_sha256"], corpus.class_hashes(corpus.JAR))
        self.assertEqual(len(self.manifest["class_sha256"]), len(corpus.CLASS_NAMES))
        self.assertEqual(self.manifest["method_signatures"], list(corpus.METHOD_SIGNATURES))
        self.assertEqual(corpus.provenance(self.manifest), self.provenance)
        self.assertEqual(self.manifest["case_count"], 64)
        self.assertEqual(self.manifest["row_count"], 472)

    def test_case_count_shape_and_order(self):
        rows = corpus.parse_native(self.native)
        self.assertEqual(len(rows), 472)
        summary = corpus.summarize(rows)
        self.assertEqual(summary["case_count"], 64)
        self.assertEqual(summary["row_type_counts"],
                         {"registry": 24, "damage": 64, "drops": 64, "wander": 64,
                          "target": 64, "ai": 64, "path": 64, "spawn": 64})
        registry = [fields for kind, fields in rows if kind == "registry"]
        registry_names = [fields[0] for fields in registry]
        self.assertEqual(registry_names, sorted(registry_names))
        in_scope = {f[0]: int(f[3]) for f in registry}
        for name in corpus.MOBS:
            self.assertEqual(in_scope[name], 1)
        self.assertEqual(sum(in_scope.values()), 4)
        case_rows = rows[24:]
        expected_order = corpus.expected_case_order()
        for index in range(64):
            block = case_rows[index * 7:(index + 1) * 7]
            self.assertEqual([kind for kind, _ in block], list(corpus.ROWTYPE_ORDER))
            for _, fields in block:
                self.assertEqual(fields[0], expected_order[index])
                self.assertEqual(fields[1], expected_order[index].split("|")[0])

    def test_malformed_rows_and_headers_are_rejected(self):
        text = self.native.decode("ascii")
        lines = text.splitlines()
        with self.assertRaisesRegex(ValueError, "truncated"):
            corpus.parse_native(("\n".join(lines[:-1]) + "\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "exactly 472 rows"):
            corpus.parse_native((text + lines[DATA] + "\n").encode("ascii"))
        swapped = lines[:]
        swapped[DATA], swapped[DATA + 1] = swapped[DATA + 1], swapped[DATA]
        with self.assertRaisesRegex(ValueError, "registry rows"):
            corpus.parse_native(("\n".join(swapped) + "\n").encode("ascii"))
        swapped = lines[:]
        swapped[1], swapped[2] = swapped[2], swapped[1]
        with self.assertRaisesRegex(ValueError, "malformed or reordered"):
            corpus.parse_native(("\n".join(swapped) + "\n").encode("ascii"))
        swapped = lines[:]
        swapped[DATA], swapped[DATA + 24] = swapped[DATA + 24], swapped[DATA]
        with self.assertRaisesRegex(ValueError, "registry rows must come first"):
            corpus.parse_native(("\n".join(swapped) + "\n").encode("ascii"))
        swapped = lines[:]
        swapped[DATA + 24], swapped[DATA + 31] = swapped[DATA + 31], swapped[DATA + 24]
        with self.assertRaisesRegex(ValueError, "lexicographic case order|expected damage"):
            corpus.parse_native(("\n".join(swapped) + "\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "header or JAR hash mismatch"):
            corpus.parse_native(text.replace(corpus.JAR_SHA, "0" * 64, 1).encode("ascii"))
        broken = lines[:]
        broken[DATA + 24] = "\t".join(broken[DATA + 24].split("\t")[:-1])
        with self.assertRaisesRegex(ValueError, "fields"):
            corpus.parse_native(("\n".join(broken) + "\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "non-canonical integer"):
            corpus.parse_native(text.replace("\t0\t0\tair\t20\t", "\t0\t00\tair\t20\t", 1).encode("ascii"))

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
                    corpus.capture(corpus.JAR, Path(local))

    def test_changed_class_hash_and_wrong_jar_java_guard(self):
        with tempfile.TemporaryDirectory() as local:
            altered = Path(local) / "altered.jar"
            with zipfile.ZipFile(corpus.JAR) as source, zipfile.ZipFile(altered, "w") as target:
                for item in source.infolist():
                    data = source.read(item.filename)
                    if item.filename == "sn.class":
                        data += b"\x00"
                    target.writestr(item, data)
            self.assertNotEqual(corpus.class_hashes(altered)["sn"], corpus.class_hashes(corpus.JAR)["sn"])
            with self.assertRaisesRegex(ValueError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(altered)
            classes = Path(local) / "classes"
            build = subprocess.run(["javac", "--release", "8", "-encoding", "UTF-8",
                                    "-cp", str(corpus.JAR), "-d", str(classes), str(corpus.SOURCE)],
                                   capture_output=True, timeout=60)
            self.assertEqual(build.returncode, 0, build.stderr.decode("utf-8", "replace"))
            run = subprocess.run(["java", "-cp", str(classes) + os.pathsep + str(corpus.JAR),
                                  "EntityMobOracle", str(altered)], capture_output=True, timeout=60)
            self.assertNotEqual(run.returncode, 0)
            self.assertTrue(run.stderr)

    def test_live_mutations_fail_exact_compare(self):
        stderr = b"".join(
            f"AUDIT {key} {value}\n".encode("ascii")
            for key, values in corpus.expected_audit(corpus.JAR, corpus.class_hashes(corpus.JAR)).items()
            for value in values)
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
                corpus.run(corpus.JAR, True, True)
                self.assertEqual(len(calls), 2)
                corpus.run(corpus.JAR, True, False)
                mutating = self.native.replace(b"4021000000000000", b"4021000000000001", 1)
                with mock.patch.object(corpus, "capture", side_effect=lambda j, b: (mutating, stderr)):
                    with self.assertRaisesRegex(ValueError, "differs from committed native.tsv"):
                        corpus.run(corpus.JAR, True, False)
                reordered = b"\n".join(self.native.split(b"\n")[:26][::-1] + self.native.split(b"\n")[26:])
                with mock.patch.object(corpus, "capture", side_effect=lambda j, b: (reordered, stderr)):
                    with self.assertRaises(ValueError):
                        corpus.run(corpus.JAR, True, False)
                altered_manifest = json.loads(json.dumps(self.manifest))
                altered_manifest["case_count"] = 63
                (fixture / "audit.json").write_text(json.dumps(altered_manifest))
                with self.assertRaisesRegex(ValueError, "live audit manifest differs"):
                    corpus.run(corpus.JAR, True, False)

    def test_strict_runner_is_not_implemented_without_rust_probe(self):
        if (ROOT / "crates/beta-core/examples/entities_probe.rs").is_file():
            self.skipTest("Rust entities_probe is present; not_implemented guard is not applicable")
        result = subprocess.run(
            [sys.executable, "tools/parity/run.py", "entities", "--strict"],
            cwd=ROOT, capture_output=True, timeout=180)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not_implemented", (result.stdout + result.stderr).decode("utf-8", "replace"))


class EntitiesV2CorpusTests(unittest.TestCase):
    """ENTITIES-004 v2 document: pins, strict parser and mutation guards."""

    def setUp(self):
        self.native = (corpus.FIXTURE / "native_v2.tsv").read_bytes()
        self.lines = self.native.decode("ascii").splitlines()
        self.data = corpus.HEADER_SIZE_V2

    def document(self, lines):
        return ("\n".join(lines) + "\n").encode("ascii")

    def test_v2_pins_shape_and_registry(self):
        corpus.verify_v2_header(self.native, corpus.JAR)
        rows = corpus.parse_native_v2(self.native)
        self.assertEqual(len(rows), corpus.EXPECTED_ROWS_V2)
        self.assertEqual(len(rows), 184)
        summary = corpus.summarize_v2(rows)
        self.assertEqual(summary["case_count"], 64)
        self.assertEqual(summary["row_type_counts"],
                         {"registry": 24, "wander": 32, "panic": 32, "target": 32,
                          "melee": 16, "leap": 16, "climb": 16, "arrow": 16})
        registry = [fields for kind, fields in rows if kind == "registry"]
        self.assertEqual([fields[0] for fields in registry], sorted(f[0] for f in registry))
        in_scope = {fields[0]: int(fields[3]) for fields in registry}
        self.assertEqual(sum(in_scope.values()), 8)
        for name in corpus.IN_SCOPE_V2:
            self.assertEqual(in_scope[name], 1)
        for name in ("Cow", "Chicken", "Spider", "Skeleton"):
            self.assertEqual(in_scope[name], 1)
        self.assertEqual(self.lines[0], corpus.HEADER_V2)
        self.assertEqual(len(corpus.CLASS_NAMES_V2), 25)

    def test_v2_truncated_missing_extra_and_reordered_rows_rejected(self):
        with self.assertRaisesRegex(ValueError, "truncated"):
            corpus.parse_native_v2(self.document(self.lines[:-1]))
        with self.assertRaisesRegex(ValueError, f"exactly {corpus.EXPECTED_ROWS_V2} rows"):
            corpus.parse_native_v2(self.document(self.lines + [self.lines[-1]]))
        swapped = list(self.lines)
        swapped[self.data + 24], swapped[self.data + 25] = swapped[self.data + 25], swapped[self.data + 24]
        with self.assertRaisesRegex(ValueError, "expected|lexicographic"):
            corpus.parse_native_v2(self.document(swapped))
        swapped = list(self.lines)
        swapped[self.data], swapped[self.data + 48] = swapped[self.data + 48], swapped[self.data]
        with self.assertRaisesRegex(ValueError, "registry rows must come first|expected"):
            corpus.parse_native_v2(self.document(swapped))
        broken = list(self.lines)
        broken[self.data + 24] = "\t".join(broken[self.data + 24].split("\t")[:-1])
        with self.assertRaisesRegex(ValueError, "fields"):
            corpus.parse_native_v2(self.document(broken))

    def test_v2_header_and_class_mutations_rejected(self):
        with self.assertRaisesRegex(ValueError, "header or JAR hash mismatch"):
            corpus.parse_native_v2(self.native.replace(corpus.JAR_SHA.encode(), b"0" * 64, 1))
        swapped = list(self.lines)
        swapped[1], swapped[2] = swapped[2], swapped[1]
        with self.assertRaisesRegex(ValueError, "malformed or reordered"):
            corpus.parse_native_v2(self.document(swapped))
        altered = list(self.lines)
        altered[1] = altered[1][:-1] + ("0" if altered[1][-1] != "0" else "1")
        corpus.parse_native_v2(self.document(altered))  # sha shape is still valid
        with self.assertRaisesRegex(ValueError, "class pin"):
            corpus.verify_v2_header(self.document(altered), corpus.JAR)
        with self.assertRaisesRegex(ValueError, "header or JAR hash mismatch"):
            corpus.verify_v2_header(self.native.replace(corpus.JAR_SHA.encode(), b"1" * 64, 1), corpus.JAR)
        unknown = list(self.lines)
        unknown[self.data] = "bogus" + unknown[self.data][5:]
        with self.assertRaisesRegex(ValueError, "unknown row type"):
            corpus.parse_native_v2(self.document(unknown))

    def test_v2_single_field_mutations(self):
        def mutate(index, old, new):
            line = self.lines[index]
            self.assertIn(old, line)
            changed = list(self.lines)
            changed[index] = line.replace(old, new, 1)
            return self.document(changed)

        registry_index = next(i for i, line in enumerate(self.lines)
                              if line.startswith("registry\tChicken\t"))
        with self.assertRaisesRegex(ValueError, "in_scope flag mismatch"):
            corpus.parse_native_v2(mutate(registry_index, "\t1", "\t0"))
        with self.assertRaisesRegex(ValueError, "non-canonical integer"):
            corpus.parse_native_v2(mutate(registry_index, "\t93\t", "\t093\t"))
        wander_index = next(i for i, line in enumerate(self.lines) if line.startswith("wander\tChicken|"))
        with self.assertRaisesRegex(ValueError, "case_id does not match"):
            corpus.parse_native_v2(mutate(wander_index, "Chicken|00000|0|air", "Chicken|00000|0|wall"))
        panic_index = next(i for i, line in enumerate(self.lines) if line.startswith("panic\tChicken|"))
        fields = self.lines[panic_index].split("\t")
        with self.assertRaisesRegex(ValueError, "8 lowercase hex"):
            corpus.parse_native_v2(mutate(panic_index, "\t" + fields[18] + "\t", "\tABCDF012\t"))
        arrow_index = next(i for i, line in enumerate(self.lines) if line.startswith("arrow\tSkeleton|"))
        arrow_fields = self.lines[arrow_index].split("\t")
        with self.assertRaisesRegex(ValueError, "16 lowercase hex"):
            corpus.parse_native_v2(mutate(arrow_index, "\t" + arrow_fields[12] + "\t", "\t" + "z" * 16 + "\t"))
        with self.assertRaisesRegex(ValueError, "unknown event token"):
            corpus.parse_native_v2(mutate(arrow_index, "sound:random.bow", "sound:random.bowx"))
        leap_index = next(i for i, line in enumerate(self.lines) if line.startswith("leap\tSpider|"))
        with self.assertRaisesRegex(ValueError, "leap flags"):
            corpus.parse_native_v2(mutate(leap_index, "\t1\t", "\t2\t"))

    def test_v2_wrong_jar_and_failed_process(self):
        with tempfile.TemporaryDirectory() as local:
            wrong = Path(local) / "wrong.jar"
            wrong.write_bytes(b"not the pinned client jar")
            with self.assertRaisesRegex(ValueError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(wrong)
        with tempfile.TemporaryDirectory() as local:
            compiled = types.SimpleNamespace(returncode=0, stdout=b"", stderr=b"")
            failed = types.SimpleNamespace(returncode=1, stdout=b"", stderr=b"oracle exploded")
            with mock.patch.object(corpus.subprocess, "run", side_effect=[compiled, failed]):
                with self.assertRaisesRegex(ValueError, "native v2 oracle failed"):
                    corpus.capture_v2(corpus.JAR, Path(local))

    def test_v2_live_compare_and_write(self):
        stderr = b"".join(
            f"AUDIT {key} {value}\n".encode("ascii")
            for key, values in corpus.expected_audit_v2(
                corpus.JAR, corpus.class_hashes(corpus.JAR, corpus.CLASS_NAMES_V2)).items()
            for value in values)
        with tempfile.TemporaryDirectory() as local:
            fixture = Path(local) / "fixture"
            fixture.mkdir()
            (fixture / "native_v2.tsv").write_bytes(self.native)
            calls = []

            def fake_capture(jar, build):
                calls.append(1)
                return self.native, stderr

            with mock.patch.object(corpus, "FIXTURE", fixture), \
                    mock.patch.object(corpus, "capture_v2", side_effect=fake_capture), \
                    mock.patch("builtins.print"):
                corpus.run_v2(corpus.JAR, True, True)
                self.assertEqual(len(calls), 2)
                corpus.run_v2(corpus.JAR, True, False)
                mutating = self.native.replace(b"\t40800000\t", b"\t40800001\t", 1)
                with mock.patch.object(corpus, "capture_v2", side_effect=lambda j, b: (mutating, stderr)):
                    with self.assertRaisesRegex(ValueError, "differs from committed native_v2.tsv"):
                        corpus.run_v2(corpus.JAR, True, False)

    def test_v2_runner_never_passes_without_v2_probe_document(self):
        # A probe that ignores --v2 and emits no v2 document stands for the
        # pre-ENTITIES-004 Rust side; the runner must report not_implemented.
        with tempfile.TemporaryDirectory() as tmp:
            stub = Path(tmp) / "entities_probe"
            stub.write_text("#!/bin/sh\nexit 0\n")
            stub.chmod(0o755)
            result = subprocess.run(
                [sys.executable, "tools/parity/entities_run.py", "--v2", "--timeout", "300"],
                cwd=ROOT, capture_output=True, timeout=900,
                env=dict(os.environ, BETA_ENTITIES_PROBE_OVERRIDE=str(stub)))
        text = (result.stdout + result.stderr).decode("utf-8", "replace")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not_implemented", text)
        self.assertNotIn("pass:", text)


if __name__ == "__main__":
    unittest.main()
