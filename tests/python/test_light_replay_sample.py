"""Integrity tests for the sampled-light replay comparison."""
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'tools/oracle/light_replay_sample_check.py'

spec = importlib.util.spec_from_file_location('light_replay_sample_check', SCRIPT)
checker = importlib.util.module_from_spec(spec)
spec.loader.exec_module(checker)


def row(edit, light=0, ids=0, metadata=0, material=0, combined=0, samples=250):
    return (f'interactive-replay\tedit-01\t{samples}\t{light}\t{ids}\t'
            f'{metadata}\t{material}\t{combined}')


@unittest.skipUnless(
    (ROOT / 'artifacts/light-replay/native.tsv').is_file(),
    'requires local ignored light-replay artifacts (captured in the Codex worktree)',
)
class LightReplaySampleTests(unittest.TestCase):
    def test_committed_pins_match(self):
        summary = json.loads(checker.SUMMARY.read_text())
        digest = lambda path: hashlib.sha256(Path(path).read_bytes()).hexdigest()
        self.assertEqual(digest(checker.JAR), summary['jar_sha256'])
        self.assertEqual(digest(checker.EDITS), summary['edits_sha256'])
        self.assertEqual(len(checker.HEADER.split('\t')), 8)

    def test_case_slices_require_23_cases(self):
        with self.assertRaisesRegex(ValueError, 'expected 23 native cases'):
            checker.case_slices(b'case\ta\tsteps=1\ncase\tb\tsteps=1\n')

    def test_case_slices_keep_every_row(self):
        capture = ''.join(
            f'case\ted{i}\tsteps=1\nsample\ted{i}\tedit-01\t0\t0\t0\t1\t0\t0\t0\t0\t15\t0\t15\n'
            for i in range(23)
        ).encode('ascii')
        slices = checker.case_slices(capture)
        self.assertEqual(len(slices), 23)
        self.assertTrue(all(slice.endswith(b'\n') for slice in slices))
        self.assertTrue(all(b'sample\ted' in slice for slice in slices))

    def test_wrong_jar_and_missing_capture_are_rejected(self):
        with mock.patch.object(checker, 'sha_file', return_value='0' * 64):
            with self.assertRaisesRegex(ValueError, 'wrong client JAR'):
                checker.check_pins()
        with mock.patch.object(checker, 'CAPTURE', ROOT / 'does-not-exist.tsv'):
            with self.assertRaisesRegex(ValueError, 'capture is missing'):
                checker.check_pins()

    def test_light_mismatch_fails_and_metadata_is_reported_separately(self):
        with tempfile.TemporaryDirectory(dir=checker.ARTIFACTS) as local:
            report = Path(local) / 'report.json'
            rows = [row(i + 1) for i in range(23)]
            rows[21] = row(22, metadata=31)
            with mock.patch('builtins.print'), \
                    mock.patch.object(checker, 'check_pins', return_value={
                        'capture_sha256': 'a' * 64, 'edits_sha256': 'b' * 64,
                    }), mock.patch.object(checker, 'CAPTURE') as capture, \
                    mock.patch.object(checker, 'case_slices', return_value=[None] * 23), \
                    mock.patch.object(checker, 'compare', return_value=rows), \
                    mock.patch.object(checker, 'REPORT', report):
                capture.read_bytes.return_value = b''
                self.assertEqual(checker.main(), 0)
            saved = json.loads(report.read_text())
            self.assertEqual(saved['light_mismatches'], {})
            self.assertEqual(saved['metadata_differences']['22']['metadata'], 31)
            self.assertEqual(saved['samples'], 5750)

            rows[0] = row(1, combined=1)
            with mock.patch('builtins.print'), \
                    mock.patch.object(checker, 'check_pins', return_value={
                        'capture_sha256': 'a' * 64, 'edits_sha256': 'b' * 64,
                    }), mock.patch.object(checker, 'CAPTURE') as capture, \
                    mock.patch.object(checker, 'case_slices', return_value=[None] * 23), \
                    mock.patch.object(checker, 'compare', return_value=rows), \
                    mock.patch.object(checker, 'REPORT', report):
                capture.read_bytes.return_value = b''
                self.assertEqual(checker.main(), 1)


if __name__ == '__main__':
    unittest.main()
