"""Integrity tests for the shared-pose replay world preparation."""
import gzip
import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest
import zlib

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'tools/oracle/light_replay_pose_check.py'

spec = importlib.util.spec_from_file_location('light_replay_pose_check', SCRIPT)
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)


def tag(tag_type, name, payload):
    encoded = name.encode('utf-8')
    return bytes([tag_type]) + struct.pack('>H', len(encoded)) + encoded + payload


def level_dat(spawn=(0, 64, 0), pos=(0.5, 66.62, 0.5), rotation=(0.0, 0.0),
              motion=(0.0, 0.0, -0.0784), on_ground=1):
    data = bytearray()
    for name, value in zip(('SpawnX', 'SpawnY', 'SpawnZ'), spawn):
        data += tag(3, name, struct.pack('>i', value))
    player = bytearray()
    player += tag(9, 'Motion', b'\x06' + struct.pack('>i', 3) + struct.pack('>ddd', *motion))
    player += tag(9, 'Rotation', b'\x05' + struct.pack('>i', 2) + struct.pack('>ff', *rotation))
    player += tag(9, 'Pos', b'\x06' + struct.pack('>i', 3) + struct.pack('>ddd', *pos))
    player += tag(1, 'OnGround', bytes([on_ground]))
    data += tag(10, 'Player', bytes(player))
    return gzip.compress(b'\x0a\x00\x00' + tag(10, 'Data', bytes(data)) + b'\x00', mtime=0)


def chunk_nbt(chunk_x, chunk_z, blocks):
    level = bytearray()
    level += tag(3, 'xPos', struct.pack('>i', chunk_x))
    level += tag(3, 'zPos', struct.pack('>i', chunk_z))
    level += tag(7, 'Blocks', struct.pack('>i', len(blocks)) + bytes(blocks))
    level += tag(7, 'Data', struct.pack('>i', 16384) + bytes(16384))
    level += tag(7, 'SkyLight', struct.pack('>i', 16384) + b'\xff' * 16384)
    level += tag(7, 'BlockLight', struct.pack('>i', 16384) + bytes(16384))
    level += tag(7, 'HeightMap', struct.pack('>i', 256) + bytes(256))
    level += tag(4, 'LastUpdate', struct.pack('>q', 0))
    level.append(0)
    return b'\x0a\x00\x00' + tag(10, 'Level', bytes(level)) + b'\x00'


def region_payload(slots):
    header = bytearray(8192)
    body = bytearray()
    next_sector = 2
    for slot, nbt in sorted(slots.items()):
        compressed = zlib.compress(nbt, 6)
        record = struct.pack('>I', len(compressed) + 1) + b'\x02' + compressed
        sectors = (len(record) + 4095) // 4096
        header[slot * 4:slot * 4 + 4] = struct.pack('>I', (next_sector << 8) | sectors)
        body.extend(record)
        body.extend(bytes(sectors * 4096 - len(record)))
        next_sector += sectors
    return bytes(header) + bytes(body)


def write_world(root, cells, spawn=(0, 64, 0)):
    (root / 'region').mkdir(parents=True)
    (root / 'level.dat').write_bytes(level_dat(spawn=spawn))
    blocks = bytearray(32768)
    for (x, y, z), block_id in cells.items():
        blocks[((x & 15) << 11) | ((z & 15) << 7) | y] = block_id
    (root / 'r.0.0.mcr').write_bytes(region_payload({0: chunk_nbt(0, 0, blocks)}))


class StandingPoseTests(unittest.TestCase):
    def test_safe_spawn_lands_on_the_first_solid_floor(self):
        with tempfile.TemporaryDirectory() as local:
            world = Path(local) / 'world'
            write_world(world, {(0, 63, 0): 1})
            pose, position = tool.standing_pose(world)
            self.assertEqual(pose['cell'], [0, 64, 0])
            self.assertEqual(pose['top'], 63)
            self.assertEqual(struct.unpack('>ddd', position), (0.5, 64.62, 0.5))

    def test_floor_top_is_the_highest_non_air_block(self):
        with tempfile.TemporaryDirectory() as local:
            world = Path(local) / 'world'
            # Same shape as the real replay world: spawn cell already filled at SpawnY.
            write_world(world, {(0, 63, 0): 1, (0, 64, 0): 12})
            pose, position = tool.standing_pose(world)
            self.assertEqual(pose['cell'][0::2], [0, 0])
            self.assertEqual(pose['top'], 64)
            self.assertEqual(struct.unpack('>ddd', position)[1], 65.62)

    def test_patch_can_set_motion_and_on_ground_or_leave_fields(self):
        with tempfile.TemporaryDirectory() as local:
            world = Path(local) / 'world'
            world.mkdir()
            (world / 'level.dat').write_bytes(level_dat())
            out = Path(local) / 'standing.dat'
            tool.patch_level_dat(world, out,
                                 position=struct.pack('>ddd', -8.5, 65.62, -4.5),
                                 rotation=tool.ROTATION,
                                 motion=tool.MOTION, on_ground=tool.ON_GROUND)
            raw = gzip.decompress(out.read_bytes())
            self.assertEqual(
                struct.unpack_from('>ddd', raw,
                                   raw.find(tool.MOTION_PATTERN) + len(tool.MOTION_PATTERN)),
                (0.0, 0.0, 0.0))
            self.assertEqual(
                raw[raw.find(tool.ON_GROUND_PATTERN) + len(tool.ON_GROUND_PATTERN)], 1)
            saved = Path(local) / 'saved.dat'
            tool.patch_level_dat(world, saved, position=None, rotation=None)
            self.assertEqual(saved.read_bytes(), gzip.compress(
                gzip.decompress((world / 'level.dat').read_bytes()), mtime=0))

    def test_force_open_box_clears_only_the_player_box(self):
        with tempfile.TemporaryDirectory() as local:
            world = Path(local) / 'world'
            write_world(world, {(0, 63, 0): 1, (0, 64, 0): 12, (0, 65, 0): 12,
                                (0, 66, 0): 12, (0, 67, 0): 12})
            cleared = tool.force_open_box(world, (0.5, 66.0, 0.5))
            self.assertEqual(cleared, [(0, 64, 0), (0, 65, 0), (0, 66, 0)])
            reader = tool.WorldReader(world)
            self.assertEqual(reader.block(0, 63, 0), 1)
            self.assertEqual(reader.block(0, 64, 0), 0)
            self.assertEqual(reader.block(0, 66, 0), 0)
            self.assertEqual(reader.block(0, 67, 0), 12)

    def test_region_reader_uses_beta_block_index(self):
        with tempfile.TemporaryDirectory() as local:
            world = Path(local) / 'world'
            write_world(world, {(3, 70, 5): 42})
            reader = tool.WorldReader(world)
            self.assertEqual(reader.block(3, 70, 5), 42)
            self.assertEqual(reader.block(3, 69, 5), 0)
            self.assertEqual(reader.top(3, 5), 70)


@unittest.skipUnless(
    (ROOT / 'artifacts/light-replay/native.tsv').is_file(),
    'requires local ignored light-replay artifacts (captured in the Codex worktree)',
)
class LightReplayPoseTests(unittest.TestCase):
    def test_patch_pins_rotation_and_rejects_missing_tag(self):
        with tempfile.TemporaryDirectory(dir=tool.ARTIFACTS) as local:
            source = Path(local) / 'level.dat'
            raw = (b'\x09\x00\x03Pos\x06\x00\x00\x00\x03' + struct.pack('>ddd', 1.0, 2.0, 3.0)
                   + b'\x09\x00\x08Rotation\x05\x00\x00\x00\x02' + struct.pack('>ff', 12.5, -3.5))
            source.write_bytes(gzip.compress(raw, mtime=0))
            out = Path(local) / 'patched.dat'
            self.assertEqual(tool.patch_level_dat(source.parent, out),
                             ((12.5, -3.5), (1.0, 2.0, 3.0)))
            patched = gzip.decompress(out.read_bytes())
            self.assertEqual(
                struct.unpack_from('>ff', patched, patched.find(tool.PATTERN) + len(tool.PATTERN)),
                (0.0, 0.0),
            )
            broken = Path(local) / 'broken'
            broken.mkdir()
            (broken / 'level.dat').write_bytes(gzip.compress(b'no rotation here', mtime=0))
            with self.assertRaisesRegex(ValueError, 'exactly one Player.Rotation'):
                tool.patch_level_dat(broken, out)

    def test_committed_pose_copies_share_level_dat(self):
        pre = tool.digest(tool.PRE_OUT / 'level.dat')
        post = tool.digest(tool.POST_OUT / 'level.dat')
        self.assertEqual(pre, post)
        self.assertEqual(len(pre), 64)


if __name__ == '__main__':
    unittest.main()
