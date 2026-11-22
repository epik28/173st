"""Strict CRAFTS-001 comparator, runner and retained-evidence mutation tests."""
import json
from pathlib import Path
import unittest

from tools.parity import crafting_review, crafting_run
from tools.parity.run import exit_code


NATIVE = crafting_run.ROOT / crafting_run.NATIVE
PROBE_OUTPUT_LINES = 2 + crafting_run.EXPECTED_PROBE_ROWS


class CraftingRunnerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.native = NATIVE.read_bytes()
        cls.input = (crafting_run.ROOT / crafting_run.INPUT).read_bytes()
        cls.rows = crafting_run.checker.parse_native(cls.native)
        cls.report, cls.path = crafting_run.run_crafting(timeout=120)
        cls.probe = Path(cls.report["processes"]["rust-run"]["stdout"]).read_bytes()

    def _positive_indices(self, data):
        return [index for index, row in enumerate(data.splitlines()[2:], 2)
                if row.split(b"\t")[1] == b"positive"]

    def _edit_positive(self, mutate):
        rows = self.probe.splitlines(keepends=True)
        index = self._positive_indices(self.probe)[0]
        rows[index] = mutate(rows[index])
        return b"".join(rows)

    def test_frozen_fixture_and_byte_copy_are_unchanged(self):
        self.assertEqual(len(self.rows), 151)
        self.assertEqual(self.input, self.native)
        self.assertEqual(crafting_run.sha256(self.native),
                         "fd43f11455c9d138fc7dadc9595485bd1fc0341ae4aae4aef87888ccf4c47c49")

    def test_runner_passes_and_executes_both_sides_for_real(self):
        self.assertEqual(self.report["status"], "pass", self.report["reason"])
        self.assertEqual(self.report["case_count"], 151)
        self.assertEqual(self.report["mismatch_count"], 0)
        self.assertEqual(self.report["variant_disagreement_count"], 0)
        self.assertIsNone(self.report["first_mismatch"])
        self.assertIsNone(self.report["first_variant_disagreement"])
        self.assertEqual(self.report["probe_case_count"], 683)
        self.assertIn(b"PASS:", Path(self.report["processes"]["java-check"]["stdout"]).read_bytes())
        for label in ("java-check", "rust-build", "rust-run", "rust-repeat"):
            self.assertEqual(self.report["processes"][label]["returncode"], 0)
        self.assertEqual(len(self.probe.splitlines()), PROBE_OUTPUT_LINES)
        self.assertEqual(self.report["reference_output_sha256"], crafting_run.sha256(self.native))
        self.assertEqual(self.report["rust_output_sha256"], crafting_run.sha256(self.probe))
        self.assertEqual(self.report["rust_output_sha256"], self.report["rust_repeat_output_sha256"])
        self.assertEqual(self.report["class_sha256"],
                         json.loads((crafting_run.ROOT / crafting_run.AUDIT).read_text())["class_sha256"])
        self.assertEqual(self.report["probe_sha256"],
                         crafting_run.sha256((crafting_run.ROOT / crafting_run.PROBE).read_bytes()))
        self.assertEqual(self.report["fixture_sha256"], crafting_run.sha256(self.native))
        for label in crafting_run.REQUIRED_PROCESSES:
            self.assertIn(label, self.report["processes"])
            self.assertIn(label + ".stdout", self.report["log_paths"])
        self.assertGreater(self.report["duration_ms"], 0)

    def test_comparator_detects_changed_result_field(self):
        def mutate(row):
            fields = row.rstrip(b"\n").split(b"\t")
            fields[5] = str(int(fields[5]) + 1).encode("ascii")
            return b"\t".join(fields) + b"\n"
        result = crafting_run.compare(self.native, self._edit_positive(mutate), self.rows)
        self.assertEqual(result["mismatch_count"], 1)
        self.assertEqual(result["first_mismatch"]["recipe"], 0)
        self.assertGreater(result["variant_disagreement_count"], 0)

    def test_comparator_rejects_reordered_missing_and_extra_positive_rows(self):
        rows = self.probe.splitlines(keepends=True)
        first, second = self._positive_indices(self.probe)[:2]
        swapped = rows[:]
        swapped[first], swapped[second] = swapped[second], swapped[first]
        with self.assertRaisesRegex(crafting_run.CraftingError, "canonical recipe/variant order"):
            crafting_run.compare(self.native, b"".join(swapped), self.rows)
        without = rows[:first] + rows[first + 1:]
        with self.assertRaisesRegex(crafting_run.CraftingError, "685 lines"):
            crafting_run.compare(self.native, b"".join(without), self.rows)
        extra = rows[:first + 1] + [rows[first]] + rows[first + 1:]
        with self.assertRaisesRegex(crafting_run.CraftingError, "685 lines"):
            crafting_run.compare(self.native, b"".join(extra), self.rows)

    def test_comparator_rejects_wrong_sha_and_variant_disagreement(self):
        mutated = self.probe.replace(self.report["fixture_sha256"].encode("ascii"), b"0" * 64, 1)
        with self.assertRaisesRegex(crafting_run.CraftingError, "native SHA"):
            crafting_run.compare(self.native, mutated, self.rows)
        def mutate(row):
            fields = row.rstrip(b"\n").split(b"\t")
            fields[1] = b"count_one"
            return b"\t".join(fields) + b"\n"
        with self.assertRaisesRegex(crafting_run.CraftingError, "canonical recipe/variant order"):
            crafting_run.compare(self.native, self._edit_positive(mutate), self.rows)
        rows = self.probe.splitlines(keepends=True)
        duplicate = next(index for index, row in enumerate(rows[2:], 2)
                         if row.split(b"\t")[1] == b"count_one")
        fields = rows[duplicate].rstrip(b"\n").split(b"\t")
        fields[1] = b"positive"
        rows[duplicate] = b"\t".join(fields) + b"\n"
        with self.assertRaisesRegex(crafting_run.CraftingError,
                                    "canonical recipe/variant order|duplicate positive"):
            crafting_run.compare(self.native, b"".join(rows), self.rows)

    def test_single_variant_result_mutation_is_detected(self):
        rows = self.probe.splitlines(keepends=True)
        index = next(index for index, row in enumerate(rows[2:], 2)
                     if row.split(b"\t")[1] == b"count_one")
        fields = rows[index].rstrip(b"\n").split(b"\t")
        fields[5] = str(int(fields[5]) + 1).encode("ascii")
        rows[index] = b"\t".join(fields) + b"\n"
        result = crafting_run.compare(self.native, b"".join(rows), self.rows)
        self.assertEqual(result["mismatch_count"], 0)
        self.assertGreater(result["variant_disagreement_count"], 0)
        self.assertEqual(result["first_variant_disagreement"]["variant"], "count_one")

    def test_review_accepts_retained_report_and_rejects_all_mutations(self):
        self.assertEqual(crafting_review.verify_crafting(self.path)["status"], "pass")
        self.assertGreaterEqual(crafting_review.mutation_checks(self.path), 6)

    def test_strict_exit_code_never_hides_fail_error_or_not_implemented(self):
        self.assertEqual(exit_code("pass", True), 0)
        self.assertEqual(exit_code("pass", False), 0)
        for status in ("fail", "error", "not_implemented", "skip"):
            self.assertNotEqual(exit_code(status, True), 0, status)
        for status in ("fail", "error"):
            self.assertNotEqual(exit_code(status, False), 0, status)


if __name__ == "__main__":
    unittest.main()
