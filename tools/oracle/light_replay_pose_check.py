#!/usr/bin/env python3
"""Pin one shared player pose into disposable replay world copies.

Beta saves `Player.Rotation` in level.dat and restores it on world load. The
recorded save has a yaw/pitch aimed away from the 23 edits; replacing those two
floats with a fixed (yaw=0, pitch=0) pose in *disposable* copies gives the
original client and the Rust viewer the same camera without injecting code into
either. Nothing under the user's Prism instance or the source world is written.
"""
import gzip
from pathlib import Path
import shutil
import struct
import sys

ROOT = Path(__file__).resolve().parents[2]
ARTIFACTS = (ROOT / 'artifacts').resolve()
PRE_SOURCE = ARTIFACTS / 'viewer/world-select-1794414677062889324'
POST_SOURCE = ARTIFACTS / 'light-replay/post-edit-world'
PRE_OUT = ARTIFACTS / 'light-replay/pose-pre-world'
POST_OUT = ARTIFACTS / 'light-replay/pose-post-world'
ROTATION = struct.pack('>ff', 0.0, 0.0)
# Eye position above the viewer's safe spawn, where the player box is clear.
POSITION = struct.pack('>ddd', -8.5, 66.62, -4.5)
PATTERN = b'\x09\x00\x08Rotation\x05\x00\x00\x00\x02'
POS_PATTERN = b'\x09\x00\x03Pos\x06\x00\x00\x00\x03'
REGIONS = ('r.-1.-1.mcr', 'r.-1.0.mcr', 'r.0.-1.mcr', 'r.0.0.mcr')


def digest(path):
    import hashlib
    return hashlib.sha256(path.read_bytes()).hexdigest()


def patch_level_dat(source, output):
    raw = gzip.decompress((source / 'level.dat').read_bytes())
    for pattern in (PATTERN, POS_PATTERN):
        if raw.count(pattern) != 1:
            raise ValueError('expected exactly one Player.Position/Rotation list')
    rotation_at = raw.find(PATTERN) + len(PATTERN)
    pos_at = raw.find(POS_PATTERN) + len(POS_PATTERN)
    old = (struct.unpack_from('>ff', raw, rotation_at),
           struct.unpack_from('>ddd', raw, pos_at))
    patched = bytearray(raw)
    patched[pos_at:pos_at + 24] = POSITION
    patched[rotation_at:rotation_at + 8] = ROTATION
    # Native level.dat uses gzip with a zero mtime; preserve that convention.
    output.write_bytes(gzip.compress(bytes(patched), mtime=0))
    check = gzip.decompress(output.read_bytes())
    rotation = struct.unpack_from('>ff', check, check.find(PATTERN) + len(PATTERN))
    position = struct.unpack_from('>ddd', check, check.find(POS_PATTERN) + len(POS_PATTERN))
    if rotation != (0.0, 0.0) or position != (-8.5, 66.62, -4.5):
        raise ValueError(f'pose did not round-trip: {rotation} {position}')
    return old


def prepare(source, output):
    if output.exists():
        shutil.rmtree(output)
    output.mkdir(parents=True)
    old = patch_level_dat(source, output / 'level.dat')
    for name in REGIONS:
        path = source / name
        if path.is_symlink() or not path.is_file():
            raise ValueError(f'unsafe region source: {name}')
        shutil.copyfile(path, output / name)
    return old


def main():
    if not POST_SOURCE.is_dir():
        raise ValueError('run light_replay_save_check.py first')
    pre = prepare(PRE_SOURCE, PRE_OUT)
    post = prepare(POST_SOURCE, POST_OUT)
    print(f'pre/Rotation {pre[0]} Pos {pre[1]} -> pinned; '
          f'post/Rotation {post[0]} Pos {post[1]} -> pinned')
    print(f'pre level.dat  {digest(PRE_OUT / "level.dat")}')
    print(f'post level.dat {digest(POST_OUT / "level.dat")}')
    print('PASS: both disposable worlds carry the same pinned (yaw=0,pitch=0) pose')
    return 0


if __name__ == '__main__':
    sys.exit(main())
