"""Integrity tests for the shared-pose replay world preparation."""
import gzip
import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'tools/oracle/light_replay_pose_check.py'

spec = importlib.util.spec_from_file_location('light_replay_pose_check', SCRIPT)
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)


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
            with self.assertRaisesRegex(ValueError, 'exactly one Player.Position/Rotation'):
                tool.patch_level_dat(broken, out)

    def test_committed_pose_copies_share_level_dat(self):
        pre = tool.digest(tool.PRE_OUT / 'level.dat')
        post = tool.digest(tool.POST_OUT / 'level.dat')
        self.assertEqual(pre, post)
        self.assertEqual(len(pre), 64)


if __name__ == '__main__':
    unittest.main()
