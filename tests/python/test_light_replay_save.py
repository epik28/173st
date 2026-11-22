"""Integrity tests for the native post-edit replay world writer."""
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'tools/oracle/light_replay_save_check.py'

spec = importlib.util.spec_from_file_location('light_replay_save_check', SCRIPT)
checker = importlib.util.module_from_spec(spec)
spec.loader.exec_module(checker)


@unittest.skipUnless(
    (ROOT / 'artifacts/light-replay/native.tsv').is_file(),
    'requires local ignored light-replay artifacts (captured in the Codex worktree)',
)
class LightReplaySaveTests(unittest.TestCase):
    def test_writer_pin_matches(self):
        config = json.loads(checker.FIXTURE.read_text())
        digest = hashlib.sha256((checker.SOURCE_JAVA / 'LightReplaySaveWriter.java').read_bytes()).hexdigest()
        self.assertEqual(config['writer_sha256'], digest)
        self.assertEqual(len(config['regions']), 4)

    def test_content_hash_ignores_native_chunk_timestamps(self):
        with tempfile.TemporaryDirectory(dir=checker.ARTIFACTS) as local:
            path = Path(local) / 'region.mcr'
            first = bytearray(b'x' * 8192)
            first[100] = 1
            path.write_bytes(first)
            a = checker.content_sha(path)
            second = bytearray(first)
            second[4096:8192] = b'\x00' * 4096
            second[5000] = 99
            path.write_bytes(second)
            self.assertEqual(a, checker.content_sha(path))

    def test_rejects_unpinned_writer_and_foreign_source(self):
        with mock.patch.object(checker, 'sha_file', return_value='0' * 64):
            with self.assertRaisesRegex(ValueError, 'writer SHA mismatch'):
                checker.main()
        with mock.patch.object(checker, 'FIXTURE', ROOT / 'missing.json'):
            with self.assertRaises(OSError):
                checker.main()


if __name__ == '__main__':
    unittest.main()
