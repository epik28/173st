"""REDSTONE-001-C02 guard tests: complete-stream comparison, strict exit codes,
retained report evidence and rejection of every synthetic mutation."""
import json
from pathlib import Path
from unittest.mock import patch
import unittest

from tools.oracle import redstone_corpus
from tools.parity import redstone_review, redstone_run

ROOT = redstone_run.ROOT


class RedstoneStreamTests(unittest.TestCase):
    def test_expected_stream_is_the_complete_pinned_native(self):
        for suite in ("core", "extended"):
            raw = redstone_run.expected_probe_bytes(suite)
            self.assertEqual(raw, (ROOT / redstone_run.SUITES[suite] / "native.tsv").read_bytes())
            parsed = redstone_corpus.parse_native(raw, redstone_corpus.SUITES[suite][0])
            self.assertGreater(parsed["event_count"], 0)
            for row in ("event\tschedule\t", "event\tnotify\t", "event\tsetmeta\t",
                        "\npower\t", "\nstate\t", "\ntiles\t", "\nqueue\t",
                        "\nidentities\t", "\nsummary\t", "\n#totals\t"):
                self.assertIn(row.encode("ascii"), raw, msg=f"{suite}: {row!r}")

    def test_compare_is_exact_and_reports_the_first_difference(self):
        expected = b"a\nb\nc\n"
        self.assertEqual(redstone_run.compare(expected, expected),
                         {"mismatch_count": 0, "first_mismatch": None})
        changed = redstone_run.compare(expected, b"a\nB\nc\n")
        self.assertEqual(changed["mismatch_count"], 1)
        self.assertEqual(changed["first_mismatch"]["line"], 1)
        self.assertEqual(changed["first_mismatch"]["native"], "b")
        self.assertEqual(changed["first_mismatch"]["rust"], "B")
        self.assertEqual(changed["first_mismatch"]["byte_offset"], 2)
        extra = redstone_run.compare(expected, expected + b"d\n")
        # Split on LF: the appended line plus the shifted terminator slot differ.
        self.assertEqual(extra["mismatch_count"], 2)
        self.assertEqual(extra["first_mismatch"]["line"], 3)
        self.assertEqual(extra["first_mismatch"]["native"], "")
        self.assertEqual(extra["first_mismatch"]["rust"], "d")
        # CR/LF differences are byte differences, not normalised away.
        self.assertEqual(redstone_run.compare(b"a\n", b"a\r\n")["mismatch_count"], 1)

    def test_probe_status_and_strict_exit_codes(self):
        with patch.object(redstone_run, "PROBE", Path("crates/beta-core/examples/absent.rs")):
            status, reason = redstone_run.probe_status(ROOT)
        self.assertEqual(status, "not_implemented")
        self.assertIn("absent", reason)
        self.assertEqual(redstone_run.probe_status(ROOT)[0], "available")
        self.assertEqual(redstone_run.exit_code([{"status": "pass"}], strict=True), 0)
        self.assertEqual(redstone_run.exit_code([{"status": "not_implemented"}], strict=True), 1)
        self.assertEqual(redstone_run.exit_code([{"status": "not_implemented"}], strict=False), 0)
        self.assertEqual(redstone_run.exit_code([{"status": "skip"}], strict=False), 0)
        self.assertEqual(redstone_run.exit_code([{"status": "fail"}], strict=False), 1)
        self.assertEqual(redstone_run.exit_code([{"status": "pass"}, {"status": "error"}],
                                                strict=False), 1)

    def test_every_named_stream_mutation_fails_the_strict_comparison(self):
        self.assertEqual(redstone_run.probe_status(ROOT)[0], "available")
        for suite in ("core", "extended"):
            native = (ROOT / redstone_run.SUITES[suite] / "native.tsv").read_bytes()
            mutations = redstone_review.stream_mutations(native)
            self.assertGreaterEqual(len(mutations), 6)
            for name, mutated in mutations.items():
                with self.subTest(suite=suite, mutation=name):
                    self.assertNotEqual(mutated, native)
                    self.assertGreater(redstone_run.compare(mutated, native)["mismatch_count"], 0)
                    with self.assertRaises(ValueError):
                        redstone_corpus.fixture_check(suite, raw_override=mutated)
        extended = redstone_review.stream_mutations(
            (ROOT / redstone_run.SUITES["extended"] / "native.tsv").read_bytes())
        self.assertIn("burnout-threshold-8-to-7", extended)


class RedstoneRunnerEvidenceTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        reports, run_dir = redstone_run.run_redstone(suites=("core",))
        cls.report = reports["core"]
        cls.path = run_dir / "core/report.json"

    def test_real_probe_reproduces_the_native_stream(self):
        self.assertEqual(self.report["status"], "pass", self.report["reason"])
        self.assertEqual(self.report["executions"], 2)
        self.assertEqual(self.report["mismatch_count"], 0)
        self.assertIsNone(self.report["first_mismatch"])
        self.assertEqual(self.report["rust_output_sha256"],
                         self.report["rust_repeat_output_sha256"])
        self.assertEqual(self.report["reference_output_sha256"],
                         self.report["fixture_native_sha256"])
        self.assertEqual(self.report["case_count"], 9)
        self.assertEqual(self.report["step_count"], 47)
        self.assertEqual(self.report["event_count"], 653)
        saved = json.loads(self.path.read_text())
        self.assertEqual(saved["status"], "pass")
        self.assertTrue(saved["source_hashes"])
        self.assertEqual(saved["source_hashes"], saved["source_hashes_after"])

    def test_review_accepts_report_and_rejects_mutations(self):
        reviewed = redstone_review.verify_report(self.path)
        self.assertEqual(reviewed["status"], "pass")
        self.assertEqual(reviewed["mismatch_count"], 0)
        mutations = redstone_review.report_mutations(self.report)
        self.assertIn("burnout-threshold-8-to-7", mutations)
        self.assertNotEqual(
            mutations["burnout-threshold-8-to-7"]["source_hashes"]["crates/beta-core/src/redstone.rs"],
            self.report["source_hashes"]["crates/beta-core/src/redstone.rs"])
        for name, mutated in mutations.items():
            with self.subTest(mutation=name), self.assertRaises(ValueError):
                redstone_review.verify_report(self.path, report=mutated)

    def test_review_protocol_rejects_artifact_and_stream_mutations(self):
        summary = redstone_review.protocol(self.path)
        self.assertEqual(summary["failures"], [])
        kinds = {result["kind"] for result in summary["results"]}
        for required in ("artifact-rust-output-appended", "artifact-probe-binary-truncated",
                         "report-mismatch-count-one", "report-source-hash",
                         "stream-notify-swapped", "stream-due-plus-one",
                         "stream-due-minus-one", "stream-schedule-withheld",
                         "stream-wire-meta-plus-one", "stream-wire-meta-minus-one"):
            self.assertIn(required, kinds)


class RedstoneMissingProbeTests(unittest.TestCase):
    def test_absent_probe_is_not_implemented_and_strict_nonzero(self):
        with patch.object(redstone_run, "PROBE", Path("crates/beta-core/examples/absent.rs")):
            reports, run_dir = redstone_run.run_redstone(suites=("core",))
            report = reports["core"]
            self.assertEqual(report["status"], "not_implemented")
            self.assertFalse(report["probe_present"])
            self.assertIsNone(report["mismatch_count"])
            self.assertIsNone(report["first_mismatch"])
            self.assertEqual(report["executions"], 0)
            self.assertIsNone(report["rust_binary_sha256"])
            self.assertEqual(redstone_run.exit_code(reports.values(), strict=True), 1)
            reviewed = redstone_review.verify_report(run_dir / "core/report.json")
            self.assertEqual(reviewed["status"], "not_implemented")
            self.assertFalse(reviewed["probe"])
        # Once the probe is back, the not_implemented report must be rejected.
        with self.assertRaises(ValueError):
            redstone_review.verify_report(run_dir / "core/report.json")


if __name__ == "__main__":
    unittest.main()
