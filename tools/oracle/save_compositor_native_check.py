#!/usr/bin/env python3
"""Verify a composed synthetic chunk and preserved entity through native qj.

This checks the native region reader, not native entity loading or serialization.
No user world files are opened or modified.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[2]


def run():
    config = tomllib.loads((ROOT / 'config/local.toml').read_text())['paths']
    jar = (ROOT / config['client_jar']).resolve(strict=True)
    if hashlib.sha256(jar.read_bytes()).hexdigest() != 'af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c':
        raise RuntimeError('configured JAR does not match pinned Beta 1.7.3 client')
    command = ['cargo', 'run', '--quiet', '--locked', '--offline', '-p', 'beta-viewer', '--example', 'save_compositor_native', '--']
    region, nbt = [subprocess.run(command + [kind], cwd=ROOT, check=True, capture_output=True, timeout=120).stdout for kind in ('region', 'nbt')]
    with tempfile.TemporaryDirectory(prefix='compositor-native-', dir='/tmp') as temp:
        temp = Path(temp)
        classes = temp / 'classes'
        classes.mkdir()
        subprocess.run(['javac', '-cp', str(jar), '-d', str(classes), str(ROOT / 'tools/oracle/src/RegionOracle.java')], check=True, timeout=60)
        source = temp / 'input'
        source.mkdir()
        (source / '.region-input-copy').write_text('REGION-001 copied inputs\n')
        region_path = source / 'r.0.0.mcr'
        region_path.write_bytes(region)
        before = hashlib.sha256(region).digest()
        output, audit = temp / 'payloads', temp / 'audit.json'
        subprocess.run(['java', '-XX:-UsePerfData', '-Xmx256m', '-cp', f'{classes}:{jar}', 'RegionOracle', str(jar), str(source), str(output), str(audit)], input=b'chunk\tr.0.0.mcr\t0\t0\n', capture_output=True, check=True, timeout=60)
        if (output / 'chunk.nbt').read_bytes() != nbt:
            raise RuntimeError('native qj returned different chunk NBT')
        counts = json.loads(audit.read_text())
        if (counts['native_reads'], counts['present'], counts['absent']) != (1, 1, 0):
            raise RuntimeError(f'unexpected qj audit: {counts}')
        if hashlib.sha256(region_path.read_bytes()).digest() != before:
            raise RuntimeError('native read mutated synthetic input')
    print('PASS: composed chunk and preserved source entity NBT read through pinned native qj')
    print('LIMIT: entity was not loaded or saved by native entity code; no live world involved')


if __name__ == '__main__':
    run()
