"""NET-001-C02 guard tests: exact native-row comparison, strict exit codes,
retained report evidence and rejection of every protocol mutation."""
import json
from pathlib import Path
from unittest.mock import patch
import unittest

from tools.oracle import network_codec_corpus
from tools.parity import network_review, network_run

ROOT = network_run.ROOT


def _jar_available() -> bool:
    try:
        return network_run.configured_jar(ROOT).is_file()
    except (OSError, ValueError):
        return False


class NetworkComparisonTests(unittest.TestCase):
    def test_expected_stream_is_the_complete_pinned_native(self):
        reference = network_run.fixture_reference(ROOT)
        expected = network_run.expected_probe_bytes(reference)
        self.assertEqual(expected, (ROOT / "tests/fixtures/network/native.tsv").read_bytes())
        parsed = network_codec_corpus.parse_native(expected, reference["input_cases"])
        self.assertEqual(len(parsed["rows"]), 42)
        self.assertEqual(reference["counts"]["codec"], 33)
        self.assertEqual(reference["counts"]["stream"], 2)
        self.assertEqual(reference["counts"]["reject"], 6)
        self.assertEqual(reference["counts"]["truncated"], 1)

    def test_compare_is_exact_and_reports_the_first_difference(self):
        expected = b"a\nb\nc\n"
        self.assertEqual(network_run.compare(expected, expected),
                         {"mismatch_count": 0, "first_mismatch": None})
        changed = network_run.compare(expected, b"a\nB\nc\n")
        self.assertEqual(changed["mismatch_count"], 1)
        self.assertEqual(changed["first_mismatch"]["line"], 1)
        self.assertEqual(changed["first_mismatch"]["native"], "b")
        self.assertEqual(changed["first_mismatch"]["rust"], "B")
        self.assertEqual(changed["first_mismatch"]["byte_offset"], 2)
        extra = network_run.compare(expected, expected + b"d\n")
        # Split on LF: the appended line plus the shifted terminator slot differ.
        self.assertEqual(extra["mismatch_count"], 2)
        self.assertEqual(extra["first_mismatch"]["line"], 3)
        self.assertEqual(extra["first_mismatch"]["native"], "")
        self.assertEqual(extra["first_mismatch"]["rust"], "d")
        # CR/LF differences are byte differences, not normalised away.
        self.assertEqual(network_run.compare(b"a\n", b"a\r\n")["mismatch_count"], 1)

    def test_probe_status_and_strict_exit_codes(self):
        with patch.object(network_run, "PROBE",
                          Path("crates/beta-protocol/examples/absent.rs")):
            status, reason = network_run.probe_status(ROOT)
        self.assertEqual(status, "not_implemented")
        self.assertIn("absent", reason)
        self.assertEqual(network_run.probe_status(ROOT)[0], "available")
        self.assertEqual(network_run.exit_code([{"status": "pass"}], strict=True), 0)
        self.assertEqual(network_run.exit_code([{"status": "not_implemented"}], strict=True), 1)
        self.assertEqual(network_run.exit_code([{"status": "not_implemented"}], strict=False), 0)
        self.assertEqual(network_run.exit_code([{"status": "fail"}], strict=False), 1)
        self.assertEqual(network_run.exit_code([{"status": "pass"}, {"status": "error"}],
                                               strict=False), 1)

    def test_fixture_and_jar_references_are_pinned(self):
        reference = network_run.fixture_reference(ROOT)
        self.assertEqual(reference["fixture_sha256"]["input.tsv"],
                         "d04580fcae963df30237f6ea84151e450d2df10c585dc2e51f457f56bf6b751a")
        self.assertEqual(reference["fixture_sha256"]["native.tsv"],
                         "c744230b1c5f2067e155e31ff41b831f5faf59f4cd9fd28ab1c872efa50aa88e")
        jar = network_run.jar_reference(ROOT)
        self.assertEqual(jar["sha256"], network_codec_corpus.JAR_SHA)
        with patch.object(network_run, "JAR_SHA", "0" * 64):
            with self.assertRaises(network_run.NetworkRunError):
                network_run.jar_reference(ROOT)

    def test_missing_jar_is_not_success(self):
        with patch.object(network_run, "configured_jar",
                          side_effect=network_run.NetworkRunError("client JAR not configured")):
            report, path = network_run.run_network(root=ROOT)
        self.assertEqual(report["status"], "error")
        self.assertIn("JAR", report["reason"])
        self.assertEqual(network_run.exit_code([report], strict=True), 1)
        self.assertTrue(path.is_file())


@unittest.skipUnless(_jar_available(), "pinned client JAR not configured")
class NetworkRunnerEvidenceTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.report, cls.path = network_run.run_network(timeout=300)

    def test_real_probe_reproduces_the_native_rows(self):
        self.assertEqual(self.report["status"], "pass", self.report["reason"])
        self.assertEqual(self.report["executions"], 2)
        self.assertEqual(self.report["mismatch_count"], 0)
        self.assertIsNone(self.report["first_mismatch"])
        self.assertEqual(self.report["rust_output_sha256"],
                         self.report["rust_repeat_output_sha256"])
        self.assertEqual(self.report["reference_output_sha256"],
                         self.report["fixture_native_sha256"])
        self.assertEqual(self.report["case_count"], 42)
        self.assertEqual(self.report["case_kinds"],
                         {"codec": 33, "stream": 2, "reject": 6, "truncated": 1})
        self.assertEqual(self.report["registry_rows"], 57)

    def test_report_retains_required_metadata_and_artifacts(self):
        for key in ("reference_jar_sha256", "probe_binary_sha256",
                    "fixture_input_sha256", "fixture_native_sha256",
                    "fixture_registry_sha256", "fixture_provenance_sha256",
                    "fixture_audit_sha256", "input_sha256", "reference_output_sha256",
                    "rust_output_sha256", "rust_repeat_output_sha256", "mismatch_count",
                    "first_mismatch", "build_duration_ms", "execution_durations_ms",
                    "duration_ms"):
            self.assertIn(key, self.report)
        self.assertEqual(self.report["reference_jar_sha256"], network_codec_corpus.JAR_SHA)
        self.assertEqual(len(self.report["probe_binary_sha256"]), 64)
        self.assertEqual(len(self.report["execution_durations_ms"]), 2)
        for key in ("input", "expected", "probe_binary", "first_stdout", "second_stdout",
                    "first_stderr", "second_stderr", "build_stdout", "build_stderr"):
            path = Path(self.report["log_paths"][key])
            if not path.is_absolute():
                path = self.path.parent / path
            self.assertTrue(path.is_file(), key)
        saved = json.loads(self.path.read_text())
        self.assertEqual(saved["status"], "pass")
        self.assertEqual(saved["source_hashes"], saved["source_hashes_after"])

    def test_review_accepts_report_and_rejects_field_mutations(self):
        reviewed = network_review.verify_report(self.path)
        self.assertEqual(reviewed["status"], "pass")
        self.assertEqual(reviewed["mismatch_count"], 0)
        for name, mutated in network_review.report_mutations(self.report).items():
            with self.subTest(mutation=name), self.assertRaises(ValueError):
                network_review.verify_report(self.path, report=mutated)

    def test_review_protocol_rejects_artifact_stream_and_input_mutations(self):
        summary = network_review.protocol(self.path)
        self.assertEqual(summary["failures"], [])
        kinds = {result["kind"] for result in summary["results"]}
        for required in ("report-mismatch-count-one", "report-jar-hash",
                         "report-source-hash", "artifact-rust-output-appended",
                         "artifact-probe-binary-truncated", "stream-id", "stream-side",
                         "stream-payload-byte", "stream-field", "stream-stream-order",
                         "stream-ef-h", "stream-ef-g", "input-string-over-max",
                         "input-ef-h-vs-g"):
            self.assertIn(required, kinds)


@unittest.skipUnless(_jar_available(), "pinned client JAR not configured")
class NetworkMissingProbeTests(unittest.TestCase):
    def test_absent_probe_is_not_implemented_and_strict_nonzero(self):
        with patch.object(network_run, "PROBE",
                          Path("crates/beta-protocol/examples/absent.rs")):
            report, path = network_run.run_network()
            self.assertEqual(report["status"], "not_implemented")
            self.assertFalse(report["probe_present"])
            self.assertIsNone(report["mismatch_count"])
            self.assertIsNone(report["first_mismatch"])
            self.assertEqual(report["executions"], 0)
            self.assertIsNone(report["probe_binary_sha256"])
            self.assertEqual(network_run.exit_code([report], strict=True), 1)
            reviewed = network_review.verify_report(path)
            self.assertEqual(reviewed["status"], "not_implemented")
            self.assertFalse(reviewed["probe"])
        # Once the probe is back, the not_implemented report must be rejected.
        with self.assertRaises(ValueError):
            network_review.verify_report(path)


if __name__ == "__main__":
    unittest.main()
