#!/usr/bin/env python3
"""Align paired original/Rust replay frames and compare display luminance.

The two clients are driven with the same world content and the same
Player.Pos/Rotation, but their cameras can still differ by physics (the native
client simulates gravity, the Rust viewer does not). This tool therefore first
searches a pure translation on edge maps, records the best shift and NCC, and
only then builds a luminance difference map.

World-only mask: the bottom HUD, the first-person hand (bottom right), the
tutorial toast (top right) and the crosshair are excluded. The search window is
+/-16 px and the acceptance thresholds below are fixed before any run.

A Rust-only dark cluster is a connected area (8-connectivity) where the Rust
luminance is < 0.06 while the corresponding native pixel is > 0.12, with at
least 64 pixels. It is evidence that the Rust view is darker where the
original client is not, not a proof of the user's exact frame.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
ARTIFACTS = (ROOT / 'artifacts').resolve()
BASE = ARTIFACTS / 'light-replay'
SUMMARY = ROOT / 'tests/fixtures/light_replay/summary.json'
JAR = ROOT.parent / '.local/minecraft/client-b1.7.3.jar'

# x0, y0, x1, y1 (exclusive) in 854x480 logical pixels.
MASK_EXCLUSIONS = [
    (0, 432, 854, 480),    # bottom HUD: hotbar, health, hunger, air
    (610, 280, 854, 480),  # first-person hand, bottom right
    (680, 0, 854, 90),     # tutorial toast, top right
    (417, 230, 438, 251),  # crosshair
]
SEARCH_RADIUS = 16
ACCEPT_MAX_SHIFT = 4
ACCEPT_MIN_NCC = 0.6
RUST_DARK = 0.06
NATIVE_NON_DARK = 0.12
MIN_CLUSTER_AREA = 64
THRESHOLDS = {
    'search_radius_px': SEARCH_RADIUS,
    'acceptance_max_abs_shift_px': ACCEPT_MAX_SHIFT,
    'acceptance_min_ncc': ACCEPT_MIN_NCC,
    'rust_dark_luminance': RUST_DARK,
    'native_non_dark_luminance': NATIVE_NON_DARK,
    'min_cluster_area_px': MIN_CLUSTER_AREA,
}


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def numpy():
    try:
        import numpy
    except ImportError as error:  # pragma: no cover - environment dependent
        raise SystemExit('light_replay_pair_check needs numpy for the pixel search') from error
    return numpy


def image_size(path):
    result = subprocess.run(['identify', '-format', '%w %h', str(path)],
                            check=True, capture_output=True, text=True, timeout=20)
    width, height = (int(value) for value in result.stdout.split())
    return width, height


def load_rgb(path):
    np = numpy()
    width, height = image_size(path)
    raw = subprocess.run(['convert', str(path), '-depth', '8', 'rgb:-'],
                         check=True, capture_output=True, timeout=60).stdout
    if len(raw) != width * height * 3:
        raise ValueError(f'{path}: unexpected raw RGB size {len(raw)}')
    return np.frombuffer(raw, dtype=np.uint8).reshape(height, width, 3).astype(np.float32) / 255.0


def luminance(rgb):
    return 0.2126 * rgb[:, :, 0] + 0.7152 * rgb[:, :, 1] + 0.0722 * rgb[:, :, 2]


def world_mask(width, height):
    np = numpy()
    mask = np.ones((height, width), dtype=bool)
    for x0, y0, x1, y1 in MASK_EXCLUSIONS:
        mask[y0:min(y1, height), x0:min(x1, width)] = False
    return mask


def edge_map(lum):
    np = numpy()
    padded = np.pad(lum, 1, mode='edge')
    gx = ((padded[:-2, 2:] + 2 * padded[1:-1, 2:] + padded[2:, 2:])
          - (padded[:-2, :-2] + 2 * padded[1:-1, :-2] + padded[2:, :-2]))
    gy = ((padded[2:, :-2] + 2 * padded[2:, 1:-1] + padded[2:, 2:])
          - (padded[:-2, :-2] + 2 * padded[:-2, 1:-1] + padded[:-2, 2:]))
    return np.hypot(gx, gy)


def _overlap(shape, dx, dy):
    height, width = shape
    x0, x1 = max(0, dx), min(width, width + dx)
    y0, y1 = max(0, dy), min(height, height + dy)
    return x0, y0, x1, y1


def ncc_at(edge_native, edge_rust, mask, dx, dy):
    np = numpy()
    x0, y0, x1, y1 = _overlap(mask.shape, dx, dy)
    if x1 - x0 < 8 or y1 - y0 < 8:
        return -1.0
    a = edge_native[y0:y1, x0:x1]
    b = edge_rust[y0 - dy:y1 - dy, x0 - dx:x1 - dx]
    m = mask[y0:y1, x0:x1] & mask[y0 - dy:y1 - dy, x0 - dx:x1 - dx]
    if m.sum() < 64:
        return -1.0
    a = a[m] - a[m].mean()
    b = b[m] - b[m].mean()
    denominator = float((a @ a) * (b @ b)) ** 0.5
    return float(a @ b) / denominator if denominator > 0 else -1.0


def align(native_lum, rust_lum, mask):
    edge_native = edge_map(native_lum)
    edge_rust = edge_map(rust_lum)
    best = {'shift': [0, 0], 'ncc': -1.0}
    ncc_at_zero = None
    for dy in range(-SEARCH_RADIUS, SEARCH_RADIUS + 1):
        for dx in range(-SEARCH_RADIUS, SEARCH_RADIUS + 1):
            value = ncc_at(edge_native, edge_rust, mask, dx, dy)
            if dx == 0 and dy == 0:
                ncc_at_zero = value
            if value > best['ncc']:
                best = {'shift': [dx, dy], 'ncc': value}
    accepted = (abs(best['shift'][0]) <= ACCEPT_MAX_SHIFT
                and abs(best['shift'][1]) <= ACCEPT_MAX_SHIFT
                and best['ncc'] >= ACCEPT_MIN_NCC)
    return {'best_shift': best['shift'], 'best_ncc': best['ncc'],
            'ncc_at_zero': ncc_at_zero, 'accepted': accepted}


def clusters(rust_dark, area_min):
    """8-connected components of a boolean mask; returns sorted area/bbox records."""
    height, width = rust_dark.shape
    seen = [[False] * width for _ in range(height)]
    found = []
    for y in range(height):
        for x in range(width):
            if not rust_dark[y, x] or seen[y][x]:
                continue
            stack = [(x, y)]
            seen[y][x] = True
            points = []
            while stack:
                px, py = stack.pop()
                points.append((px, py))
                for nx in (px - 1, px, px + 1):
                    for ny in (py - 1, py, py + 1):
                        if (0 <= nx < width and 0 <= ny < height
                                and rust_dark[ny, nx] and not seen[ny][nx]):
                            seen[ny][nx] = True
                            stack.append((nx, ny))
            if len(points) >= area_min:
                xs = [p[0] for p in points]
                ys = [p[1] for p in points]
                found.append({'area': len(points),
                              'bbox': [min(xs), min(ys), max(xs) + 1, max(ys) + 1],
                              'centroid': [sum(xs) / len(xs), sum(ys) / len(ys)]})
    found.sort(key=lambda item: (-item['area'], item['bbox']))
    return found


def compare_pair(native_path, rust_path):
    np = numpy()
    native_rgb = load_rgb(native_path)
    rust_rgb = load_rgb(rust_path)
    if native_rgb.shape != rust_rgb.shape:
        raise ValueError(f'frame sizes differ: {native_rgb.shape} vs {rust_rgb.shape}')
    height, width = native_rgb.shape[:2]
    mask = world_mask(width, height)
    native_lum = luminance(native_rgb)
    rust_lum = luminance(rust_rgb)
    result = align(native_lum, rust_lum, mask)
    dx, dy = result['best_shift']
    x0, y0, x1, y1 = _overlap(mask.shape, dx, dy)
    native_crop = native_lum[y0:y1, x0:x1]
    rust_crop = rust_lum[y0 - dy:y1 - dy, x0 - dx:x1 - dx]
    overlap = mask[y0:y1, x0:x1] & mask[y0 - dy:y1 - dy, x0 - dx:x1 - dx]
    dark = (rust_crop < RUST_DARK) & (native_crop > NATIVE_NON_DARK) & overlap
    found = []
    for cluster in clusters(dark, MIN_CLUSTER_AREA):
        bx0, by0, bx1, by1 = cluster['bbox']
        region = (slice(by0, by1), slice(bx0, bx1))
        found.append({
            **cluster,
            'native_mean_luminance': float(native_crop[region].mean()),
            'rust_mean_luminance': float(rust_crop[region].mean()),
            'rust_dark_fraction': float((rust_crop[region] < RUST_DARK).mean()),
            'native_non_dark_fraction': float((native_crop[region] > NATIVE_NON_DARK).mean()),
        })
    diff = np.clip(native_crop - rust_crop, -1.0, 1.0)
    gray = ((diff + 1.0) * 127.5).astype(np.uint8)
    overlay = np.repeat((native_crop * 255.0).astype(np.uint8)[:, :, None], 3, axis=2)
    overlay[dark] = [255, 0, 0]
    return result, found, (x0, y0, x1, y1), gray, overlay


def write_png(path, array):
    height, width = array.shape[:2]
    channels = 1 if array.ndim == 2 else array.shape[2]
    colorspace = 'gray' if channels == 1 else 'rgb'
    subprocess.run(['convert', '-size', f'{width}x{height}', '-depth', '8',
                    f'{colorspace}:-', str(path)],
                   input=array.tobytes(), check=True, timeout=60)


def world_hashes(world):
    if not world:
        return None
    world = Path(world)
    if not world.is_dir():
        return None
    hashes = {}
    for name in ('level.dat',) + tuple(sorted(p.name for p in world.glob('r.*.mcr'))):
        path = world / name
        if path.is_file():
            hashes[name] = sha(path)
    return hashes


def load_json(path):
    return json.loads(Path(path).read_text()) if Path(path).is_file() else None


def run_tag(tag):
    pre_native_dir = BASE / f'native-{tag}-pre'
    post_native_dir = BASE / f'native-{tag}-post'
    pre_rust_dir = BASE / f'{tag}-pre-edit-frame'
    post_rust_dir = BASE / f'{tag}-post-edit-frame'
    rust_report = load_json(BASE / f'{tag}-frame-report.json')
    native = {
        phase: load_json(directory / 'native-report.json')
        for phase, directory in (('pre', pre_native_dir), ('post', post_native_dir))
    }
    frames = {}
    pairs = {}
    found = {}
    for phase, native_dir, rust_dir in (
            ('pre', pre_native_dir, pre_rust_dir),
            ('post', post_native_dir, post_rust_dir)):
        native_png = native_dir / 'world-preview.png'
        rust_png = rust_dir / 'world-preview.png'
        if not native_png.is_file() or not rust_png.is_file():
            raise ValueError(f'missing {phase} frame: {native_png} / {rust_png}')
        frames[phase] = {
            'native': {'path': str(native_png.relative_to(ROOT)), 'sha256': sha(native_png)},
            'rust': {'path': str(rust_png.relative_to(ROOT)), 'sha256': sha(rust_png)},
        }
        result, found[phase], box, gray, overlay = compare_pair(native_png, rust_png)
        pairs[phase] = result
        write_png(BASE / f'{tag}-{phase}-diff.png', gray)
        write_png(BASE / f'{tag}-{phase}-clusters.png', overlay)
        pairs[phase]['overlap_box'] = list(box)
    summary = load_json(SUMMARY)
    jar_sha = sha(JAR) if JAR.is_file() else None
    if summary and jar_sha and summary.get('jar_sha256') != jar_sha:
        raise ValueError('client JAR SHA differs from the pinned replay fixture')
    accepted = [phase for phase, pair in pairs.items() if pair['accepted']]
    trusted = {phase: (phase in accepted and bool(found[phase])) for phase in found}
    if not accepted:
        verdict = 'no aligned pair (best shift/NCC outside acceptance); clusters not evaluated as evidence'
    elif any(trusted.values()):
        verdict = 'Rust-only dark cluster present on an aligned pair'
    else:
        verdict = 'no Rust-only dark cluster >= 64 px on aligned pairs'
    report = {
        'task': 'LIGHT-UPDATE-002-C01-EXT',
        'tag': tag,
        'scope': ('Aligned original/Rust frames on identical disposable world copies; '
                  'translation-only alignment on edge maps, then luminance clusters. '
                  'Not a pixel-parity claim and not the user frame.'),
        'thresholds': THRESHOLDS,
        'mask': {'exclusions': MASK_EXCLUSIONS, 'kept_fraction': kept_fraction()},
        'frames': frames,
        'pairs': pairs,
        'clusters': found,
        'clusters_trusted': trusted,
        'cluster_verdict': verdict,
        'pose': {
            'native_pre': (native['pre'] or {}).get('pose_readback'),
            'native_post': (native['post'] or {}).get('pose_readback'),
            'native_debug_overlay': {
                'pre': (native['pre'] or {}).get('debug_overlay'),
                'post': (native['post'] or {}).get('debug_overlay'),
            },
            'rust_pre': ((rust_report or {}).get('pre') or {}).get('viewer_pose'),
            'rust_post': ((rust_report or {}).get('post') or {}).get('viewer_pose'),
        },
        'world_sha256': {
            'pre': world_hashes((native['pre'] or {}).get('world', '')) if native['pre'] else None,
            'post': world_hashes((native['post'] or {}).get('world', '')) if native['post'] else None,
        },
        'jar_sha256': jar_sha,
        'jar_pinned_sha256': (summary or {}).get('jar_sha256'),
        'build_sha256': None,
        'limitations': [
            'The user camera and the Rust build SHA at the time of the reported artifact are absent.',
            'Only one scene and two poses are covered; HUD, hand, toast and crosshair are masked.',
            'Translation-only alignment cannot prove identical projection (yaw/pitch/FOV mapping is documented, not fitted).',
            'GPU publication is judged only from the final image, not from a buffer capture.',
        ],
    }
    return report


def kept_fraction():
    np = numpy()
    mask = world_mask(854, 480)
    return float(mask.mean())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--tag', action='append', metavar='saved|pinned|standing',
                        help='pair prefix; repeatable (default: saved, pinned)')
    parser.add_argument('--report', type=Path, default=BASE / 'pair-report.json')
    args = parser.parse_args()
    tags = args.tag or ['saved', 'pinned']
    aggregate = {}
    for tag in tags:
        report = run_tag(tag)
        path = BASE / f'pair-report-{tag}.json'
        path.write_text(json.dumps(report, indent=2, sort_keys=True) + '\n')
        aggregate[tag] = report
        for phase, pair in report['pairs'].items():
            print(f'{tag}/{phase}: best shift {pair["best_shift"]} NCC {pair["best_ncc"]:.4f} '
                  f'(zero {pair["ncc_at_zero"]:.4f}) accepted={pair["accepted"]}; '
                  f'clusters {len(report["clusters"][phase])}')
    args.report.write_text(json.dumps(aggregate, indent=2, sort_keys=True) + '\n')
    print(f'report: {args.report.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
