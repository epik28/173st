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
        report = (tool.ARTIFACTS / 'light-replay/frame-report.json').read_text()
        self.assertIn('"frames_differ": true', report)


if __name__ == '__main__':
    unittest.main()
