"""Integrity tests for the native replay-frame harness and pair manifest."""
import importlib.util
import json
from pathlib import Path
import subprocess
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

try:
    import numpy as NP
except ImportError:  # pragma: no cover - environment dependent
    NP = None


class PauseDetectionTests(unittest.TestCase):
    def test_pause_detector_requires_text_in_the_lower_button_bands(self):
        profile = native.DEFAULT_PROFILE
        width, height = profile['width'], profile['height']
        scale = width // profile['scaled_width']

        def band_rect(offset):
            x = (profile['scaled_width'] // 2 - 100) * scale
            y = (profile['scaled_height'] // 4 + offset + 6) * scale
            return x, y, 200 * scale, 8 * scale

        with tempfile.TemporaryDirectory() as local:
            frame = Path(local) / 'frame.png'
            subprocess.run(['convert', '-size', f'{width}x{height}', 'xc:black', str(frame)],
                           check=True, capture_output=True)
            self.assertFalse(native.looks_paused(frame, profile))
            # Every band except the first: the detector requires all rows.
            draw = []
            for offset in native.PAUSE_BUTTON_OFFSETS[1:]:
                x, y, w, h = band_rect(offset)
                draw += ['-draw', f'rectangle {x},{y} {x + w - 1},{y + h - 1}']
            subprocess.run(['convert', str(frame), '-fill', 'white', *draw, str(frame)],
                           check=True, capture_output=True)
            self.assertFalse(native.looks_paused(frame, profile))
            x, y, w, h = band_rect(native.PAUSE_BUTTON_OFFSETS[0])
            subprocess.run(['convert', str(frame), '-fill', 'white',
                            '-draw', f'rectangle {x},{y} {x + w - 1},{y + h - 1}', str(frame)],
                           check=True, capture_output=True)
            self.assertTrue(native.looks_paused(frame, profile))


@unittest.skipUnless(NP is not None, 'numpy is not installed')
class PairAlignmentTests(unittest.TestCase):
    def test_world_mask_excludes_hud_hand_toast_and_crosshair(self):
        mask = pair.world_mask(854, 480)
        for point in ((10, 470), (700, 400), (800, 20), (427, 240)):
            self.assertFalse(mask[point[1], point[0]], point)
        self.assertTrue(mask[100, 100])
        self.assertTrue(0.5 < mask.mean() < 0.9)

    def test_align_recovers_a_pure_translation(self):
        rng = NP.random.default_rng(7)
        native = rng.random((120, 160))
        native[20:60, 30:90] += 1.0
        mask = NP.ones((120, 160), dtype=bool)
        dx, dy = 5, -3
        rust = NP.roll(native, shift=(-dy, -dx), axis=(0, 1))
        result = pair.align(native, rust, mask)
        self.assertEqual(result['best_shift'], [dx, dy])
        self.assertGreater(result['best_ncc'], 0.9)

    def test_clusters_filter_area_and_report_bbox(self):
        dark = NP.zeros((40, 50), dtype=bool)
        dark[5:15, 10:20] = True
        dark[30:33, 40:43] = True
        found = pair.clusters(dark, 64)
        self.assertEqual(len(found), 1)
        self.assertEqual(found[0]['area'], 100)
        self.assertEqual(found[0]['bbox'], [10, 5, 20, 15])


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

    def test_pair_report_records_thresholds_before_the_run(self):
        path = pair.BASE / 'pair-report-saved.json'
        if not path.is_file():
            self.skipTest('paired saved report has not been generated yet')
        report = json.loads(path.read_text())
        assert report['thresholds'] == pair.THRESHOLDS
        assert report['mask']['exclusions'] == [list(rect) for rect in pair.MASK_EXCLUSIONS]
        assert set(report['pairs']) == {'pre', 'post'}
        assert 'not a pixel-parity claim' in report['scope'].lower()
        assert report['build_sha256'] is None


if __name__ == '__main__':
    unittest.main()
