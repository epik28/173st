#!/usr/bin/env python3
"""Prepare one shared player pose for the paired original/Rust replay frames.

Beta saves `Player.Pos`, `Player.Rotation`, `Player.Motion` and
`Player.OnGround` in level.dat and restores them on world load. Patching those
values in *disposable* world copies gives the original client and the Rust
viewer the same camera without injecting code into either. Nothing under the
user's Prism instance or the source world is written.

Modes:
  (default)   pin Pos=[-8.5,66.62,-4.5] and Rotation=[0,0]  (old behaviour)
  --standing  Pos=[safe_x+0.5, floor_top+1.62, safe_z+0.5], Motion=0,
              OnGround=1, Rotation=[0,0]. `safe_x/safe_z` are the cell returned
              by a Python mirror of `ViewScene::safe_spawn_near`; `floor_top` is
              the highest non-air block y in that cell's column (the card's
              "column top", not the walkable surface above it).
  --saved     do not patch Pos/Rotation (the user's level.dat camera is kept);
              writes saved-pre-world/saved-post-world copies and reports it.

The 5x5 spawn-centred window and the region block index `(x<<11)|(z<<7)|y`
match the production Rust loader. Collision for the standing search uses a
conservative non-colliding id set, documented in `NON_COLLIDING`; the native
readback capture is the authority on where the client actually settles.
"""
import argparse
import gzip
import hashlib
import math
from pathlib import Path
import shutil
import struct
import sys
import zlib

ROOT = Path(__file__).resolve().parents[2]
ARTIFACTS = (ROOT / 'artifacts').resolve()
PRE_SOURCE = ARTIFACTS / 'viewer/world-select-1794414677062889324'
POST_SOURCE = ARTIFACTS / 'light-replay/post-edit-world'
PRE_OUT = ARTIFACTS / 'light-replay/pose-pre-world'
POST_OUT = ARTIFACTS / 'light-replay/pose-post-world'
SAVED_PRE_OUT = ARTIFACTS / 'light-replay/saved-pre-world'
SAVED_POST_OUT = ARTIFACTS / 'light-replay/saved-post-world'
ROTATION = struct.pack('>ff', 0.0, 0.0)
# Eye pose above the viewer's safe spawn used by the earlier paired capture.
POSITION = struct.pack('>ddd', -8.5, 66.62, -4.5)
MOTION = struct.pack('>ddd', 0.0, 0.0, 0.0)
ON_GROUND = b'\x01'
PATTERN = b'\x09\x00\x08Rotation\x05\x00\x00\x00\x02'
POS_PATTERN = b'\x09\x00\x03Pos\x06\x00\x00\x00\x03'
MOTION_PATTERN = b'\x09\x00\x06Motion\x06\x00\x00\x00\x03'
ON_GROUND_PATTERN = b'\x01\x00\x08OnGround'
REGIONS = ('r.-1.-1.mcr', 'r.-1.0.mcr', 'r.0.-1.mcr', 'r.0.0.mcr')
EYE_HEIGHT = 1.62
# Blocks that do not act as a full collision cube for the safe-spawn search.
# This is a conservative diagnostic subset of the native/Rust material table;
# the actual pose is verified by the native readback capture, not by this list.
NON_COLLIDING = frozenset({
    0,    # air
    6,    # sapling
    8, 9,  # water
    10, 11,  # lava
    26,   # bed
    27, 28,  # rails
    30,   # cobweb
    31,   # tall grass
    32,   # dead bush
    34,   # piston head
    37, 38,  # flowers
    39, 40,  # mushrooms
    43, 44,  # slabs (double slab is solid; conservative here)
    50,   # torch
    51,   # fire
    55,   # redstone wire
    59,   # crops
    63, 68,  # signs
    64,   # wooden door
    65,   # ladder
    66,   # rail
    69,   # lever
    70,   # stone plate
    71,   # iron door
    72,   # wooden door
    75, 76,  # redstone torches
    77,   # button
    78,   # snow layer
    83,   # reeds
    90,   # portal
    92,   # cake
    93, 94,  # repeaters
    96,   # trapdoor
})


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def read_level(path):
    return gzip.decompress(Path(path).read_bytes())


def field_offset(raw, pattern, label):
    count = raw.count(pattern)
    if count != 1:
        raise ValueError(f'expected exactly one {label} list/tag, found {count}')
    return raw.find(pattern) + len(pattern)


def patch_level_dat(source, output, *, position=POSITION, rotation=ROTATION,
                    motion=None, on_ground=None):
    """Patch selected Player fields in a level.dat copy; None leaves a field.

    `source` is a world directory, `output` the written level.dat path. Returns
    the old ((yaw, pitch), (x, y, z)) tuple.
    """
    raw = read_level(Path(source) / 'level.dat')
    rotation_at = field_offset(raw, PATTERN, 'Player.Rotation')
    pos_at = field_offset(raw, POS_PATTERN, 'Player.Pos')
    old = (struct.unpack_from('>ff', raw, rotation_at),
           struct.unpack_from('>ddd', raw, pos_at))
    patched = bytearray(raw)
    if position is not None:
        patched[pos_at:pos_at + 24] = position
    if rotation is not None:
        patched[rotation_at:rotation_at + 8] = rotation
    if motion is not None:
        motion_at = field_offset(raw, MOTION_PATTERN, 'Player.Motion')
        patched[motion_at:motion_at + 24] = motion
    if on_ground is not None:
        ground_at = field_offset(raw, ON_GROUND_PATTERN, 'Player.OnGround')
        patched[ground_at:ground_at + 1] = on_ground
    # Native level.dat uses gzip with a zero mtime; preserve that convention.
    output.write_bytes(gzip.compress(bytes(patched), mtime=0))
    check = gzip.decompress(output.read_bytes())
    if position is not None and struct.unpack_from('>ddd', check, field_offset(check, POS_PATTERN, 'Player.Pos')) != struct.unpack('>ddd', position):
        raise ValueError('Player.Pos did not round-trip')
    if rotation is not None and struct.unpack_from('>ff', check, field_offset(check, PATTERN, 'Player.Rotation')) != struct.unpack('>ff', rotation):
        raise ValueError('Player.Rotation did not round-trip')
    if motion is not None and struct.unpack_from('>ddd', check, field_offset(check, MOTION_PATTERN, 'Player.Motion')) != struct.unpack('>ddd', motion):
        raise ValueError('Player.Motion did not round-trip')
    if on_ground is not None and check[field_offset(check, ON_GROUND_PATTERN, 'Player.OnGround')] != on_ground[0]:
        raise ValueError('Player.OnGround did not round-trip')
    return old


def player_values(world):
    raw = read_level(Path(world) / 'level.dat')
    rotation = struct.unpack_from('>ff', raw, field_offset(raw, PATTERN, 'Player.Rotation'))
    position = struct.unpack_from('>ddd', raw, field_offset(raw, POS_PATTERN, 'Player.Pos'))
    return rotation, position


def level_spawn(world):
    """Read SpawnX/SpawnY/SpawnZ from level.dat Data."""
    raw = read_level(Path(world) / 'level.dat')
    values = []
    for name in (b'SpawnX', b'SpawnY', b'SpawnZ'):
        needle = b'\x03\x00\x06' + name
        if raw.count(needle) != 1:
            raise ValueError(f'expected exactly one {name.decode()} int tag')
        values.append(struct.unpack_from('>i', raw, raw.find(needle) + len(needle))[0])
    return tuple(values)


def _import_save_corpus():
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import save_corpus
    return save_corpus


class WorldReader:
    """Read-only block access to the four replay region files."""

    def __init__(self, world):
        self.world = Path(world)
        self._corpus = _import_save_corpus()
        self._regions = {}

    def _fields(self, chunk_x, chunk_z):
        name = f'r.{chunk_x >> 5}.{chunk_z >> 5}.mcr'
        if name not in self._regions:
            path = self.world / name
            if not path.is_file():
                raise ValueError(f'missing region copy: {name}')
            self._regions[name] = self._corpus.region_records(path)
        records = self._regions[name]
        slot = (chunk_x & 31) + (chunk_z & 31) * 32
        if slot not in records:
            raise ValueError(f'chunk ({chunk_x},{chunk_z}) is absent from {name}')
        return self._corpus.level_tag_bytes(records[slot]['raw'])[1]

    def block(self, x, y, z):
        if not 0 <= y < 128:
            return 0
        blocks = self._fields(x >> 4, z >> 4)[b'Blocks'][1]
        return blocks[((x & 15) << 11) | ((z & 15) << 7) | y]

    def top(self, x, z):
        for y in range(127, -1, -1):
            if self.block(x, y, z):
                return y
        return -1


def safe_spawn(world, spawn):
    """Mirror of ViewScene::safe_spawn_near over the spawn-centred 5x5 chunks."""
    reader = world if isinstance(world, WorldReader) else WorldReader(world)
    center_chunk_x, center_chunk_z = spawn[0] >> 4, spawn[2] >> 4
    min_x, min_z = (center_chunk_x - 2) * 16, (center_chunk_z - 2) * 16
    max_x, max_z = min_x + 5 * 16 - 1, min_z + 5 * 16 - 1
    center_x = min(max(spawn[0], min_x), max_x)
    center_z = min(max(spawn[2], min_z), max_z)
    start_y = min(max(spawn[1], 1), 125)
    for radius in range(17):
        for dx in range(-radius, radius + 1):
            dz_abs = radius - abs(dx)
            for dz in ([0] if dz_abs == 0 else [-dz_abs, dz_abs]):
                x, z = center_x + dx, center_z + dz
                if x < min_x or x > max_x or z < min_z or z > max_z:
                    continue
                for y in list(range(1, start_y + 1))[::-1] + list(range(start_y + 1, 126)):
                    floor = reader.block(x, y - 1, z)
                    if floor == 0:
                        continue
                    above = reader.block(x, y, z)
                    head = reader.block(x, y + 1, z)
                    if above == 0 and head == 0 and floor not in NON_COLLIDING:
                        return x, y, z
    raise ValueError('no safe spawn in the loaded 5x5 window')


def standing_pose(world):
    spawn = level_spawn(world)
    reader = WorldReader(world)
    cell_x, feet_y, cell_z = safe_spawn(reader, spawn)
    top = reader.top(cell_x, cell_z)
    if top < 0:
        raise ValueError('safe-spawn column is empty')
    position = struct.pack('>ddd', cell_x + 0.5, top + EYE_HEIGHT, cell_z + 0.5)
    return {
        'spawn': list(spawn),
        'cell': [cell_x, feet_y, cell_z],
        'top': top,
        'top_id': reader.block(cell_x, top, cell_z),
        'position': list(struct.unpack('>ddd', position)),
        'rotation': [0.0, 0.0],
        'motion': [0.0, 0.0, 0.0],
        'on_ground': 1,
    }, position


def _rewrite_region(path, mutate):
    """Rewrite every MCR record in place, keeping slot order and timestamps."""
    data = path.read_bytes()
    if len(data) < 8192 or len(data) % 4096:
        raise ValueError(f'region size/alignment: {path}')
    locations = [int.from_bytes(data[i * 4:i * 4 + 4], 'big') for i in range(1024)]
    timestamps = [int.from_bytes(data[4096 + i * 4:4100 + i * 4], 'big') for i in range(1024)]
    records = {}
    for slot, location in enumerate(locations):
        if not location:
            continue
        offset, count = location >> 8, location & 255
        if offset < 2 or count == 0:
            raise ValueError(f'region slot {slot}: invalid header')
        length = int.from_bytes(data[offset * 4096:offset * 4096 + 4], 'big')
        compression = data[offset * 4096 + 4]
        payload = data[offset * 4096 + 5:offset * 4096 + 4 + length]
        if compression == 1:
            raw = gzip.decompress(payload)
        elif compression == 2:
            raw = zlib.decompress(payload)
        else:
            raise ValueError(f'region slot {slot}: unsupported compression {compression}')
        records[slot] = (timestamps[slot], mutate(slot, raw))
    header = bytearray(8192)
    body = bytearray()
    next_sector = 2
    for slot in sorted(records):
        timestamp, raw = records[slot]
        compressed = zlib.compress(raw, 6)
        record = struct.pack('>I', len(compressed) + 1) + b'\x02' + compressed
        sectors = (len(record) + 4095) // 4096
        header[slot * 4:slot * 4 + 4] = struct.pack('>I', (next_sector << 8) | sectors)
        header[4096 + slot * 4:4096 + slot * 4 + 4] = struct.pack('>I', timestamp)
        body.extend(record)
        body.extend(bytes(sectors * 4096 - len(record)))
        next_sector += sectors
    path.write_bytes(bytes(header) + bytes(body))


def force_open_box(world, position):
    """DIAGNOSTIC ONLY: clear Blocks in the 0.6x1.8 player box of `position`.

    The production viewer refuses a saved pose whose box intersects a block.
    This makes disposable C01 copies accept the exact native readback pose; it
    is never used by production and it deliberately changes the scene.
    """
    # Mirror saved_player.rs exactly: f64::from(0.6_f32 / 2.0) and f64::from(1.62_f32).
    radius = struct.unpack('>f', struct.pack('>f', 0.6))[0] / 2.0
    feet = position[1] - struct.unpack('>f', struct.pack('>f', EYE_HEIGHT))[0]
    xs = range(math.floor(position[0] - radius), math.floor(position[0] + radius) + 1)
    zs = range(math.floor(position[2] - radius), math.floor(position[2] + radius) + 1)
    ys = range(math.floor(feet), math.floor(feet + 1.8) + 1)
    wanted = {(x, y, z) for x in xs for y in ys for z in zs}
    cleared = set()
    blocks_tag = b'\x07\x00\x06Blocks'

    def blocks_start(raw):
        """Offset of the 32768-byte Blocks payload (the tag pattern can repeat)."""
        search = 0
        while True:
            at = raw.find(blocks_tag, search)
            if at < 0:
                return None
            if struct.unpack_from('>i', raw, at + len(blocks_tag))[0] == 32768:
                return at + len(blocks_tag) + 4
            search = at + 1

    for path in sorted(world.glob('r.*.mcr')):
        region_x, region_z = (int(part) for part in path.stem.split('.')[1:3])

        def mutate(slot, raw, region_x=region_x, region_z=region_z):
            start = blocks_start(raw)
            if start is None:
                return raw
            chunk_x = region_x * 32 + (slot & 31)
            chunk_z = region_z * 32 + (slot >> 5)
            patched = bytearray(raw)
            # Walk the chunk's own index space and map each cell to world
            # coordinates, so no bit-twiddling assumption can skip a cell.
            for local_x in range(16):
                for local_z in range(16):
                    for y in range(128):
                        cell = (chunk_x * 16 + local_x, y, chunk_z * 16 + local_z)
                        if cell not in wanted:
                            continue
                        index = (local_x << 11) | (local_z << 7) | y
                        if patched[start + index]:
                            patched[start + index] = 0
                            cleared.add(cell)
            return bytes(patched)

        _rewrite_region(path, mutate)
    return sorted(cleared)


def prepare(source, output, **patch):
    source = Path(source)
    if output.exists():
        shutil.rmtree(output)
    output.mkdir(parents=True)
    old = patch_level_dat(source, output / 'level.dat', **patch)
    for name in REGIONS:
        path = source / name
        if path.is_symlink() or not path.is_file():
            raise ValueError(f'unsafe region source: {name}')
        shutil.copyfile(path, output / name)
    return old


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--standing', action='store_true',
                      help='pin the safe-spawn cell at floor_top + 1.62')
    mode.add_argument('--saved', action='store_true',
                      help='keep the saved user camera (do not patch Pos/Rotation)')
    parser.add_argument('--rotation', nargs=2, type=float, metavar=('YAW', 'PITCH'),
                        help='diagnostic: patch Rotation into --output')
    parser.add_argument('--position', nargs=3, type=float, metavar=('X', 'Y', 'Z'),
                        help='diagnostic: patch Pos into --output (combine with --rotation)')
    parser.add_argument('--output', type=Path,
                        help='diagnostic output directory under artifacts')
    parser.add_argument('--force-open-box', action='store_true',
                        help='DIAGNOSTIC ONLY: clear Blocks in the 0.6x1.8 player box '
                             '(with --position) so the production viewer accepts the pose')
    args = parser.parse_args()
    if args.rotation is not None or args.position is not None:
        if args.output is None:
            parser.error('--rotation/--position require --output')
        if args.force_open_box and args.position is None:
            parser.error('--force-open-box requires --position')
        output = args.output.resolve()
        if not output.is_relative_to(ARTIFACTS) or output == ARTIFACTS:
            parser.error('--output must be a directory under artifacts')
        rotation = struct.pack('>ff', *args.rotation) if args.rotation else None
        position = struct.pack('>ddd', *args.position) if args.position else None
        old = prepare(PRE_SOURCE, output, position=position, rotation=rotation)
        print(f'rotation {args.rotation} position {args.position} applied over {old}')
        print(f'level.dat {digest(output / "level.dat")}')
        if args.force_open_box:
            cleared = force_open_box(output, struct.unpack('>ddd', position))
            print(f'DIAGNOSTIC forced open box: {len(cleared)} blocks cleared')
            print('cleared cells:', cleared)
        return 0
    if args.output is not None:
        parser.error('--output is only valid with --rotation/--position')
    if not POST_SOURCE.is_dir():
        raise ValueError('run light_replay_save_check.py first')
    if player_values(PRE_SOURCE) != player_values(POST_SOURCE):
        raise ValueError('pre/post level.dat player values differ')
    if args.saved:
        saved = player_values(PRE_SOURCE)
        for source, output in ((PRE_SOURCE, SAVED_PRE_OUT), (POST_SOURCE, SAVED_POST_OUT)):
            if output.exists():
                shutil.rmtree(output)
            output.mkdir(parents=True)
            shutil.copyfile(source / 'level.dat', output / 'level.dat')
            for name in REGIONS:
                shutil.copyfile(source / name, output / name)
        print(f'saved Rotation {saved[0]} Pos {saved[1]} (not patched)')
        print(f'pre level.dat  {digest(SAVED_PRE_OUT / "level.dat")}')
        print(f'post level.dat {digest(SAVED_POST_OUT / "level.dat")}')
        print('PASS: saved camera copies keep the user Pos/Rotation')
        return 0
    if args.standing:
        pose, position = standing_pose(PRE_SOURCE)
        pre = prepare(PRE_SOURCE, PRE_OUT, position=position, rotation=ROTATION,
                      motion=MOTION, on_ground=ON_GROUND)
        post = prepare(POST_SOURCE, POST_OUT, position=position, rotation=ROTATION,
                       motion=MOTION, on_ground=ON_GROUND)
        print(f'standing pose: safe cell {pose["cell"]} top {pose["top"]} '
              f'id {pose["top_id"]} eye {pose["position"][1]:.2f}')
        print(f'Pos {pose["position"]} Rotation [0.0, 0.0] Motion [0.0, 0.0, 0.0] OnGround 1')
        print(f'pre/Rotation {pre[0]} Pos {pre[1]} -> patched')
        print(f'post/Rotation {post[0]} Pos {post[1]} -> patched')
        print(f'pre level.dat  {digest(PRE_OUT / "level.dat")}')
        print(f'post level.dat {digest(POST_OUT / "level.dat")}')
        print('PASS: both disposable worlds carry the standing pose')
        return 0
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
