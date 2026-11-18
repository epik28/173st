#!/usr/bin/env python3
"""Assemble the evidence manifest for paired original/Rust replay frames.

Both sides were run on disposable copies with identical world content and the
same pinned Player.Pos/Player.Rotation in level.dat. This tool only binds the
inputs, commands and resulting frame hashes together. It deliberately does NOT
compare pixels or claim parity: the captured viewpoints are not yet aligned and
the user's original camera was never recorded.
"""
import hashlib
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
ARTIFACTS = (ROOT / 'artifacts').resolve()
BASE = ARTIFACTS / 'light-replay'
REPORT = BASE / 'pair-report.json'
SUMMARY = ROOT / 'tests/fixtures/light_replay/summary.json'


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def main():
    summary = json.loads(SUMMARY.read_text())
    level = sha(BASE / 'pose-pre-world/level.dat')
    if level != sha(BASE / 'pose-post-world/level.dat'):
        raise ValueError('paired worlds do not share the pinned level.dat pose')
    rust = json.loads((BASE / 'frame-report.json').read_text())
    frames = {}
    for side in ('native', 'rust'):
        for phase in ('pre', 'post'):
            if side == 'native':
                path = BASE / f'native-{phase}-frame/world-preview.png'
                report = json.loads((BASE / f'native-{phase}-frame/native-report.json').read_text())
                frames[f'{side}_{phase}'] = {
                    'sha256': sha(path),
                    'level_dat_sha256': report['staged_save']['level_dat_sha256'],
                    'regions': report['staged_save']['region_sha256'],
                    'mean': float(report['world_preview_mean']),
                }
            else:
                path = BASE / f'{phase}-edit-frame/world-preview.png'
                frames[f'{side}_{phase}'] = {
                    'sha256': sha(path), 'mean': rust[phase]['mean'],
                }
    for side in ('native', 'rust'):
        if frames[f'{side}_pre']['sha256'] == frames[f'{side}_post']['sha256']:
            raise ValueError(f'{side} pre/post frames are identical')
        if side == 'native' and any(
            frames[f'native_{phase}']['level_dat_sha256'] != level for phase in ('pre', 'post')
        ):
            raise ValueError('native frame used a different level.dat')
    report = {
        'task': 'LIGHT-UPDATE-002-C01',
        'scope': ('Original and Rust in-world frames on disposable pre/post replay worlds; '
                  'same world content and pinned Player.Pos/Rotation. NOT a pixel-parity claim.'),
        'client_jar_sha256': summary['jar_sha256'],
        'replay_capture_sha256': summary['capture_sha256'],
        'pinned_level_dat_sha256': level,
        'pose': {'position': [-8.5, 66.62, -4.5], 'yaw_degrees': 0.0, 'pitch_degrees': 0.0,
                 'viewport': '854x480', 'gui_scale': 1},
        'frames': frames,
        'limitations': [
            'Viewpoints are not aligned; the user camera was never recorded.',
            'Native HUD/hand and tutorial toast are outside the Rust frame.',
            'No black region is visible in either captured pose; the reported artifact is neither reproduced nor excluded.',
            'No GPU buffer, mesh vertex or height-map image comparison is performed here.',
        ],
    }
    REPORT.write_text(json.dumps(report, indent=2, sort_keys=True) + '\n')
    print(f'PASS: bound {len(frames)} frames from both clients to the pinned replay world')
    print(f'report: {REPORT.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
