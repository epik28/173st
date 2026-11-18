#!/usr/bin/env python3
"""Compare native sampled drawing light with Rust for the recorded replay.

The pinned replay capture (artifacts/light-replay/native.tsv) records, around
every one of the 23 interactive edits, a 5x5x5 `sample` neighbourhood with the
native combined light used when drawing each cell. This checker reuses that
already hash-pinned native capture, feeds each one-edit case slice to the
production Rust `light_replay_sample_probe`, and requires exact agreement.

This is a CPU-only light comparison. The source world is never opened; the
full native capture and the report stay in ignored artifacts.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
ARTIFACTS = (ROOT / 'artifacts').resolve()
JAR = ROOT.parent / '.local/minecraft/client-b1.7.3.jar'
FIXTURE = ROOT / 'tests/fixtures/light_replay'
EDITS = FIXTURE / 'edits.tsv'
SUMMARY = FIXTURE / 'summary.json'
CAPTURE = ARTIFACTS / 'light-replay' / 'native.tsv'
REPORT = ARTIFACTS / 'light-replay' / 'sample-report.json'
HEADER = ('case\tphase\tsamples\tlight_mismatches\tid_mismatches\t'
          'metadata_mismatches\tmaterial_mismatches\tcombined_mismatches')
SOURCES = ('LightUpdateOracle.java', 'LightMaterialEditV2Oracle.java',
           'LightSavedWorldReplayOracle.java')


def sha(data):
    return hashlib.sha256(data).hexdigest()


def sha_file(path):
    return sha(path.read_bytes())


def check_pins():
    """Validate the committed fixture pins before reading any native bytes."""
    summary = json.loads(SUMMARY.read_text())
    if sha_file(JAR) != summary['jar_sha256']:
        raise ValueError('wrong client JAR')
    if sha_file(EDITS) != summary['edits_sha256']:
        raise ValueError('pinned edit list changed')
    for name in SOURCES:
        path = ROOT / 'tools/oracle/src' / name
        if sha_file(path) != summary['source_sha256'][name]:
            raise ValueError(f'{name} SHA-256 mismatch')
    if not CAPTURE.is_file():
        raise ValueError('pinned native replay capture is missing')
    if sha_file(CAPTURE) != summary['capture_sha256']:
        raise ValueError('native replay capture SHA-256 mismatch')
    return summary


def case_slices(capture):
    """Split the pinned capture into its 23 one-edit case slices."""
    lines = capture.decode('ascii').splitlines()
    starts = [i for i, line in enumerate(lines) if line.startswith('case\t')]
    if len(starts) != 23:
        raise ValueError(f'expected 23 native cases, got {len(starts)}')
    slices = []
    for index, start in enumerate(starts):
        end = starts[index + 1] if index + 1 < len(starts) else len(lines)
        slices.append(('\n'.join(lines[start:end]) + '\n').encode('ascii'))
    return slices


def compare(slices):
    """Run the Rust probe per case; return its parsed rows."""
    rows = []
    for index, payload in enumerate(slices):
        probe = subprocess.run(
            ['cargo', 'run', '--quiet', '--locked', '--offline',
             '-p', 'beta-core', '--example', 'light_replay_sample_probe'],
            cwd=ROOT, input=payload, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
        output = probe.stdout.decode('ascii').splitlines()
        if probe.returncode not in (0, 1) or not output or output[0] != HEADER:
            raise ValueError(
                f'case {index + 1}: unexpected probe result '
                + (output[0] if output else '<empty>')
                + '; stderr: ' + probe.stderr.decode('utf-8', 'replace')[-2000:]
            )
        for row in output[1:]:
            if len(row.split('\t')) != 8:
                raise ValueError(f'malformed probe row: {row}')
            rows.append(row)
    if len(rows) != len(slices):
        raise ValueError(f'expected {len(slices)} comparison rows, got {len(rows)}')
    return rows


def main():
    summary = check_pins()
    slices = case_slices(CAPTURE.read_bytes())
    rows = compare(slices)
    mismatches, metadata_differences, samples = {}, {}, 0
    for index, row in enumerate(rows):
        name, phase, count, light, ids, metadata, material, combined = row.split('\t')
        if name != 'interactive-replay' or phase != 'edit-01':
            raise ValueError(f'case {index + 1}: unexpected probe row {row}')
        samples += int(count)
        fields = {
            'light': int(light),
            'id': int(ids),
            'material': int(material),
            'combined': int(combined),
        }
        if any(fields.values()):
            mismatches[index + 1] = {'row': row, **fields}
        if int(metadata):
            metadata_differences[index + 1] = {'row': row, 'metadata': int(metadata)}
    report = {
        'scope': 'Native 5x5x5 sampled combined light vs Rust relight for 23 recorded edits',
        'capture_sha256': summary['capture_sha256'],
        'edits_sha256': summary['edits_sha256'],
        'cases': len(slices),
        'samples': samples,
        'light_mismatches': mismatches,
        'metadata_differences': metadata_differences,
        'rows': rows,
    }
    REPORT.parent.mkdir(exist_ok=True)
    REPORT.write_text(json.dumps(report, indent=2) + '\n')
    if mismatches:
        print(f'FAIL: {len(mismatches)} cases have sampled-light mismatches; see {REPORT}')
        for edit, detail in mismatches.items():
            print(f'  edit {edit}: {detail["row"]}')
        return 1
    print(f'PASS: Rust sampled light/ID match all {samples} native samples across {len(slices)} edits')
    for edit, detail in metadata_differences.items():
        print(f'KNOWN DIFFERENCE (outside light-only contract): edit {edit}: {detail["row"]}')
        print('  native leaf metadata bit8 lifecycle is not implemented')
    print(f'report: {REPORT.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
