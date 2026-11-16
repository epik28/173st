#!/usr/bin/env python3
"""Compare an artificial sparse-chunk native relight with Rust, no save files.

Default exits nonzero on the known discrepancy; --native-only validates the
original client capture twice without claiming Rust parity.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
JAR = ROOT.parent / '.local/minecraft/client-b1.7.3.jar'
SOURCE = ROOT / 'tools/oracle/src'
FIXTURE = ROOT / 'tests/fixtures/light_sparse/summary.json'


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def rows(data):
    result = {}
    for line in data.decode('ascii').splitlines():
        key, value = line.split('\t')
        if key in result:
            raise ValueError(f'duplicate key: {key}')
        result[key] = value
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--native-only', action='store_true')
    args = parser.parse_args()
    expected = json.loads(FIXTURE.read_text())
    jar = JAR.resolve(strict=True)
    oracle, helper = SOURCE / 'LightSparseOracle.java', SOURCE / 'LightUpdateOracle.java'
    for actual, key in ((jar, 'jar_sha256'), (oracle, 'source_sha256'), (helper, 'helper_sha256')):
        if sha(actual) != expected[key]:
            raise ValueError(f'{actual.name}: SHA-256 mismatch')
    with tempfile.TemporaryDirectory(prefix='light-sparse-') as classes:
        subprocess.run(['javac', '-cp', str(jar), '-d', classes, str(helper), str(oracle)], check=True)
        cmd = ['java', '-XX:-UsePerfData', '-cp', f'{classes}:{jar}', 'LightSparseOracle', str(jar)]
        captures = [subprocess.run(cmd, stdout=subprocess.PIPE, check=True).stdout for _ in range(2)]
        if captures[0] != captures[1] or rows(captures[0]) != expected['expected']:
            raise ValueError('native captures differ from each other or pinned fixture')
        print('PASS: two native captures match the artificial sparse-scene fixture', flush=True)
    if args.native_only:
        return 0
    result = subprocess.run(['cargo', 'run', '--quiet', '--release', '--locked', '--offline',
                             '-p', 'beta-core', '--example', 'light_sparse_probe'],
                            cwd=ROOT, stdout=subprocess.PIPE, check=True)
    actual = rows(result.stdout)
    for key, native in expected['expected'].items():
        print(f'{key}: native={native} rust={actual.get(key, "MISSING")}')
    if actual != expected['expected']:
        print('DIAGNOSTIC FAIL: Rust differs from native; synthetic scene only', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
