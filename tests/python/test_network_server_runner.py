"""NET-002-C02 guard tests: exact per-document byte comparison, strict exit
codes, retained report evidence and rejection of every protocol mutation."""
import json
from pathlib import Path
import sys
import tempfile
from unittest.mock import patch
import unittest

from tools.parity import network_server_review, network_server_run
from tools.parity.run import run_process
from tools.oracle import network_server_corpus as nsc

ROOT = network_server_run.ROOT


def _jar_available() -> bool:
    try:
        return network_server_run.configured_jar().is_file()
    except (OSError, ValueError):
        return False


class NetworkServerComparisonTests(unittest.TestCase):
    def test_compare_is_exact_and_reports_the_first_difference(self):
        expected = b"a\nb\nc\n"
        self.assertEqual(network_server_run.compare(expected, expected),
                         {"mismatch_count": 0, "first_mismatch": None})
        changed = network_server_run.compare(expected, b"a\nB\nc\n")
        self.assertEqual(changed["mismatch_count"], 1)
        self.assertEqual(changed["first_mismatch"]["line"], 1)
        self.assertEqual(changed["first_mismatch"]["native"], "b")
        self.assertEqual(changed["first_mismatch"]["rust"], "B")
        self.assertEqual(changed["first_mismatch"]["byte_offset"], 2)
        extra = network_server_run.compare(expected, expected + b"d\n")
        self.assertEqual(extra["mismatch_count"], 2)
        # CR/LF is a byte difference, never normalized away.
        self.assertEqual(network_server_run.compare(b"a\n", b"a\r\n")["mismatch_count"], 1)

    def test_fixture_and_jar_references_are_pinned(self):
        reference = network_server_run.fixture_reference(ROOT)
        self.assertEqual(reference["sha256"], {
            "dispatch.tsv": "d77de3fa2eab8464868c38ef9432d28fd714aafa2643d32a562b5c02671121c7",
            "loopback.tsv": "d7090bb3e4878da604ef98909781c71d18b2045c18602296d531c8ea9a7a6719",
            "chunk_apply.tsv": "b2bc861f2c8fe7c790b3d12b4378adb166c1d2c7354837b0d438cf1cdab2e7fb",
            "provenance.json": "d7007fd6a2306b019404776ceebedb18c1a8e8eda426fd9072763ab6ce415cee",
            "audit.json": "218cba5dcb173a3a80c9f0c5740e97ca71eeb1d9a0639ebb0496e5e2d2a05aba",
        })
        self.assertEqual(reference["counts"], {
            "dispatch_rows": 57, "loopback_packets": 13, "loopback_dispatch_rows": 11,
            "chunk_cases": 3, "chunk_se_cases": 2, "chunk_no_se_cases": 1,
            "packet_classes": 57, "guard_classes": 73})
        if _jar_available():
            jar = network_server_run.jar_reference(ROOT)
            self.assertEqual(jar["sha256"], nsc.JAR_SHA)
            self.assertEqual(jar["class_sha256"], json.loads(
                (ROOT / "tests/fixtures/network_server/provenance.json").read_text()
            )["class_sha256"])

    def test_jar_reference_rejects_a_wrong_pin(self):
        if not _jar_available():
            self.skipTest("pinned client JAR not configured")
        with patch.object(network_server_run.nsc, "JAR_SHA", "0" * 64):
            with self.assertRaises(network_server_run.NetworkServerRunError):
                network_server_run.jar_reference(ROOT)

    def test_probe_status_and_strict_exit_codes(self):
        with patch.object(network_server_run, "PROBE",
                          Path("crates/beta-protocol/examples/absent.rs")):
            status, reason = network_server_run.probe_status(ROOT)
        self.assertEqual(status, "not_implemented")
        self.assertIn("absent", reason)
        self.assertEqual(network_server_run.probe_status(ROOT)[0], "available")
        self.assertEqual(network_server_run.exit_code("pass", strict=True), 0)
        self.assertEqual(network_server_run.exit_code("not_implemented", strict=True), 1)
        self.assertEqual(network_server_run.exit_code("not_implemented", strict=False), 0)
        self.assertEqual(network_server_run.exit_code("error", strict=False), 1)
        self.assertEqual(network_server_run.exit_code("fail", strict=False), 1)

    def test_missing_jar_is_not_success(self):
        with patch.object(network_server_run, "jar_reference",
                          side_effect=network_server_run.NetworkServerRunError(
                              "client JAR not configured")):
            report, path = network_server_run.run_network_server(root=ROOT)
        self.assertEqual(report["status"], "error")
        self.assertIn("JAR", report["reason"])
        self.assertEqual(network_server_run.exit_code(report["status"], strict=True), 1)
        self.assertTrue(path.is_file())

    def test_limits_are_pinned_and_enforced(self):
        counts = network_server_review._limits()
        self.assertEqual(len(nsc.PACKET_CLASSES), 57)
        self.assertEqual(counts["dispatch_rows"], 57)
        self.assertLessEqual(len(nsc.LOOPBACK_SEQUENCE) + 1, 20)
        self.assertEqual(counts["loopback_packets"], 13)
        self.assertLessEqual(sum(1 for case in nsc.CHUNK_CASES if case["se"]), 2)
        with patch.object(network_server_review.nsc, "LOOPBACK_SEQUENCE", [0] * 20):
            with self.assertRaises(ValueError):
                network_server_review._limits()
        with patch.object(network_server_review.nsc, "PACKET_CLASSES", {0: "lz"}):
            with self.assertRaises(ValueError):
                network_server_review._limits()

    def test_document_mutations_are_semantically_rejected(self):
        reference = network_server_run.fixture_reference(ROOT)
        mutations = network_server_review.document_mutations(reference)
        required = {"loopback-side", "loopback-lz-row", "loopback-reordered",
                    "loopback-limit", "chunk-se-ef-order", "chunk-array-order",
                    "chunk-nibble-permutation", "chunk-limit",
                    "dispatch-lz-handler", "dispatch-limit"}
        self.assertLessEqual(required, set(mutations))
        parser = {"loopback": nsc.parse_loopback, "chunk": nsc.parse_chunk,
                  "dispatch": nsc.parse_dispatch}
        for name, mutation in mutations.items():
            raw = mutation["bytes"]
            with self.subTest(mutation=name):
                with self.assertRaises(ValueError):
                    parser[mutation["kind"]](raw)
                with self.assertRaises(ValueError):
                    nsc.fixture_check(**{mutation["override"]: raw})
        case = next(case for case in nsc.CHUNK_CASES if case["name"] == "section-y32")
        canonical = nsc.digest(nsc.chunk_payload(case))
        for kind in ("array-order", "nibble-permutation"):
            self.assertNotEqual(
                nsc.digest(network_server_review._payload_variant(case, kind)), canonical)

    def test_timeout_is_recorded_and_never_success(self):
        with tempfile.TemporaryDirectory() as directory:
            result = run_process([sys.executable, "-c", "import time; time.sleep(5)"],
                                 cwd=ROOT, directory=Path(directory),
                                 label="timeout", timeout=0.1)
        self.assertTrue(result["timeout"])
        self.assertIn("timeout", result["error"])
        self.assertIsNone(result["returncode"])


@unittest.skipUnless(_jar_available(), "pinned client JAR not configured")
class NetworkServerRunnerEvidenceTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.report, cls.path = network_server_run.run_network_server(timeout=300)

    def test_real_probe_reproduces_both_documents(self):
        self.assertEqual(self.report["status"], "pass", self.report["reason"])
        self.assertEqual(self.report["document_count"], 2)
        self.assertEqual(self.report["mismatch_count"], 0)
        self.assertIsNone(self.report["first_mismatch"])
        self.assertEqual(self.report["reference_jar_sha256"], nsc.JAR_SHA)
        self.assertEqual(len(self.report["probe_binary_sha256"]), 64)
        for name in ("loopback", "chunk"):
            entry = self.report["documents"][name]
            self.assertEqual(entry["executions"], 2)
            self.assertEqual(entry["mismatch_count"], 0)
            self.assertIsNone(entry["first_mismatch"])
            self.assertEqual(entry["output_sha256"], entry["repeat_output_sha256"])
            self.assertEqual(entry["output_sha256"], entry["fixture_sha256"])
            self.assertEqual(len(entry["durations_ms"]), 2)

    def test_report_retains_required_metadata_and_artifacts(self):
        for key in ("reference_jar_sha256", "reference_class_sha256", "fixture_sha256",
                    "counts", "probe_binary_sha256", "rust_revision", "rust_dirty",
                    "build_duration_ms", "documents", "mismatch_count", "first_mismatch",
                    "duration_ms", "log_paths"):
            self.assertIn(key, self.report)
        self.assertEqual(self.report["reference_class_sha256"], json.loads(
            (ROOT / "tests/fixtures/network_server/provenance.json").read_text()
        )["class_sha256"])
        for key in ("build_stdout", "build_stderr", "probe_binary"):
            path = Path(self.report["log_paths"][key])
            if not path.is_absolute():
                path = self.path.parent / path
            self.assertTrue(path.is_file(), key)
        for name, entry in self.report["documents"].items():
            for repeat in ("first", "second"):
                for stream in ("stdout", "stderr"):
                    path = Path(entry["log_paths"][repeat][stream])
                    if not path.is_absolute():
                        path = self.path.parent / path
                    self.assertTrue(path.is_file(), (name, repeat, stream))
        saved = json.loads(self.path.read_text())
        self.assertEqual(saved["status"], "pass")
        self.assertEqual(saved["source_hashes"], saved["source_hashes_after"])

    def test_review_accepts_report_and_rejects_field_mutations(self):
        self.assertEqual(network_server_review.verify_report(self.path), 0)
        for name, mutated in network_server_review.report_mutations(self.report).items():
            with self.subTest(mutation=name), self.assertRaises(ValueError):
                network_server_review.verify_report(self.path, report=mutated)

    def test_review_protocol_rejects_artifacts_and_documents(self):
        summary = network_server_review.protocol(self.path)
        self.assertEqual(summary["failures"], [])
        kinds = {result["kind"] for result in summary["results"]}
        for required in ("report-process-timeout", "report-process-returncode",
                         "report-document-duration-negative",
                         "report-status-not-implemented", "report-jar-hash",
                         "report-source-hash", "artifact-loopback-side",
                         "artifact-loopback-reorder", "artifact-chunk-nibble",
                         "artifact-probe-binary-truncated",
                         "document-loopback-side", "document-loopback-lz-row",
                         "document-loopback-reordered", "document-loopback-limit",
                         "document-chunk-se-ef-order", "document-chunk-array-order",
                         "document-chunk-nibble-permutation", "document-chunk-limit",
                         "document-dispatch-lz-handler", "document-dispatch-limit"):
            self.assertIn(required, kinds)


@unittest.skipUnless(_jar_available(), "pinned client JAR not configured")
class NetworkServerMissingProbeTests(unittest.TestCase):
    def test_absent_probe_is_not_implemented_and_strict_nonzero(self):
        with patch.object(network_server_run, "PROBE",
                          Path("crates/beta-protocol/examples/absent.rs")):
            report, path = network_server_run.run_network_server()
            self.assertEqual(report["status"], "not_implemented")
            self.assertFalse(report["probe_present"])
            self.assertIsNone(report["mismatch_count"])
            self.assertIsNone(report["first_mismatch"])
            self.assertIsNone(report["probe_binary_sha256"])
            self.assertEqual(network_server_run.exit_code(report["status"], strict=True), 1)
            self.assertEqual(network_server_review.verify_report(path), 0)
        # Once the probe is back, the not_implemented report must be rejected.
        with self.assertRaises(ValueError):
            network_server_review.verify_report(path)


if __name__ == "__main__":
    unittest.main()
