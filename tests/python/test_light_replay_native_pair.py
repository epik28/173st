"""Integrity tests for the native replay-frame harness and pair manifest."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


native = load('native_world_frame_capture',
              ROOT / 'tools/oracle/native_world_frame_capture.py')
pair = load('light_replay_pair_check',
            ROOT / 'tools/oracle/light_replay_pair_check.py')


@unittest.skipUnless(
    (ROOT / 'artifacts/light-replay/native.tsv').is_file(),
    'requires local ignored light-replay artifacts (captured in the Codex worktree)',
)
class NativePairTests(unittest.TestCase):
    def test_stage_save_uses_region_subdir(self):
        with tempfile.TemporaryDirectory(dir=native.ARTIFACTS) as local:
            context = {'minecraft_home': Path(local)}
            source = native.ARTIFACTS / 'light-replay/pose-pre-world'
            staged = native.stage_save(context, source)
            save = Path(local) / 'saves' / native.SAVE_NAME
            assert (save / 'level.dat').is_file()
            assert len(list((save / 'region').glob('r.*.mcr'))) == 4
            assert staged['level_dat_sha256'] == native.menu.digest(source / 'level.dat')

    def test_image_diff_parses_float_metric(self):
        with mock.patch.object(native.subprocess, 'run', return_value=mock.Mock(
                returncode=1, stderr='85217.1', stdout='')):
            assert native.image_diff(Path('a'), Path('b')) == 85217

    def test_pair_manifest_binds_four_frames(self):
        report = json.loads(pair.REPORT.read_text())
        assert len(report['frames']) == 4
        assert report['pinned_level_dat_sha256'] == report['frames']['native_pre']['level_dat_sha256']
        assert 'NOT a pixel-parity claim' in report['scope']


if __name__ == '__main__':
    unittest.main()
