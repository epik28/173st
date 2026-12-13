import hashlib
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
import zlib

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools.oracle import menu_save_list_audit as list_audit
from tools.oracle import native_menu_capture as capture


class NbtReader:
    def __init__(self, data):
        self.data = memoryview(data)
        self.offset = 0

    def take(self, count):
        if self.offset + count > len(self.data):
            raise ValueError("truncated NBT")
        value = bytes(self.data[self.offset:self.offset + count])
        self.offset += count
        return value

    def u1(self):
        return self.take(1)[0]

    def u2(self):
        return struct.unpack(">H", self.take(2))[0]

    def i4(self):
        return struct.unpack(">i", self.take(4))[0]

    def string(self):
        return self.take(self.u2()).decode("utf-8")

    def payload(self, tag_type):
        if tag_type == 1:
            return struct.unpack(">b", self.take(1))[0]
        if tag_type == 2:
            return struct.unpack(">h", self.take(2))[0]
        if tag_type == 3:
            return self.i4()
        if tag_type == 4:
            return struct.unpack(">q", self.take(8))[0]
        if tag_type == 5:
            return struct.unpack(">f", self.take(4))[0]
        if tag_type == 6:
            return struct.unpack(">d", self.take(8))[0]
        if tag_type == 7:
            return self.take(self.i4())
        if tag_type == 8:
            return self.string()
        if tag_type == 9:
            element = self.u1()
            count = self.i4()
            return [self.payload(element) for _ in range(count)]
        if tag_type == 10:
            result = {}
            while True:
                child = self.u1()
                if child == 0:
                    return result
                name = self.string()
                result[name] = self.payload(child)
        if tag_type == 11:
            return [self.i4() for _ in range(self.i4())]
        raise ValueError(f"unsupported NBT tag {tag_type}")


def read_nbt(data):
    reader = NbtReader(data)
    tag_type = reader.u1()
    if tag_type != 10:
        raise ValueError("root is not a compound")
    reader.string()
    return reader.payload(tag_type)


def read_region(path):
    data = path.read_bytes()
    if len(data) < 8192 or len(data) % 4096:
        raise ValueError("region is not sector aligned")
    chunks = {}
    for slot in range(1024):
        entry = int.from_bytes(data[slot * 4:slot * 4 + 4], "big")
        offset, sectors = entry >> 8, entry & 0xFF
        if not offset and not sectors:
            continue
        if offset < 2 or not sectors:
            raise ValueError(f"invalid region header entry at slot {slot}")
        record = data[offset * 4096:(offset + sectors) * 4096]
        length = int.from_bytes(record[:4], "big")
        if not 1 <= length <= len(record) - 4 or record[4] != 2:
            raise ValueError(f"invalid chunk record at slot {slot}")
        chunks[slot] = read_nbt(zlib.decompress(record[5:5 + length - 1]))["Level"]
    return data, chunks


class MenuParitySavesTest(unittest.TestCase):
    def load_fixture(self):
        return capture.load_pinned_save_fixture(
            capture.PARITY_SAVE_FIXTURE, capture.PARITY_SAVE_FIXTURE_SHA256, "parity")

    def test_fixture_keeps_synthetic_cases_with_normalized_spawn(self):
        fixture = self.load_fixture()
        synthetic = json.loads(capture.SYNTHETIC_SAVE_FIXTURE.read_text(encoding="utf-8"))
        self.assertEqual(len(fixture["cases"]), 4)
        self.assertEqual(fixture["region_generation"]["spawn"], [8, 64, 8])
        self.assertEqual(fixture["region_generation"]["chunk_count"], 25)
        for parity, original in zip(fixture["cases"], synthetic["cases"]):
            self.assertEqual(parity["directory"], original["directory"])
            for key in ("file", "corrupt", "expected_native_row", "expected_conversion_warning"):
                self.assertEqual(parity.get(key), original.get(key))
            if "metadata" in original:
                for key in ("LevelName", "LastPlayed", "SizeOnDisk", "RandomSeed", "version"):
                    self.assertEqual(parity["metadata"][key], original["metadata"][key])
                self.assertEqual([parity["metadata"][key] for key in ("SpawnX", "SpawnY", "SpawnZ")],
                                 [8, 64, 8])

    def test_generated_region_has_25_spawn_centered_chunks(self):
        with tempfile.TemporaryDirectory() as directory:
            saves = Path(directory) / "saves"
            saves.mkdir()
            fixture, files = capture.create_parity_saves(saves)
            for case in fixture["cases"]:
                region_dir = saves / case["directory"] / "region"
                self.assertEqual({path.name for path in region_dir.iterdir()},
                                 {"r.-1.-1.mcr", "r.-1.0.mcr", "r.0.-1.mcr", "r.0.0.mcr"})
                chunks = {}
                for path in sorted(region_dir.iterdir()):
                    data, region_chunks = read_region(path)
                    self.assertEqual(files[str(path)], hashlib.sha256(data).hexdigest())
                    overlap = set(chunks) & set(region_chunks)
                    self.assertEqual(overlap, set())
                    chunks.update(region_chunks)
                self.assertEqual(len(chunks), 25)
                self.assertEqual(sum(1 for level in chunks.values()
                                     if level["xPos"] >= 0 and level["zPos"] >= 0), 9)
                self.assertEqual({(level["xPos"], level["zPos"]) for level in chunks.values()},
                                 {(x, z) for x in range(-2, 3) for z in range(-2, 3)})
                for level in chunks.values():
                    self.assertEqual(len(level["Blocks"]), 32768)
                    self.assertEqual(len(level["Data"]), 16384)
                    self.assertEqual(len(level["BlockLight"]), 16384)
                    self.assertEqual(len(level["SkyLight"]), 16384)
                    self.assertEqual(len(level["HeightMap"]), 256)
                    self.assertEqual(level["TerrainPopulated"], 1)

    def test_region_generation_is_deterministic(self):
        hashes = []
        for _ in range(2):
            with tempfile.TemporaryDirectory() as directory:
                saves = Path(directory) / "saves"
                saves.mkdir()
                files = capture.create_parity_saves(saves)[1]
                hashes.append({str(Path(path).relative_to(saves)): value
                               for path, value in files.items()})
        self.assertEqual(hashes[0], hashes[1])

    def test_fixture_mutation_is_rejected(self):
        fixture = json.loads(capture.PARITY_SAVE_FIXTURE.read_text(encoding="utf-8"))
        fixture["region_generation"]["chunk_count"] = 24
        with tempfile.TemporaryDirectory() as directory:
            candidate = Path(directory) / "parity_saves.json"
            candidate.write_text(json.dumps(fixture), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "parity save fixture hash"):
                capture.load_pinned_save_fixture(candidate, capture.PARITY_SAVE_FIXTURE_SHA256, "parity")

    def test_native_list_rows_are_unchanged_for_parity_saves(self):
        fixture = list_audit.verify(save_set="parity")
        self.assertEqual(len(fixture["cases"]), 4)


if __name__ == "__main__":
    unittest.main()
