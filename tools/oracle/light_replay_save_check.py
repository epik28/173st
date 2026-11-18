#!/usr/bin/env python3
"""Build a native post-edit saved-world copy for the recorded replay.

The pinned 23 edits are applied to disposable region copies using the original
Beta 1.7.3 block/light methods and written back with native qj/NBT serializers.
Two independent runs must be byte-identical. The user's Prism save is never
opened; the source copy is hash-checked before and after. The resulting world
stays in ignored artifacts and can be loaded by either the Rust viewer or a
native client for a paired frame.
"""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import light_replay_sample_check as shared

ROOT = shared.ROOT
ARTIFACTS = shared.ARTIFACTS
SOURCE_JAVA = ROOT / 'tools/oracle/src'
FIXTURE = ROOT / 'tests/fixtures/light_replay/save_writer.json'
OUTPUT = ARTIFACTS / 'light-replay/post-edit-world'
REPORT = ARTIFACTS / 'light-replay/save-writer-report.json'
JAVA = ('LightUpdateOracle.java', 'LightMaterialEditV2Oracle.java',
        'LightSavedWorldReplayOracle.java', 'LightReplaySaveWriter.java')
EXTRA = ('level.dat', '.region-input-copy', '.world-input-copy')


def sha(data):
    return hashlib.sha256(data).hexdigest()


def sha_file(path):
    return sha(path.read_bytes())


def content_sha(path):
    """Hash region payload bytes; the native writer stamps chunks with wall time."""
    data = bytearray(path.read_bytes())
    data[4096:8192] = b'\x00' * 4096
    return sha(bytes(data))


def prepare(run, source, editions, regions):
    classes = run / 'classes'
    world = run / 'world'
    classes.mkdir()
    world.mkdir()
    for name in regions:
        path = source / name
        if path.is_symlink() or not path.is_file() or path.resolve().parent != source.resolve():
            raise ValueError(f'unsafe source region: {name}')
        shutil.copyfile(path, world / name)
    shutil.copyfile(editions, run / 'edits.tsv')
    subprocess.run(['javac', '-cp', str(shared.JAR), '-d', str(classes)] +
                   [str(SOURCE_JAVA / name) for name in JAVA],
                   check=True, stdout=subprocess.DEVNULL)
    subprocess.run(['java', '-XX:-UsePerfData', '-cp', f'{classes}:{shared.JAR}',
                    'LightReplaySaveWriter', str(shared.JAR), str(world),
                    str(run / 'edits.tsv')], check=True, stdout=subprocess.PIPE)
    return {
        name: {'raw': sha_file(world / name), 'content': content_sha(world / name)}
        for name in regions
    }


def main():
    shared.check_pins()
    config = json.loads(FIXTURE.read_text())
    if sha_file(SOURCE_JAVA / 'LightReplaySaveWriter.java') != config['writer_sha256']:
        raise ValueError('replay save writer SHA mismatch')
    regions = config['regions']
    source = (ARTIFACTS / config['source_copy']).resolve(strict=True)
    if not source.is_dir() or not source.is_relative_to(ARTIFACTS):
        raise ValueError('source must be a copied world under artifacts')
    source_hashes = {name: sha_file(source / name) for name in regions}

    runs = []
    with tempfile.TemporaryDirectory(prefix='light-replay-save-', dir=ARTIFACTS) as temp:
        root = Path(temp)
        for index in range(2):
            run = root / f'run-{index}'
            run.mkdir()
            runs.append(prepare(run, source, shared.EDITS, regions))
        content = [{name: value['content'] for name, value in run.items()} for run in runs]
        if content[0] != content[1]:
            raise ValueError(f'two native post-edit captures differ in payload: {content[0]} vs {content[1]}')
        OUTPUT.parent.mkdir(exist_ok=True)
        if OUTPUT.exists():
            shutil.rmtree(OUTPUT)
        OUTPUT.mkdir()
        for name in regions:
            shutil.copyfile(root / 'run-0/world' / name, OUTPUT / name)
        for name in EXTRA:
            shutil.copyfile(source / name, OUTPUT / name)
    if any(sha_file(source / name) != source_hashes[name] for name in regions):
        raise ValueError('source region changed during capture')

    manifest = '\n'.join(
        f'{name}\t{(OUTPUT / name).stat().st_size}\t{sha_file(OUTPUT / name)}'
        for name in ['level.dat'] + list(regions)
    ) + '\n'
    (OUTPUT / '.preview-source-hashes.tsv').write_text(manifest)
    report = {
        'scope': 'Native post-edit world copy for the 23 replay edits',
        'capture_sha256': json.loads(shared.SUMMARY.read_text())['capture_sha256'],
        'writer_sha256': config['writer_sha256'],
        'source_copy': config['source_copy'],
        'source_region_sha256': source_hashes,
        'post_edit_region_sha256': runs[0],
        'runs_byte_identical': True,
    }
    REPORT.write_text(json.dumps(report, indent=2) + '\n')
    for name in regions:
        print(f'{name}: payload {runs[0][name]["content"]} (raw {runs[0][name]["raw"]})')
    print(f'PASS: two native post-edit region sets with identical payloads; world: {OUTPUT.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
