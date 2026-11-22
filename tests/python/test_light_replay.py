""" Integrity tests for the recorded interactive light-edit replay contract. """
import hashlib
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'tools/oracle/light_replay_check.py'
FIXTURE = ROOT / 'tests/fixtures/light_replay'

spec = importlib.util.spec_from_file_location('light_replay_check', SCRIPT)
replay = importlib.util.module_from_spec(spec)
spec.loader.exec_module(replay)


@unittest.skipUnless(
    (ROOT / 'artifacts/light-replay/native.tsv').is_file(),
    'requires local ignored light-replay artifacts (captured in the Codex worktree)',
)
class LightReplayFixtureTests(unittest.TestCase):
    def test_pins_match_committed_files(self):
        summary = json.loads((FIXTURE / 'summary.json').read_text())
        sha = lambda path: hashlib.sha256(Path(path).read_bytes()).hexdigest()
        self.assertEqual(summary['jar_sha256'], sha(replay.JAR))
        self.assertEqual(summary['edits_sha256'], sha(FIXTURE / 'edits.tsv'))
        self.assertEqual(summary['trace_sha256'], sha(replay.TRACE))
        for name, digest in summary['source_sha256'].items():
            self.assertEqual(digest, sha(replay.SOURCE / name))
        self.assertEqual(len(summary['source_sha256']), len(replay.SOURCES))
        self.assertEqual(len(summary['capture_sha256']), 64)

    def test_edit_list_shape_and_sequence(self):
        edits = (FIXTURE / 'edits.tsv').read_text(encoding='ascii')
        steps = replay.parse_edits(edits)
        self.assertEqual(len(steps), 23)
        self.assertEqual([i + 1 for i, step in enumerate(steps)
                          if step[0] == 'remove'], [16, 22])
        self.assertEqual(steps[0], ('place', -9, 66, -3, 0, 1, 0))
        self.assertEqual(steps[-1], ('place', 0, 69, 0, 0, 1, 0))
        for step in steps:
            self.assertIn(step[4], (0, 1, 17))

    def test_malformed_edit_rows_are_rejected(self):
        edits = (FIXTURE / 'edits.tsv').read_text(encoding='ascii')
        with self.assertRaisesRegex(ValueError, 'invalid pinned edit row'):
            replay.parse_edits(edits.replace('place\t-9\t66\t-3\t0\t1\t0',
                                             'place\t-9\t66\t-3\t0\t1', 1))
        with self.assertRaisesRegex(ValueError, 'outside the native domain'):
            replay.parse_edits(edits.replace('place\t-9\t66\t-3\t0\t1\t0',
                                             'place\t-99\t66\t-3\t0\t1\t0', 1))
        with self.assertRaisesRegex(ValueError, 'must contain 23 steps'):
            replay.parse_edits('\n'.join(edits.splitlines()[:10]))

    def test_guard_paths_reject_wrong_jar_edits_and_source(self):
        with tempfile.TemporaryDirectory(dir=replay.ARTIFACTS) as local:
            source = Path(local)
            with tempfile.TemporaryDirectory() as outside:
                argv = ['light_replay_check.py', outside, '--native-only']
                with mock.patch.object(sys, 'argv', argv):
                    with self.assertRaisesRegex(ValueError, 'under artifacts'):
                        replay.main()

            wrong_jar = source / 'wrong.jar'
            wrong_jar.write_bytes(b'not the pinned client jar')
            argv = ['light_replay_check.py', str(source), '--native-only']
            with mock.patch.object(sys, 'argv', argv), \
                 mock.patch.object(replay, 'JAR', wrong_jar):
                with self.assertRaisesRegex(ValueError, 'wrong client JAR'):
                    replay.main()

            tampered = source / 'edits.tsv'
            tampered.write_text((FIXTURE / 'edits.tsv').read_text(encoding='ascii')
                                .replace('place\t-9\t66\t-3\t0\t1\t0',
                                         'place\t-9\t66\t-3\t0\t1\t1', 1),
                                encoding='ascii')
            with mock.patch.object(sys, 'argv', argv), \
                 mock.patch.object(replay, 'EDITS', tampered):
                with self.assertRaisesRegex(ValueError, 'pinned edit list changed'):
                    replay.main()


if __name__ == '__main__':
    unittest.main()
