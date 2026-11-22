"""Integrity tests for the replay dirty-chunk hypothesis check."""
import importlib.util
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'tools/oracle/light_replay_dirty_check.py'

spec = importlib.util.spec_from_file_location('light_replay_dirty_check', SCRIPT)
checker = importlib.util.module_from_spec(spec)
spec.loader.exec_module(checker)


def state(phase, x, y, z, bid, block, sky):
    return f'state\treplay\t{phase}\t{x}\t{y}\t{z}\t{bid}\t0\t{block}\t{sky}'


@unittest.skipUnless(
    (ROOT / 'artifacts/light-replay/native.tsv').is_file(),
    'requires local ignored light-replay artifacts (captured in the Codex worktree)',
)
class LightReplayDirtyTests(unittest.TestCase):
    def test_neighbors_mirror_rust_chunk_edge_rule(self):
        self.assertEqual(checker.neighbors(0), [-1, 0])
        self.assertEqual(checker.neighbors(5), [0])
        self.assertEqual(checker.neighbors(15), [0, 1])

    def test_default_cell_is_restored(self):
        self.assertEqual(checker.cell({}, (0, 1, 0)), (0, 0, 0, 15))
        self.assertEqual(checker.cell({}, (0, 0, 0)), (0, 0, 0, 0))

    def test_expected_dirty_uses_union_and_defaults(self):
        # The edited cell is absent before and present after: its sky 15->0
        # must still be detected and its chunk (including edge neighbours)
        # marked dirty.
        before = {(-9, 66, -2): (12, 0, 0, 0)}
        after = {(-9, 66, -3): (1, 0, 0, 0)}
        expected = checker.expected_dirty(before, after)
        self.assertIn((-1, -1), expected)

    def test_light_change_at_chunk_edge_marks_neighbour(self):
        before = {(0, 66, 0): (0, 0, 0, 15)}
        after = {(0, 66, 0): (1, 0, 0, 0)}
        expected = checker.expected_dirty(before, after)
        self.assertEqual(expected, {(-1, -1), (-1, 0), (0, -1), (0, 0)})

    def test_case_states_splits_phases(self):
        lines = [
            state('before', -9, 66, -3, 0, 0, 15),
            state('edit-01', -9, 66, -3, 1, 0, 0),
        ]
        before, after = checker.case_states(lines)
        self.assertEqual(before[(-9, 66, -3)][0], 0)
        self.assertEqual(after[(-9, 66, -3)][0], 1)


if __name__ == '__main__':
    unittest.main()
