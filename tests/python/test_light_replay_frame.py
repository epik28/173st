"""Integrity tests for the replay frame capture harness."""
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'tools/oracle/light_replay_frame_capture.py'

spec = importlib.util.spec_from_file_location('light_replay_frame_capture', SCRIPT)
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)


class FramePathTests(unittest.TestCase):
    def test_tags_never_share_output_paths(self):
        saved = tool.frame_paths('saved')
        pinned = tool.frame_paths('pinned')
        standing = tool.frame_paths('standing')
        self.assertEqual(len({saved, pinned, standing}), 3)
        for tag, paths in (('saved', saved), ('pinned', pinned), ('standing', standing)):
            self.assertEqual(paths[2].name, f'{tag}-frame-report.json')
            self.assertIn(f'{tag}-pre-edit-frame', str(paths[0]))
            self.assertIn(f'{tag}-post-edit-frame', str(paths[1]))

    def test_viewer_pose_reads_start_and_safe_spawn(self):
        with tempfile.TemporaryDirectory() as local:
            output = Path(local)
            (output / 'viewer.log').write_text(
                'INFO viewer.start: position=[-8.5, 65.0, -4.5] saved_player=true '
                'saved_rotation=Some([0.0, 0.0])\n'
                'INFO viewer.mob: synthetic mobs spawned=4/4 start_position=[-8.5, 65.0, -4.5] '
                'safe_spawn=[-8.5, 65.0, -4.5]\n')
            pose = tool.viewer_pose(output)
            self.assertEqual(pose['start_position'], '[-8.5, 65.0, -4.5]')
            self.assertEqual(pose['saved_rotation'], 'Some([0.0, 0.0])')
            self.assertEqual(pose['safe_spawn'], '[-8.5, 65.0, -4.5]')


@unittest.skipUnless(
    (ROOT / 'artifacts/light-replay/native.tsv').is_file(),
    'requires local ignored light-replay artifacts (captured in the Codex worktree)',
)
class LightReplayFrameTests(unittest.TestCase):
    def test_build_prism_uses_region_subdirectory_and_returns_root(self):
        with tempfile.TemporaryDirectory(dir=tool.ARTIFACTS) as local:
            root = Path(local)
            prism = tool.build_prism(root, tool.SOURCE_WORLD, True)
            self.assertEqual(prism, root)
            save = root / 'minecraft/saves/light-replay-frame'
            self.assertTrue((save / 'level.dat').is_file())
            self.assertEqual(len(list((save / 'region').glob('r.*.mcr'))), 4)

    def test_config_is_restored_even_when_smoke_fails(self):
        original = tool.CONFIG.read_bytes()
        with tempfile.TemporaryDirectory(dir=tool.ARTIFACTS) as local:
            with mock.patch.object(tool.subprocess, 'run', side_effect=RuntimeError('boom')):
                with self.assertRaises(RuntimeError):
                    tool.capture(Path(local) / 'out', tool.SOURCE_WORLD, True)
        self.assertEqual(tool.CONFIG.read_bytes(), original)

    def test_pre_and_post_frames_differ(self):
        report_path = tool.frame_paths('pinned')[2]
        if not report_path.is_file():
            self.skipTest('pinned Rust frame report has not been generated yet')
        self.assertIn('"frames_differ": true', report_path.read_text())


if __name__ == '__main__':
    unittest.main()
