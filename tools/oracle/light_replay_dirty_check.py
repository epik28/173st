#!/usr/bin/env python3
"""Check dirty-chunk completeness for the 23 recorded light edits.

For each edit, the pinned native capture gives the complete before/after light
state. Any cell whose block/sky light changed can affect the mesh of its own
chunk and, at chunk edges, of adjacent chunks. This checker derives that
expected dirty set from native deltas alone and compares it with the set
reported by the production Rust `relight`. A stale-mesh gap would leave dark
faces after an edit and is one of the open C01 hypotheses.

CPU-only; the captured world is never opened and no GPU frame is used.
"""
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import light_replay_sample_check as shared

ROOT = shared.ROOT
REPORT = shared.ARTIFACTS / 'light-replay' / 'dirty-report.json'


def neighbors(local):
    """Mirror beta_core::block::chunk_neighbor_offsets."""
    return [
        offset for offset in (-1, 0, 1)
        if offset == 0 or (offset == -1 and local == 0) or (offset == 1 and local == 15)
    ]


def cell(snapshot, point):
    """Native snapshots omit default cells; restore the all-air default."""
    return snapshot.get(point, (0, 0, 0, 0 if point[1] == 0 else 15))


def expected_dirty(before, after):
    """Chunks whose mesh reads a light cell changed by the edit."""
    result = set()
    for point in before.keys() | after.keys():
        b0, s0 = cell(before, point)[2:]
        b1, s1 = cell(after, point)[2:]
        if (b0, s0) == (b1, s1):
            continue
        x, _, z = point
        cx, cz = x >> 4, z >> 4
        lx, lz = x - cx * 16, z - cz * 16
        for dx in neighbors(lx):
            for dz in neighbors(lz):
                result.add((cx + dx, cz + dz))
    return result


def case_states(lines):
    before, after = {}, {}
    for line in lines:
        row = line.split('\t')
        if row[0] != 'state':
            continue
        point = (int(row[3]), int(row[4]), int(row[5]))
        value = (int(row[6]), int(row[7]), int(row[8]), int(row[9]))
        (before if row[2] == 'before' else after)[point] = value
    return before, after


def compare(slices):
    results = []
    for index, payload in enumerate(slices):
        probe = subprocess.run(
            ['cargo', 'run', '--quiet', '--locked', '--offline',
             '-p', 'beta-core', '--example', 'light_replay_dirty_probe'],
            cwd=ROOT, input=payload, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
        output = probe.stdout.decode('ascii').splitlines()
        if probe.returncode != 0 or len(output) != 2 or output[0] != 'case\tdirty':
            raise ValueError(
                f'case {index + 1}: unexpected probe result '
                + (output[0] if output else '<empty>')
                + '; stderr: ' + probe.stderr.decode('utf-8', 'replace')[-2000:]
            )
        dirty = set()
        for chunk in output[1].split('\t')[1].split(';'):
            if chunk:
                x, z = map(int, chunk.split(','))
                dirty.add((x, z))
        before, after = case_states(payload.decode('ascii').splitlines())
        expected = expected_dirty(before, after)
        results.append({
            'edit': index + 1,
            'rust_dirty': sorted(dirty),
            'native_expected': sorted(expected),
            'missing': sorted(expected - dirty),
            'extra': sorted(dirty - expected),
        })
    return results


def main():
    summary = shared.check_pins()
    slices = shared.case_slices(shared.CAPTURE.read_bytes())
    results = compare(slices)
    gaps = [row for row in results if row['missing']]
    extras = [row for row in results if row['extra']]
    report = {
        'scope': 'Rust relight dirty chunks vs native light-delta neighbour rule, 23 replay edits',
        'capture_sha256': summary['capture_sha256'],
        'cases': len(results),
        'missing': gaps,
        'extra': extras,
        'rows': results,
    }
    REPORT.parent.mkdir(exist_ok=True)
    REPORT.write_text(json.dumps(report, indent=2) + '\n')
    if gaps:
        print(f'FAIL: {len(gaps)} edits have dirty chunks missing from Rust relight')
        for row in gaps:
            print(f'  edit {row["edit"]}: missing {row["missing"]}')
        return 1
    print(f'PASS: Rust dirty set covers every native light-changed chunk across {len(results)} edits')
    if extras:
        print(f'Note: {len(extras)} edits mark extra chunks (conservative rebuild), not a correctness gap')
    print(f'report: {REPORT.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
