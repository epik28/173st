#!/usr/bin/env python3
"""Capture Rust pre/post-edit frames for the replay world under isolated Xvfb.

The post-edit world produced by light_replay_save_check.py is exposed through a
disposable Prism-shaped directory, and config/local.toml is pointed at it only
for the duration of the run (always restored in a finally block). This is Rust
viewer evidence, not native pixel parity and not a claim that the user's dark
region was reproduced.
"""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
ARTIFACTS = (ROOT / 'artifacts').resolve()
CONFIG = ROOT / 'config/local.toml'
SOURCE_WORLD = ARTIFACTS / 'viewer/world-select-1794414677062889324'
POST_WORLD = ARTIFACTS / 'light-replay/post-edit-world'
REPORT = ARTIFACTS / 'light-replay/frame-report.json'


def sha(path):
    import hashlib
    return hashlib.sha256(path.read_bytes()).hexdigest()


def mean(path):
    result = subprocess.run(['identify', '-format', '%[fx:mean]', str(path)],
                            check=True, stdout=subprocess.PIPE, text=True)
    return float(result.stdout.strip())


def build_prism(root, world, with_region_subdir):
    save = root / 'minecraft/saves/light-replay-frame'
    save.mkdir(parents=True)
    for name in ('level.dat',):
        shutil.copyfile(world / name, save / name)
    regions = sorted(world.glob('r.*.mcr'))
    if not regions:
        raise ValueError('world has no region files')
    target = save / 'region' if with_region_subdir else save
    if with_region_subdir:
        target.mkdir()
    for path in regions:
        shutil.copyfile(path, target / path.name)
    return root


def capture(output, world, with_region_subdir):
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='light-replay-prism-', dir=ARTIFACTS) as temp:
        prism = build_prism(Path(temp), world, with_region_subdir)
        original = CONFIG.read_bytes()
        try:
            text = original.decode()
            lines = []
            replaced = False
            for line in text.splitlines(keepends=True):
                if line.lstrip().startswith('prism_instance ='):
                    lines.append(f'prism_instance = "{prism}"\n')
                    replaced = True
                else:
                    lines.append(line)
            if not replaced:
                raise ValueError('config/local.toml has no prism_instance line')
            CONFIG.write_text(''.join(lines))
            attempt = subprocess.run(
                ['env', '-u', 'WAYLAND_DISPLAY', 'xvfb-run', '-a',
                 '-s', '-screen 0 854x480x24', 'python3',
                 'tools/viewer_smoke.py', '--binary', 'target/debug/beta-viewer',
                 '--enter-world', '--output', str(output)],
                cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=120,
            )
            if attempt.returncode:
                raise ValueError(
                    f'viewer smoke failed: {attempt.stderr.decode("utf-8", "replace")[-2000:]}'
                )
        finally:
            CONFIG.write_bytes(original)
    frame = output / 'world-preview.png'
    return {'sha256': sha(frame), 'mean': mean(frame),
            'viewer_log_tail': (output / 'viewer.log').read_text(errors='replace').splitlines()[-8:]}


def main():
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--pre-world', type=Path, default=SOURCE_WORLD)
    parser.add_argument('--post-world', type=Path, default=POST_WORLD)
    args = parser.parse_args()
    if not args.post_world.is_dir():
        raise ValueError('run light_replay_save_check.py first')
    capture(ARTIFACTS / 'light-replay/pre-edit-frame', args.pre_world, True)
    capture(ARTIFACTS / 'light-replay/post-edit-frame', args.post_world, True)
    pre = sha(ARTIFACTS / 'light-replay/pre-edit-frame/world-preview.png')
    post = sha(ARTIFACTS / 'light-replay/post-edit-frame/world-preview.png')
    report = {
        'scope': 'Rust viewer pre/post replay frames; Rust-only evidence, no native pair',
        'pre_sha256': pre,
        'post_sha256': post,
        'frames_differ': pre != post,
        'pre': json.loads(json.dumps(capture_summary(ARTIFACTS / 'light-replay/pre-edit-frame'))),
        'post': json.loads(json.dumps(capture_summary(ARTIFACTS / 'light-replay/post-edit-frame'))),
    }
    REPORT.write_text(json.dumps(report, indent=2) + '\n')
    if pre == post:
        raise ValueError('pre/post frames are identical; edits did not reach the viewer')
    print(f'PASS: pre/post Rust frames differ; means '
          f'{report["pre"]["mean"]:.3f} / {report["post"]["mean"]:.3f}')
    print(f'report: {REPORT.relative_to(ROOT)}')
    return 0


def capture_summary(output):
    return {'sha256': sha(output / 'world-preview.png'), 'mean': mean(output / 'world-preview.png')}


if __name__ == '__main__':
    sys.exit(main())
