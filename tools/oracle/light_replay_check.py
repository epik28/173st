#!/usr/bin/env python3
"""Replay the recorded 2026-11-11 interactive light-edit trace natively.

The trace (artifacts/interactive-wayland/light-edit-trace.log) records the exact
coordinates, operation order and before/after IDs of 23 viewer edits. Its pinned
edit list lives in tests/fixtures/light_replay/edits.tsv. This driver compiles an
oracle around the original Beta 1.7.3 classes, replays the list on a disposable
copy of the selected world, captures two identical native block/light/height
states, then compares the production Rust relight through light_saved_sequence_probe.

The user's Prism save is never opened; only a hash-checked copy under artifacts
is read. Full captures and the world-copy manifest stay in ignored artifacts.
"""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
ARTIFACTS = (ROOT / 'artifacts').resolve()
JAR = (ROOT.parent / '.local/minecraft/client-b1.7.3.jar').resolve()
SOURCE = ROOT / 'tools/oracle/src'
FIXTURE = ROOT / 'tests/fixtures/light_replay'
EDITS = FIXTURE / 'edits.tsv'
SUMMARY = FIXTURE / 'summary.json'
TRACE = ARTIFACTS / 'interactive-wayland/light-edit-trace.log'
DEFAULT_COPY = ARTIFACTS / 'viewer/world-select-1794414677062889324'
SOURCES = ('LightUpdateOracle.java', 'LightMaterialEditV2Oracle.java',
           'LightSavedWorldReplayOracle.java')
REGIONS = ('r.-1.-1.mcr', 'r.-1.0.mcr', 'r.0.-1.mcr', 'r.0.0.mcr')


def sha(data):
    return hashlib.sha256(data).hexdigest()


def sha_file(path):
    return sha(path.read_bytes())


def parse_edits(text):
    """Validate the pinned edit list shape without trusting the Java oracle."""
    rows = []
    for line in text.splitlines():
        if not line.strip() or line.startswith('#'):
            continue
        fields = line.split('\t')
        if len(fields) != 7 or fields[0] not in ('place', 'remove'):
            raise ValueError('invalid pinned edit row: ' + line)
        values = tuple(int(value) for value in fields[1:])
        if not (-16 <= values[0] <= 31 and 0 <= values[1] <= 127
                and -16 <= values[2] <= 31 and 0 <= values[3] <= 255
                and 0 <= values[4] <= 255 and 0 <= values[5] <= 15):
            raise ValueError('pinned edit outside the native domain: ' + line)
        rows.append((fields[0],) + values)
    if len(rows) != 23:
        raise ValueError(f'pinned edit list must contain 23 steps, got {len(rows)}')
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source_copy', nargs='?', type=Path, default=DEFAULT_COPY)
    parser.add_argument('--native-only', action='store_true')
    parser.add_argument('--write', action='store_true', help='pin native digests in the fixture (one-time setup)')
    args = parser.parse_args()
    summary = json.loads(SUMMARY.read_text())
    source = args.source_copy.resolve(strict=True)
    if not source.is_dir() or not source.is_relative_to(ARTIFACTS) or source == ARTIFACTS:
        raise ValueError('source must be an existing copied world under artifacts')
    if sha_file(JAR) != summary['jar_sha256']:
        raise ValueError('wrong client JAR')
    if sha_file(EDITS) != summary['edits_sha256']:
        raise ValueError('pinned edit list changed')
    steps = parse_edits(EDITS.read_text(encoding='ascii'))
    if sum(step[0] == 'remove' for step in steps) != 2:
        raise ValueError('unexpected number of remove operations in the pinned edit list')
    if TRACE.is_file() and sha_file(TRACE) != summary['trace_sha256']:
        raise ValueError('interactive trace changed; review the edit list explicitly')
    for name in SOURCES:
        if sha_file(SOURCE / name) != summary['source_sha256'][name]:
            raise ValueError(f'{name} SHA-256 mismatch')
    input_hashes = {}
    for name in REGIONS:
        path = source / name
        if path.is_symlink() or not path.is_file() or path.resolve().parent != source:
            raise ValueError(f'unsafe or missing region copy: {name}')
        input_hashes[name] = sha_file(path)

    with tempfile.TemporaryDirectory(prefix='light-replay-', dir=ARTIFACTS) as temp:
        run = Path(temp)
        classes, inputs = run / 'classes', run / 'input'
        classes.mkdir()
        inputs.mkdir()
        for name in REGIONS:
            shutil.copyfile(source / name, inputs / name)
        shutil.copyfile(EDITS, inputs / 'edits.tsv')
        subprocess.run(['javac', '-cp', str(JAR), '-d', str(classes)] +
                       [str(SOURCE / name) for name in SOURCES],
                       check=True, stdout=subprocess.DEVNULL)
        command = ['java', '-XX:-UsePerfData', '-Xmx1g', '-cp', f'{classes}:{JAR}',
                   'LightSavedWorldReplayOracle', str(JAR), str(inputs),
                   str(inputs / 'edits.tsv')]
        captures = [subprocess.run(command, stdout=subprocess.PIPE, check=True).stdout
                    for _ in range(2)]
        if captures[0] != captures[1]:
            raise ValueError('native captures differ between the two runs')
        digest = sha(captures[0])
        if args.write:
            summary['capture_sha256'] = digest
            SUMMARY.write_text(json.dumps(summary, indent=2, sort_keys=True) + '\n')
            print(f'PASS: pinned native capture SHA-256 {digest}')
        elif summary.get('capture_sha256') != digest:
            raise ValueError(f'native capture SHA-256 {digest} differs from the pinned value')
        else:
            print(f'PASS: two identical native captures; SHA-256 {digest}')
        for name, expected in input_hashes.items():
            if sha_file(source / name) != expected or sha_file(inputs / name) != expected:
                raise ValueError(f'region source or copy changed: {name}')

        (ARTIFACTS / 'light-replay').mkdir(exist_ok=True)
        (ARTIFACTS / 'light-replay' / 'native.tsv').write_bytes(captures[0])
        report = {
            'scope': '23 recorded interactive edits; native full block/light/height state; copied world only',
            'source_copy': str(source.relative_to(ARTIFACTS)),
            'source_region_sha256': input_hashes,
            'jar_sha256': summary['jar_sha256'],
            'edits_sha256': summary['edits_sha256'],
            'capture_sha256': digest,
            'captures_repeat_equal': True,
        }
        if not args.native_only and not args.write:
            header = 'case\tphase\tcells\tlight_mismatches\tid_mismatches\tmetadata_mismatches'
            wanted = [f'interactive-replay-edit-{i + 1:02d}\tedit-01\t294912'
                      for i in range(23)]
            lines = captures[0].decode('ascii').splitlines()
            starts = [i for i, line in enumerate(lines) if line.startswith('case\t')]
            if len(starts) != 23:
                raise ValueError(f'expected 23 native one-step cases, got {len(starts)}')
            compared = []
            # One probe invocation per edit: the full capture is 231 MiB and
            # exceeds the probe input cap. Each edit keeps its own native
            # pre-edit snapshot, so every cell comparison stays exact.
            for edit_index, start in enumerate(starts):
                end = starts[edit_index + 1] if edit_index + 1 < len(starts) else len(lines)
                payload = ('\n'.join(lines[start:end]) + '\n').encode('ascii')
                probe = subprocess.run(['cargo', 'run', '--quiet', '--locked', '--offline',
                                        '-p', 'beta-core', '--example', 'light_saved_sequence_probe'],
                                       cwd=ROOT, input=payload, stdout=subprocess.PIPE,
                                       stderr=subprocess.PIPE)
                rows = probe.stdout.decode('ascii').splitlines()
                if probe.returncode not in (0, 1) or not rows or rows[0] != header:
                    raise ValueError(f'edit {edit_index + 1}: unexpected probe result ' +
                                     (rows[0] if rows else '<empty>') + '; stderr: ' +
                                     probe.stderr.decode('utf-8', 'replace')[-2000:])
                compared.extend(rows[1:])
            if len(compared) != 23:
                raise ValueError(f'expected 23 comparison rows, got {len(compared)}')
            metadata_differences = []
            for index, row in enumerate(compared):
                fields = row.split('\t')
                if len(fields) != 6:
                    raise ValueError('malformed probe row: ' + row)
                name, phase, cells, light, block_ids, metadata = fields
                if (name, phase, cells) != tuple(wanted[index].split('\t')):
                    raise ValueError(f'edit {index + 1}: unexpected probe row ' + row)
                if light != '0' or block_ids != '0':
                    raise ValueError(f'edit {index + 1}: block/sky-light or ID mismatch: ' + row)
                if metadata != '0':
                    metadata_differences.append({'edit': index + 1, 'row': row,
                                                 'metadata_mismatches': int(metadata)})
            report['probe_rows'] = compared
            report['metadata_differences'] = metadata_differences
            print('PASS: production Rust block/sky-light and block IDs match native after all 23 recorded edits')
            for difference in metadata_differences:
                print('KNOWN DIFFERENCE (outside light-only contract): ' + difference['row'] +
                      ' — native leaf metadata bit8 lifecycle is not implemented')
        (ARTIFACTS / 'light-replay').mkdir(exist_ok=True)
        (ARTIFACTS / 'light-replay' / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
        if not args.native_only and not args.write:
            print('Scope: full 294912-cell state per edit; height-map and sampled light are captured natively.')
            print('No GPU pixels, camera or original-client window are compared.')


if __name__ == '__main__':
    main()
